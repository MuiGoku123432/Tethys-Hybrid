//! The cut: the playable square chosen inside the wrapped tectonic domain, and
//! the border band that rings it with open ocean.
//!
//! Plates drift on a torus, but the playable world is a square with an ocean
//! border. After the history the window is placed where its 150 km border band
//! holds the least continental crust. Ties go to the window whose edge cells
//! lie farthest from land on the wrapped distance-to-land field, then to the
//! lowest offset (row-major, north first). The offset is a whole number of
//! coarse cells, so the coarse, broad and detail grids stay aligned.
//!
//! Inside the band, depth tapers smoothly to abyssal, and any land the band
//! still meets is drowned along the taper: it becomes a coast, never a cut,
//! even on a seed where no land-free window exists.
//!
//! Frames: playable block (0, 0) is the playable square's north-west corner,
//! x east and z south. The domain frame puts domain coarse cell (0, 0) at
//! domain block (0, 0). Playable block `p` is domain block
//! `(p + offset) mod domain_blocks` on each axis.

use std::collections::VecDeque;

use crate::hash::{hash, unit_f32};
use crate::mapfile::MapFileError;
use crate::noise::smoothstep;
use crate::params::{COARSE_CELL_BLOCKS, WORLD_METRES_PER_BLOCK, WorldGeometry};
use crate::pipeline::{Grid, Sidecar};
use crate::stages::tectonics::history::WorldHistory;
use crate::torus;

/// Width of the border band, in blocks: 150 km at 25 m per block.
pub const BORDER_BAND_BLOCKS: i64 = 6000;
/// Code version of the cut, its stage entry in the world key. It changes when
/// the crop sidecar's bytes change.
pub const CUT_CODE_VERSION: u32 = 1;
/// Name of the world sidecar holding the playable-to-domain offset.
pub const CROP_SIDECAR: &str = "crop";
/// Continental fraction is summed as an integer in these units per cell, so
/// window sums are exact and equal areas tie exactly.
const AREA_UNITS: f64 = 4096.0;
/// A cell counts as land for the distance field from this continental
/// fraction: the coastline of the crust.
const LAND_FRACTION: f64 = 0.5;
/// Bytes of the crop sidecar payload.
const CROP_PAYLOAD_BYTES: usize = 48;
const SALT_WINDOW: u64 = 0x5757_494e; // "WWIN"

/// The playable window's centre planned before the history, in domain coarse
/// cells: drawn from the world salt anywhere on the torus. The history's
/// convergence points gather around it, so present-day continents tend to sit
/// inside the window and away from its border band. The cut still chooses the
/// window from the finished history.
pub fn planned_centre(salt: u64, n: usize) -> (f64, f64) {
    let r = |i: u64| f64::from(unit_f32(hash(salt, SALT_WINDOW, 0, 0, i)));
    let side = n as f64;
    (side * r(0), side * r(1))
}

/// Domain block of playable block (0, 0) for the planned window of the world
/// keyed by `salt`, snapped to the coarse cell.
pub fn planned_offset_blocks(salt: u64, geometry: &WorldGeometry) -> (i64, i64) {
    let n = geometry.domain_coarse_cells();
    let half = geometry.coarse_cells() as f64 / 2.0;
    let (cx, cz) = planned_centre(salt, n as usize);
    let corner = |c: f64| ((c - half).round() as i64).rem_euclid(n) * COARSE_CELL_BLOCKS;
    (corner(cx), corner(cz))
}

/// One window choice on a wrapped `n` x `n` grid.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Window {
    /// Domain cell (x, z) of the window's north-west cell.
    pub offset: (usize, usize),
    /// Continental area inside the border band, in cells.
    pub band_cells_area: f64,
    /// Continental area inside the whole window, in cells.
    pub window_cells_area: f64,
    /// Smallest distance from a window edge cell to land, in cells (infinite
    /// when the grid holds no land).
    pub edge_to_land_cells: f64,
}

