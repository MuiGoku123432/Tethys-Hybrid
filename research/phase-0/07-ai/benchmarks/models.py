"""Compact reference models for the Phase-0 AI feasibility benchmarks.

Plain PyTorch only, so the numbers do not depend on any framework's wrapper.

* FNO2d      - standard Fourier Neural Operator (Li et al. 2021 layout) using
               torch.fft.rfft2 / irfft2 and complex weights.
* FNO2dReal  - the SAME operator with the truncated Fourier transform written as
               real-valued matrix products against precomputed cos/sin bases.
               Because an FNO only keeps `modes` low frequencies, the truncated
               DFT is a small dense matmul; no FFT op, no complex dtype. Weights
               are shared with FNO2d via `from_complex` so equivalence is testable.
* UNetSmall  - 3-level conv U-Net control (conv / GroupNorm-free / bilinear-free:
               only Conv2d, ConvTranspose2d, GELU, MaxPool, concat).
"""
import math
import torch
import torch.nn as nn
import torch.nn.functional as F


class SpectralConv2d(nn.Module):
    def __init__(self, cin, cout, m1, m2):
        super().__init__()
        self.cin, self.cout, self.m1, self.m2 = cin, cout, m1, m2
        s = 1.0 / (cin * cout)
        self.w1 = nn.Parameter(s * torch.rand(cin, cout, m1, m2, dtype=torch.cfloat))
        self.w2 = nn.Parameter(s * torch.rand(cin, cout, m1, m2, dtype=torch.cfloat))

    def forward(self, x):
        B, C, H, W = x.shape
        # FFT in float32 even under autocast: cuFFT half precision is restricted
        # to power-of-two sizes and complex-half einsum is not generally supported.
        x_ft = torch.fft.rfft2(x.float())
        top = torch.einsum("bixy,ioxy->boxy", x_ft[:, :, : self.m1, : self.m2], self.w1)
        bot = torch.einsum("bixy,ioxy->boxy", x_ft[:, :, -self.m1 :, : self.m2], self.w2)
        out_ft = torch.zeros(B, self.cout, H, W // 2 + 1, dtype=torch.cfloat, device=x.device)
        out_ft[:, :, : self.m1, : self.m2] = top
        out_ft[:, :, -self.m1 :, : self.m2] = bot
        return torch.fft.irfft2(out_ft, s=(H, W)).to(x.dtype)


class SpectralConv2dReal(nn.Module):
    """Truncated-DFT spectral convolution using only real MatMul/Einsum ops."""

    def __init__(self, cin, cout, m1, m2):
        super().__init__()
        self.cin, self.cout, self.m1, self.m2 = cin, cout, m1, m2
        s = 1.0 / (cin * cout)
        # modes along H are ordered [0..m1-1, H-m1..H-1] == [top, bottom]
        self.wr = nn.Parameter(s * torch.rand(cin, cout, 2 * m1, m2))
        self.wi = nn.Parameter(s * torch.rand(cin, cout, 2 * m1, m2))
        self._cache = {}

    def bases(self, H, W, device, dtype):
        key = (H, W, str(device), dtype)
        if key not in self._cache:
            kh = torch.cat([torch.arange(self.m1), torch.arange(H - self.m1, H)]).double()
            h = torch.arange(H).double()
            ah = 2 * math.pi * torch.outer(kh, h) / H  # [2m1, H]
            kw = torch.arange(self.m2).double()
            w = torch.arange(W).double()
            aw = 2 * math.pi * torch.outer(kw, w) / W  # [m2, W]
            c = torch.full((self.m2,), 2.0, dtype=torch.double)
            c[0] = 1.0
            self._cache[key] = tuple(
                t.to(device=device, dtype=dtype)
                for t in (ah.cos(), ah.sin(), aw.cos(), aw.sin(), c / (H * W))
            )
        return self._cache[key]

    def forward(self, x):
        B, C, H, W = x.shape
        cH, sH, cW, sW, scale = self.bases(H, W, x.device, x.dtype)
        # forward rfft along W (keep m2 modes): X = sum_w x e^{-i a}
        xr = torch.einsum("bchw,kw->bchk", x, cW)
        xi = -torch.einsum("bchw,kw->bchk", x, sW)
        # forward fft along H (keep 2*m1 modes)
        yr = torch.einsum("kh,bchm->bckm", cH, xr) + torch.einsum("kh,bchm->bckm", sH, xi)
        yi = torch.einsum("kh,bchm->bckm", cH, xi) - torch.einsum("kh,bchm->bckm", sH, xr)
        # complex channel mixing per mode
        zr = torch.einsum("bixy,ioxy->boxy", yr, self.wr) - torch.einsum("bixy,ioxy->boxy", yi, self.wi)
        zi = torch.einsum("bixy,ioxy->boxy", yr, self.wi) + torch.einsum("bixy,ioxy->boxy", yi, self.wr)
        # inverse fft along H
        ur = torch.einsum("kh,bckm->bchm", cH, zr) - torch.einsum("kh,bckm->bchm", sH, zi)
        ui = torch.einsum("kh,bckm->bchm", cH, zi) + torch.einsum("kh,bckm->bchm", sH, zr)
        # inverse rfft along W (hermitian completion => factor 2 for k>0)
        ur = ur * scale
        ui = ui * scale
        return torch.einsum("bchm,mw->bchw", ur, cW) - torch.einsum("bchm,mw->bchw", ui, sW)


class _FNOBase(nn.Module):
    spectral_cls = None

    def __init__(self, in_ch=12, out_ch=2, width=48, modes=16, layers=4, coords=True):
        super().__init__()
        self.coords = coords
        self.cfg = dict(in_ch=in_ch, out_ch=out_ch, width=width, modes=modes, layers=layers, coords=coords)
        self.lift = nn.Conv2d(in_ch + (2 if coords else 0), width, 1)
        self.spec = nn.ModuleList([self.spectral_cls(width, width, modes, modes) for _ in range(layers)])
        self.skip = nn.ModuleList([nn.Conv2d(width, width, 1) for _ in range(layers)])
        self.proj1 = nn.Conv2d(width, 128, 1)
        self.proj2 = nn.Conv2d(128, out_ch, 1)

    def forward(self, x):
        if self.coords:
            B, _, H, W = x.shape
            gy = torch.linspace(0, 1, H, device=x.device, dtype=x.dtype).view(1, 1, H, 1).expand(B, 1, H, W)
            gx = torch.linspace(0, 1, W, device=x.device, dtype=x.dtype).view(1, 1, 1, W).expand(B, 1, H, W)
            x = torch.cat([x, gy, gx], dim=1)
        x = self.lift(x)
        n = len(self.spec)
        for i, (sp, sk) in enumerate(zip(self.spec, self.skip)):
            x = sp(x) + sk(x)
            if i < n - 1:
                x = F.gelu(x)
        return self.proj2(F.gelu(self.proj1(x)))


class FNO2d(_FNOBase):
    spectral_cls = SpectralConv2d


class FNO2dReal(_FNOBase):
    spectral_cls = SpectralConv2dReal

    @classmethod
    def from_complex(cls, m: FNO2d):
        r = cls(**m.cfg)
        sd = {k: v for k, v in m.state_dict().items() if ".w1" not in k and ".w2" not in k}
        r.load_state_dict(sd, strict=False)
        with torch.no_grad():
            for a, b in zip(m.spec, r.spec):
                w = torch.cat([a.w1, a.w2], dim=2)
                b.wr.copy_(w.real)
                b.wi.copy_(w.imag)
        return r


class UNetSmall(nn.Module):
    def __init__(self, in_ch=12, out_ch=2, base=32):
        super().__init__()

        def block(a, b):
            return nn.Sequential(nn.Conv2d(a, b, 3, padding=1), nn.GELU(), nn.Conv2d(b, b, 3, padding=1), nn.GELU())

        self.e1, self.e2, self.e3 = block(in_ch, base), block(base, 2 * base), block(2 * base, 4 * base)
        self.mid = block(4 * base, 8 * base)
        self.u3 = nn.ConvTranspose2d(8 * base, 4 * base, 2, stride=2)
        self.d3 = block(8 * base, 4 * base)
        self.u2 = nn.ConvTranspose2d(4 * base, 2 * base, 2, stride=2)
        self.d2 = block(4 * base, 2 * base)
        self.u1 = nn.ConvTranspose2d(2 * base, base, 2, stride=2)
        self.d1 = block(2 * base, base)
        self.out = nn.Conv2d(base, out_ch, 1)

    def forward(self, x):
        e1 = self.e1(x)
        e2 = self.e2(F.max_pool2d(e1, 2))
        e3 = self.e3(F.max_pool2d(e2, 2))
        m = self.mid(F.max_pool2d(e3, 2))
        d3 = self.d3(torch.cat([self.u3(m), e3], 1))
        d2 = self.d2(torch.cat([self.u2(d3), e2], 1))
        d1 = self.d1(torch.cat([self.u1(d2), e1], 1))
        return self.out(d1)


def n_params(m):
    return sum(p.numel() * (2 if p.is_complex() else 1) for p in m.parameters())


def build(name):
    """Named configurations used across all benchmark scripts."""
    if name == "fno_compact":  # 4 layers, width 32, 12 modes
        return FNO2d(12, 2, 32, 12, 4)
    if name == "fno_medium":  # 4 layers, width 64, 24 modes
        return FNO2d(12, 2, 64, 24, 4)
    if name == "fno_compact_real":
        return FNO2dReal(12, 2, 32, 12, 4)
    if name == "fno_medium_real":
        return FNO2dReal(12, 2, 64, 24, 4)
    if name == "unet_small":
        return UNetSmall(12, 2, 32)
    raise KeyError(name)
