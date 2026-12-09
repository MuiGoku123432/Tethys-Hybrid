import struct, sys, math
d = sys.argv[1]; stem = sys.argv[2]; W = H = 1024
ch = open(f'{d}/{stem}.in_channel.u8.bin','rb').read()
bed = struct.unpack(f'<{W*H}i', open(f'{d}/{stem}.bed_y.i32.bin','rb').read())
wat = struct.unpack(f'<{W*H}i', open(f'{d}/{stem}.water_surface_y.i32.bin','rb').read())
fx = struct.unpack(f'<{W*H}d', open(f'{d}/{stem}.flow_dir_x.f64.bin','rb').read())
fz = struct.unpack(f'<{W*H}d', open(f'{d}/{stem}.flow_dir_z.f64.bin','rb').read())
steps = rises = wrises = 0; maxrise = 0
for i in range(W*H):
    if not ch[i]: continue
    x, z = i % W, i // W
    n = math.hypot(fx[i], fz[i])
    if n < 1e-6: continue
    # 3 blocks downstream along the flow direction
    x2 = round(x + 3*fx[i]/n); z2 = round(z + 3*fz[i]/n)
    if not (0 <= x2 < W and 0 <= z2 < H): continue
    j = z2*W + x2
    if not ch[j]: continue
    steps += 1
    r = bed[j] - bed[i]
    if r > 1: rises += 1
    if wat[j] - wat[i] > 1: wrises += 1
    maxrise = max(maxrise, r)
print(f'{stem}: downstream steps {steps}, bed rises >1 block: {rises} ({100*rises/max(1,steps):.3f}%), water rises >1: {wrises}, max bed rise {maxrise}')