/// Picks the `m` x `m` window on the wrapped `n` x `n` grid of continental
/// fraction whose outer `band` cells hold the least continental area; ties go
/// to the window whose edge cells lie farthest from land, then to the lowest
/// offset in row-major order.
pub fn choose_window(fraction: &[f64], n: usize, m: usize, band: usize) -> Window {
    assert!(fraction.len() == n * n && 0 < m && m <= n && 2 * band <= m);
    let units: Vec<i64> = fraction
        .iter()
        .map(|&f| (f.clamp(0.0, 1.0) * AREA_UNITS).round() as i64)
        .collect();
    let sums = WrappedSums::new(&units, n, m);
    let land: Vec<bool> = fraction.iter().map(|&f| f >= LAND_FRACTION).collect();
    let distance = torus::distance_transform(&land, n);
    // Smallest distance along every m-cell run of each row, and of each
    // column, starting at each offset.
    let mut row_min = Vec::with_capacity(n * n);
    for z in 0..n {
        row_min.extend(sliding_min(&distance[z * n..(z + 1) * n], m));
    }
    let mut col_min = Vec::with_capacity(n * n);
    let mut column = vec![0.0; n];
    for x in 0..n {
        for (z, d) in column.iter_mut().enumerate() {
            *d = distance[z * n + x];
        }
        col_min.extend(sliding_min(&column, m));
    }
    let inner = m - 2 * band;
    let mut best: Option<(i64, f64, (usize, usize))> = None;
    for oz in 0..n {
        for ox in 0..n {
            let whole = sums.rect(ox, oz, m);
            let band_units = whole - sums.rect(ox + band, oz + band, inner);
            let edge = row_min[oz * n + ox]
                .min(row_min[((oz + m - 1) % n) * n + ox])
                .min(col_min[ox * n + oz])
                .min(col_min[((ox + m - 1) % n) * n + oz]);
            let better =
                best.is_none_or(|(b, e, _)| band_units < b || (band_units == b && edge > e));
            if better {
                best = Some((band_units, edge, (ox, oz)));
            }
        }
    }
    let (band_units, edge, offset) = best.unwrap_or((0, f64::INFINITY, (0, 0)));
    Window {
        offset,
        band_cells_area: band_units as f64 / AREA_UNITS,
        window_cells_area: sums.rect(offset.0, offset.1, m) as f64 / AREA_UNITS,
        edge_to_land_cells: edge,
    }
}

/// Exact integer sums over squares of a wrapped `n` x `n` grid: a summed-area
/// table over the grid tiled to `n + m` cells a side, so any square of side at
/// most `m` whose corner lies in the grid is one lookup.
struct WrappedSums {
    side: usize,
    table: Vec<i64>,
}

impl WrappedSums {
    fn new(values: &[i64], n: usize, m: usize) -> Self {
        let side = n + m + 1;
        let mut table = vec![0i64; side * side];
        for z in 0..n + m {
            let mut row = 0i64;
            for x in 0..n + m {
                row += values[(z % n) * n + x % n];
                table[(z + 1) * side + x + 1] = table[z * side + x + 1] + row;
            }
        }
        Self { side, table }
    }

    /// Sum over the `size` x `size` square with north-west cell (`x`, `z`).
    fn rect(&self, x: usize, z: usize, size: usize) -> i64 {
        let s = self.side;
        let (x1, z1) = (x + size, z + size);
        self.table[z1 * s + x1] - self.table[z * s + x1] - self.table[z1 * s + x]
            + self.table[z * s + x]
    }
}

/// For each start `o` of the wrapped line `v`, the smallest of the `m` values
/// from `o` on (a monotonic queue over the line laid out past its end).
fn sliding_min(v: &[f64], m: usize) -> Vec<f64> {
    let n = v.len();
    let mut out = vec![0.0; n];
    let mut queue: VecDeque<usize> = VecDeque::new();
    for i in 0..n + m - 1 {
        let value = v[i % n];
        while queue.back().is_some_and(|&b| v[b % n] >= value) {
            queue.pop_back();
        }
        queue.push_back(i);
        if i + 1 >= m {
            let start = i + 1 - m;
            while queue.front().is_some_and(|&f| f < start) {
                queue.pop_front();
            }
            if let Some(&f) = queue.front() {
                out[start] = v[f % n];
            }
        }
    }
    out
}

/// Cells of side `cell_blocks` whose centre lies within `band_blocks` of an
/// edge, counted inward from that edge.
pub fn band_cells(band_blocks: i64, cell_blocks: i64) -> usize {
    let mut k = 0usize;
    while (k as f64 + 0.5) * (cell_blocks as f64) < band_blocks as f64 {
        k += 1;
    }
    k
}

/// [`Window`] of the `m` x `m` window at `offset` on the wrapped `n` x `n`
/// grid of continental fraction, with the outer `band` cells as its band:
/// the numbers [`choose_window`] reports for its own pick, for a window a
/// cut rule chose (`world::cut_rule`).
pub fn measure_window(
    fraction: &[f64],
    n: usize,
    m: usize,
    band: usize,
    offset: (usize, usize),
) -> Window {
    assert!(fraction.len() == n * n && 0 < m && m <= n && 2 * band <= m);
    let units: Vec<i64> = fraction
        .iter()
        .map(|&f| (f.clamp(0.0, 1.0) * AREA_UNITS).round() as i64)
        .collect();
    let sums = WrappedSums::new(&units, n, m);
    let land: Vec<bool> = fraction.iter().map(|&f| f >= LAND_FRACTION).collect();
    let distance = torus::distance_transform(&land, n);
    let (ox, oz) = offset;
    let whole = sums.rect(ox, oz, m);
    let band_units = whole - sums.rect(ox + band, oz + band, m - 2 * band);
    let at = |i: usize, j: usize| distance[((oz + j) % n) * n + (ox + i) % n];
    let edge = (0..m)
        .flat_map(|k| [at(k, 0), at(k, m - 1), at(0, k), at(m - 1, k)])
        .fold(f64::INFINITY, f64::min);
    Window {
        offset,
        band_cells_area: band_units as f64 / AREA_UNITS,
        window_cells_area: whole as f64 / AREA_UNITS,
        edge_to_land_cells: edge,
    }
}

/// The coast-following border of cut rule `coast` (`world::cut_rule`, plan
/// 02.6-08): per coarse cell of the playable square (row-major, `side` a
/// side), a keep weight (1 on land kept wholly inside, falling smoothly to 0
/// `cut_rule::COAST_EDGE_CELLS` cells from it) and a drown weight (1 on land
/// drowned whole, falling the same way), quantised to `u16`. The taper at a
/// point is `max(band taper, drown) * (1 - keep)`, the weights read
/// bilinearly between cell centres: land kept wholly in is never drowned,
/// land drowned whole goes to the abyss, and shelves fall to the abyss over
/// that distance toward the world edge, with no cliff.
#[derive(Debug, Clone, PartialEq)]
pub struct BorderShape {
    pub side: usize,
    pub keep: Vec<u16>,
    pub drown: Vec<u16>,
}

/// Magic of the border shape after the legacy crop payload.
const BORDER_MAGIC: &[u8; 4] = b"BRDR";

impl BorderShape {
    /// Quantises weights in 0-1.
    pub fn quantise(w: f64) -> u16 {
        (w.clamp(0.0, 1.0) * f64::from(u16::MAX)).round() as u16
    }

    fn bilinear(&self, field: &[u16], x_blocks: f64, z_blocks: f64) -> f64 {
        let s = self.side;
        let cell = COARSE_CELL_BLOCKS as f64;
        let top = (s - 1) as f64;
        let u = (x_blocks / cell - 0.5).clamp(0.0, top);
        let v = (z_blocks / cell - 0.5).clamp(0.0, top);
        let (i, j) = (u.floor() as usize, v.floor() as usize);
        let (i1, j1) = ((i + 1).min(s - 1), (j + 1).min(s - 1));
        let (fu, fv) = (u - i as f64, v - j as f64);
        let w = |a: usize, b: usize| f64::from(field[b * s + a]) / f64::from(u16::MAX);
        let north = w(i, j) + (w(i1, j) - w(i, j)) * fu;
        let south = w(i, j1) + (w(i1, j1) - w(i, j1)) * fu;
        north + (south - north) * fv
    }

    /// The taper at playable block (`x`, `z`) given the band taper `t0`
    /// there.
    pub fn taper(&self, t0: f64, x: f64, z: f64) -> f64 {
        let keep = self.bilinear(&self.keep, x, z);
        let drown = self.bilinear(&self.drown, x, z);
        t0.max(drown) * (1.0 - keep)
    }
}

/// The chosen crop: where the playable square sits in the wrapped domain, and
/// what its border band costs. Persisted as the world's crop sidecar.
#[derive(Debug, Clone, PartialEq)]
pub struct Crop {
    /// Domain block of playable block (0, 0), a multiple of the coarse cell.
    pub offset_blocks: (i64, i64),
    pub band_blocks: i64,
    /// Continental crust inside the border band: the most the taper can drown.
    pub band_continental_km2: f64,
    /// Continental crust inside the playable square.
    pub playable_continental_km2: f64,
    /// Smallest distance from the playable edge to land on the coarse grid.
    pub edge_to_land_km: f64,
    /// The coast-following border of cut rule `coast`; `None` under every
    /// other rule (the band taper alone, today's).
    pub border: Option<BorderShape>,
}

impl Crop {
    /// The crop of a coarse continental-fraction field covering the wrapped
    /// domain of `geometry`.
    pub fn choose(fraction: &[f64], geometry: &WorldGeometry) -> Crop {
        let n = geometry.domain_coarse_cells() as usize;
        let m = geometry.coarse_cells() as usize;
        let band = band_cells(BORDER_BAND_BLOCKS, COARSE_CELL_BLOCKS);
        let w = choose_window(fraction, n, m, band);
        Crop::of_window(&w, None)
    }

    /// The crop of window `w` with border shape `border`.
    pub fn of_window(w: &Window, border: Option<BorderShape>) -> Crop {
        let cell_km = COARSE_CELL_BLOCKS as f64 * WORLD_METRES_PER_BLOCK / 1000.0;
        Crop {
            offset_blocks: (
                w.offset.0 as i64 * COARSE_CELL_BLOCKS,
                w.offset.1 as i64 * COARSE_CELL_BLOCKS,
            ),
            band_blocks: BORDER_BAND_BLOCKS,
            band_continental_km2: w.band_cells_area * cell_km * cell_km,
            playable_continental_km2: w.window_cells_area * cell_km * cell_km,
            edge_to_land_km: w.edge_to_land_cells * cell_km,
            border,
        }
    }

    /// The border taper at playable block (`x`, `z`) of a playable square of
    /// `playable_blocks`: [`border_taper`] under every rule but `coast`,
    /// whose border bends around the land ([`BorderShape::taper`]).
    pub fn taper(&self, playable_blocks: i64, x: f64, z: f64) -> f64 {
        let t0 = border_taper(playable_blocks, x, z);
        match &self.border {
            None => t0,
            Some(b) => b.taper(t0, x, z),
        }
    }

    /// The crop of a whole-world history.
    pub fn from_history(h: &WorldHistory, geometry: &WorldGeometry) -> Crop {
        assert_eq!(h.n as i64, geometry.domain_coarse_cells());
        Crop::choose(&h.continental_fraction, geometry)
    }

    /// Share of the playable continental crust that lies in the border band.
    pub fn submerged_share(&self) -> f64 {
        if self.playable_continental_km2 > 0.0 {
            self.band_continental_km2 / self.playable_continental_km2
        } else {
            0.0
        }
    }

    /// The domain block of playable block (`x`, `z`).
    pub fn to_domain(&self, x: i64, z: i64, domain_blocks: i64) -> (i64, i64) {
        (
            (x + self.offset_blocks.0).rem_euclid(domain_blocks),
            (z + self.offset_blocks.1).rem_euclid(domain_blocks),
        )
    }

    /// The crop sidecar of the world keyed `key`. Payload, little-endian:
    /// offset x and z (i64 blocks), band width (i64 blocks), band and playable
    /// continental area (f64 km²), edge-to-land distance (f64 km). Under
    /// cut rule `coast` the border shape follows: `BRDR`, its side (u32),
    /// then the keep and the drown weights (u16 each, row-major); every other
    /// crop is the 48 bytes alone, as before.
    pub fn sidecar(&self, key: [u8; 32]) -> Sidecar {
        let mut payload = Vec::with_capacity(CROP_PAYLOAD_BYTES);
        for v in [self.offset_blocks.0, self.offset_blocks.1, self.band_blocks] {
            payload.extend_from_slice(&v.to_le_bytes());
        }
        for v in [
            self.band_continental_km2,
            self.playable_continental_km2,
            self.edge_to_land_km,
        ] {
            payload.extend_from_slice(&v.to_le_bytes());
        }
        if let Some(b) = &self.border {
            payload.extend_from_slice(BORDER_MAGIC);
            payload.extend_from_slice(&(b.side as u32).to_le_bytes());
            for v in b.keep.iter().chain(&b.drown) {
                payload.extend_from_slice(&v.to_le_bytes());
            }
        }
        Sidecar {
            name: CROP_SIDECAR.to_owned(),
            key,
            payload,
        }
    }

    /// Reads a crop back from its sidecar.
    pub fn from_sidecar(sidecar: &Sidecar) -> Result<Crop, MapFileError> {
        if sidecar.name != CROP_SIDECAR {
            return Err(MapFileError::BadHeader(format!(
                "sidecar {:?} is not the crop",
                sidecar.name
            )));
        }
        let p = &sidecar.payload;
        if p.len() < CROP_PAYLOAD_BYTES {
            return Err(MapFileError::Truncated);
        }
        let border = if p.len() == CROP_PAYLOAD_BYTES {
            None
        } else {
            let rest = &p[CROP_PAYLOAD_BYTES..];
            if rest.len() < 8 || &rest[..4] != BORDER_MAGIC {
                return Err(MapFileError::BadHeader(
                    "crop sidecar: unknown data after the crop".to_owned(),
                ));
            }
            let side = u32::from_le_bytes(rest[4..8].try_into().unwrap_or_default()) as usize;
            let cells = side * side;
            if side == 0 || rest.len() != 8 + 4 * cells {
                return Err(MapFileError::Truncated);
            }
            let words: Vec<u16> = rest[8..]
                .as_chunks::<2>()
                .0
                .iter()
                .map(|b| u16::from_le_bytes(*b))
                .collect();
            Some(BorderShape {
                side,
                keep: words[..cells].to_vec(),
                drown: words[cells..].to_vec(),
            })
        };
        let word = |k: usize| -> [u8; 8] { p[8 * k..8 * k + 8].try_into().unwrap_or_default() };
        let int = |k: usize| i64::from_le_bytes(word(k));
        let float = |k: usize| f64::from_le_bytes(word(k));
        Ok(Crop {
            offset_blocks: (int(0), int(1)),
            band_blocks: int(2),
            band_continental_km2: float(3),
            playable_continental_km2: float(4),
            edge_to_land_km: float(5),
            border,
        })
    }
}

/// Weight of the border taper at playable position (`x`, `z`), in blocks: 0
/// at and beyond the band's inner edge, rising smoothly to 1 at the playable
/// edge, and 1 outside the playable square.
pub fn border_taper(playable_blocks: i64, x: f64, z: f64) -> f64 {
    taper_at(playable_blocks as f64, BORDER_BAND_BLOCKS as f64, x, z)
}

fn taper_at(playable: f64, band: f64, x: f64, z: f64) -> f64 {
    let edge = x.min(playable - x).min(z).min(playable - z);
    smoothstep(1.0 - edge / band)
}

/// The border band over `grid`, sampled at cell centres: the mask of cells
/// inside the band (or outside the playable square), and the taper weight
/// that drowns them.
pub fn border_band(grid: &impl Grid, playable_blocks: i64) -> (Vec<bool>, Vec<f64>) {
    let (w, h) = (grid.width_cells() as usize, grid.height_cells() as usize);
    let (x0, z0) = grid.origin_blocks();
    let cell = grid.cell_blocks() as f64;
    let mut mask = Vec::with_capacity(w * h);
    let mut taper = Vec::with_capacity(w * h);
    for j in 0..h {
        let z = z0 as f64 + (j as f64 + 0.5) * cell;
        for i in 0..w {
            let x = x0 as f64 + (i as f64 + 0.5) * cell;
            let t = border_taper(playable_blocks, x, z);
            mask.push(t > 0.0);
            taper.push(t);
        }
    }
    (mask, taper)
}

/// Elevation `elevation_m` pulled toward the abyssal `floor_m` by the border
/// taper weight `taper`.
pub fn submerge(elevation_m: f64, taper: f64, floor_m: f64) -> f64 {
    elevation_m + (floor_m - elevation_m) * taper
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::params::WorldMapParams;
    use crate::torus::wrap_offset;

    /// Continental fraction 1 inside `inside(x, z)` (domain cells), else 0.
    fn field(n: usize, inside: impl Fn(f64, f64) -> bool) -> Vec<f64> {
        (0..n * n)
            .map(|c| f64::from(u8::from(inside((c % n) as f64, (c / n) as f64))))
            .collect()
    }

    /// Window-local cell of domain cell `c`, if the window covers it.
    fn local(w: &Window, c: usize, n: usize, m: usize) -> Option<(usize, usize)> {
        let lx = (c % n + n - w.offset.0) % n;
        let lz = (c / n + n - w.offset.1) % n;
        (lx < m && lz < m).then_some((lx, lz))
    }

    #[test]
    fn a_continent_across_the_seam_ends_up_whole_inside_the_window() {
        let (n, m, band) = (80, 64, 4);
        // A disc of radius 10 centred on the domain corner: split four ways
        // by both seams.
        let f = field(n, |x, z| {
            let (dx, dz) = (wrap_offset(0.0, x, 80.0), wrap_offset(0.0, z, 80.0));
            dx * dx + dz * dz <= 100.0
        });
        let w = choose_window(&f, n, m, band);
        assert_eq!(w.band_cells_area, 0.0, "{w:?}");
        for c in (0..n * n).filter(|&c| f[c] > 0.0) {
            let (lx, lz) = local(&w, c, n, m).unwrap_or_else(|| panic!("{w:?}: cell {c} cut"));
            for l in [lx, lz] {
                assert!((band..m - band).contains(&l), "{w:?}: cell {c} in band");
            }
        }
    }

    #[test]
    fn the_window_edges_fall_in_the_one_ocean_strip() {
        let (n, m, band) = (80, 64, 4);
        // Land everywhere but the ocean strip of columns 20..50.
        let f = field(n, |x, _| !(20.0..50.0).contains(&x));
        let w = choose_window(&f, n, m, band);
        let ox = w.offset.0;
        // The west and east bands (and the cropped-away columns between them,
        // across the seam) lie in the strip.
        for k in 0..band {
            for col in [(ox + k) % n, (ox + m - 1 - k) % n] {
                assert!((20..50).contains(&col), "{w:?}: band column {col}");
            }
        }
        assert!(w.window_cells_area > 0.0);
    }

    #[test]
    fn a_lone_island_is_framed_by_the_farthest_edges() {
        let (n, m, band) = (80, 64, 4);
        let f = field(n, |x, z| x == 10.0 && z == 10.0);
        let w = choose_window(&f, n, m, band);
        // Many windows hold the island clear of the band; the island sits 31
        // cells from the nearest edge in the first of the best ones (local 32
        // on each axis).
        assert_eq!(w.band_cells_area, 0.0);
        assert_eq!(w.edge_to_land_cells, 31.0, "{w:?}");
        assert_eq!(w.offset, (58, 58));
    }

    #[test]
    fn a_ring_no_window_avoids_is_drowned_into_a_ragged_coast() {
        let (n, m, band) = (100, 80, 8);
        // A ring 72 cells across: wider than the window's interior, and
        // leaving no 36-cell gap for the cropped strip plus two bands.
        let ring = |x: f64, z: f64| {
            let r = ((x - 50.0) * (x - 50.0) + (z - 50.0) * (z - 50.0)).sqrt();
            (26.0..=36.0).contains(&r)
        };
        let f = field(n, ring);
        let w = choose_window(&f, n, m, band);
        assert!(w.band_cells_area > 0.0, "{w:?}");
        // Land 100 m to 3 km high, ocean 4 km deep; crop to the window and
        // drown along the taper, as the broad pass does.
        let elevation = |c: usize| {
            if f[c] > 0.0 {
                100.0 + 2900.0 * f64::from(unit_f32(hash(3, 0x52, 0, 0, c as u64)))
            } else {
                -4000.0
            }
        };
        let mut out = vec![0.0; m * m];
        for lz in 0..m {
            for lx in 0..m {
                let c = ((w.offset.1 + lz) % n) * n + (w.offset.0 + lx) % n;
                let t = taper_at(m as f64, band as f64, lx as f64 + 0.5, lz as f64 + 0.5);
                out[lz * m + lx] = submerge(elevation(c), t, -5000.0);
            }
        }
        for k in 0..m {
            for c in [k, (m - 1) * m + k, k * m, k * m + m - 1] {
                assert!(out[c] < 0.0, "edge cell {c} above sea: {}", out[c]);
            }
        }
        // Along the north edge, the first land cell inward from the edge
        // lies at varying depths: the coast follows the land, not the edge.
        let depths: Vec<usize> = (0..m)
            .filter_map(|lx| (0..m / 2).find(|&lz| out[lz * m + lx] >= 0.0))
            .collect();
        assert!(!depths.is_empty());
        let (lo, hi) = (depths.iter().min(), depths.iter().max());
        assert!(lo < hi, "straight coast at depth {lo:?}: {depths:?}");
    }

    #[test]
    fn the_choice_is_repeatable_and_snapped_to_the_coarse_cell() {
        let geometry = WorldMapParams {
            world_width_blocks: 100_000,
            ..WorldMapParams::default()
        }
        .geometry()
        .expect("width is valid");
        let n = geometry.domain_coarse_cells() as usize;
        // Blobs of continental crust scattered over the domain.
        let centres: Vec<(f64, f64)> = (0..12u64)
            .map(|k| {
                let u = f64::from(unit_f32(hash(5, 0x43, 0, 0, k)));
                let v = f64::from(unit_f32(hash(5, 0x43, 0, 1, k)));
                (u * n as f64, v * n as f64)
            })
            .collect();
        let f = field(n, |x, z| {
            centres.iter().any(|&(cx, cz)| {
                let (dx, dz) = (wrap_offset(cx, x, n as f64), wrap_offset(cz, z, n as f64));
                dx * dx + dz * dz <= 40.0 * 40.0
            })
        });
        let a = Crop::choose(&f, &geometry);
        let b = Crop::choose(&f, &geometry);
        assert_eq!(a, b);
        assert_eq!(a.offset_blocks.0 % COARSE_CELL_BLOCKS, 0);
        assert_eq!(a.offset_blocks.1 % COARSE_CELL_BLOCKS, 0);
        assert!(a.offset_blocks.0 < geometry.domain_blocks);
        assert!(a.offset_blocks.1 < geometry.domain_blocks);
        assert!(a.playable_continental_km2 > 0.0);
    }

    #[test]
    fn the_crop_round_trips_through_its_sidecar() {
        let crop = Crop {
            offset_blocks: (192 * 37, 192 * 1201),
            band_blocks: BORDER_BAND_BLOCKS,
            band_continental_km2: 1234.5,
            playable_continental_km2: 6.5e6,
            edge_to_land_km: f64::INFINITY,
            border: None,
        };
        let sidecar = crop.sidecar([7; 32]);
        assert_eq!(sidecar.payload.len(), CROP_PAYLOAD_BYTES);
        assert_eq!(sidecar.name, CROP_SIDECAR);
        assert_eq!(Crop::from_sidecar(&sidecar).expect("decodes"), crop);
        let mut short = sidecar.clone();
        short.payload.pop();
        assert!(Crop::from_sidecar(&short).is_err());
        assert_eq!(
            crop.to_domain(-1, 0, 192 * 1280),
            (192 * 37 - 1, 192 * 1201)
        );
        assert_eq!(crop.to_domain(192 * 100, 0, 192 * 1280).1, 192 * 1201);
        assert_eq!(crop.to_domain(0, 192 * 100, 192 * 1280).1, 192 * 21);
    }

    /// A crop with a coast-following border round-trips with its shape;
    /// without one the payload is the legacy 48 bytes.
    #[test]
    fn a_crop_with_a_border_round_trips_and_tapers_by_its_weights() {
        let side = 4;
        let mut keep = vec![0u16; side * side];
        keep[5] = u16::MAX;
        let mut drown = vec![0u16; side * side];
        drown[10] = u16::MAX;
        let crop = Crop {
            offset_blocks: (192, 384),
            band_blocks: BORDER_BAND_BLOCKS,
            band_continental_km2: 1.0,
            playable_continental_km2: 2.0,
            edge_to_land_km: 3.0,
            border: Some(BorderShape { side, keep, drown }),
        };
        let sidecar = crop.sidecar([1; 32]);
        assert_eq!(
            sidecar.payload.len(),
            CROP_PAYLOAD_BYTES + 8 + 4 * side * side
        );
        assert_eq!(Crop::from_sidecar(&sidecar).expect("decodes"), crop);
        let mut short = sidecar.clone();
        short.payload.pop();
        assert!(Crop::from_sidecar(&short).is_err());
        let c = |k: usize| (k as f64 + 0.5) * COARSE_CELL_BLOCKS as f64;
        let w = 4 * COARSE_CELL_BLOCKS;
        // Kept cell (1, 1): no taper; drowned cell (2, 2): full taper.
        assert_eq!(crop.taper(w, c(1), c(1)), 0.0);
        assert_eq!(crop.taper(w, c(2), c(2)), 1.0);
        // Elsewhere the band taper, which covers this tiny square.
        assert_eq!(crop.taper(w, c(3), c(0)), border_taper(w, c(3), c(0)));
        let plain = Crop {
            border: None,
            ..crop.clone()
        };
        assert_eq!(plain.taper(w, c(1), c(1)), border_taper(w, c(1), c(1)));
    }

    #[test]
    fn the_taper_is_full_at_the_edge_and_absent_inside_the_band() {
        let w = 196_608;
        let band = BORDER_BAND_BLOCKS as f64;
        assert_eq!(border_taper(w, 0.0, 50_000.0), 1.0);
        assert_eq!(border_taper(w, -300.0, 50_000.0), 1.0);
        assert_eq!(border_taper(w, 50_000.0, w as f64), 1.0);
        assert_eq!(border_taper(w, band, 50_000.0), 0.0);
        assert_eq!(border_taper(w, 90_000.0, 90_000.0), 0.0);
        // Rises monotonically across the band.
        let mut last = 1.0;
        for k in 1..60 {
            let t = border_taper(w, 50_000.0, w as f64 - k as f64 * 100.0);
            assert!(t < last && t > 0.0, "{k}: {t}");
            last = t;
        }
        assert_eq!(band_cells(BORDER_BAND_BLOCKS, COARSE_CELL_BLOCKS), 31);
    }
}
