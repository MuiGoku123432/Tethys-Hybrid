//! The finite world as the viewer draws it: a level-of-detail map over the
//! broad pass and the region files of one world.
//!
//! Three draw levels, picked by how many screen pixels a detail cell covers:
//! - the overview, one texture of the whole playable world downsampled from
//!   the broad pass;
//! - broad chunks of up to [`CHUNK_CELLS`] broad cells a side, at the broad
//!   cell, which also serve every region that has no detail (yet, or ever);
//! - region tiles, one per built region core, at the detail cell.
//!
//! Chunk and region tiles carry a one-cell apron taken from their neighbours
//! (a neighbour region where it is built, the broad pass where it is not), so
//! hillshade and texture filtering see across tile edges and tiles meet
//! without a line. Every tile of one world shares one colour range, taken
//! from the broad pass, so colours agree across tiles and levels.

use std::collections::BTreeMap;
use tethys_engine::mapfile::{DType, LayerData};
use tethys_engine::params::REGION_CORE_CELLS;
use tethys_engine::pipeline::{EngineError, LayerSpec};
use tethys_engine::stages::broad::{BROAD_LAYERS, BROAD_STAGE};
use tethys_engine::stages::region::{REGION_LAYERS, REGION_STAGE};

use crate::{RenderError, RenderOpts, Resolved, Rgba, hillshade, render_layer, resolve};

// The layout, heights and column rule live in the engine, where the game shares
// them; the viewer, the CLI and the tests keep their paths through here. The two
// size limits moved with `WorldLayout`, whose methods use them.
pub use tethys_engine::world::files::WorldFiles;
pub use tethys_engine::world::sample::{
    BroadGrid, BroadHeights, CHUNK_CELLS, DetailSource, Level, OVERVIEW_MAX_SIDE, WorldLayout,
};

/// The stages the world map can show.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WorldStage {
    Broad,
    Region,
}

impl WorldStage {
    pub const ALL: [WorldStage; 2] = [WorldStage::Broad, WorldStage::Region];

    pub fn name(self) -> &'static str {
        match self {
            WorldStage::Broad => BROAD_STAGE,
            WorldStage::Region => REGION_STAGE,
        }
    }

    /// The layers the stage stores, in order.
    pub fn layers(self) -> &'static [LayerSpec] {
        match self {
            WorldStage::Broad => BROAD_LAYERS,
            WorldStage::Region => REGION_LAYERS,
        }
    }
}

/// What the map draws where there is no region data for the shown layer.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Fallback {
    /// The shown broad layer itself, at every zoom.
    BroadLayer,
    /// The broad height, coloured like the region height.
    BroadHeight,
    /// The region layer sampled on the broad grid, over the broad height in
    /// dimmed grey where its region is not built.
    GreyedHeight,
}

/// The stage and layer the world map shows.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct WorldView {
    pub stage: WorldStage,
    /// Index into the stage's layers.
    pub layer: usize,
}

impl Default for WorldView {
    /// Region height, the map as it looks without a choice.
    fn default() -> WorldView {
        WorldView::new(WorldStage::Region, 0)
    }
}

impl WorldView {
    /// Layer `layer` of `stage`, clamped to its layers.
    pub fn new(stage: WorldStage, layer: usize) -> WorldView {
        WorldView {
            stage,
            layer: layer.min(stage.layers().len() - 1),
        }
    }

    /// `stage`, at the layer of the same name or else its height.
    pub fn with_stage(self, stage: WorldStage) -> WorldView {
        let name = self.spec().name;
        let find = |n: &str| stage.layers().iter().position(|l| l.name == n);
        WorldView::new(stage, find(name).or_else(|| find("height")).unwrap_or(0))
    }

    pub fn spec(self) -> &'static LayerSpec {
        &self.stage.layers()[self.layer]
    }

    fn is_height(self) -> bool {
        self.spec().name == "height"
    }

    /// Whether hillshade applies: signed metre layers are surfaces.
    pub fn shaded(self) -> bool {
        let spec = self.spec();
        spec.units == "m" && spec.signed
    }

    /// Whether the layer holds codes, sampled nearest and never blended.
    pub fn nearest(self) -> bool {
        self.spec().dtype == DType::U8
    }

    pub fn fallback(self) -> Fallback {
        match self.stage {
            WorldStage::Broad => Fallback::BroadLayer,
            WorldStage::Region if self.is_height() => Fallback::BroadHeight,
            WorldStage::Region => Fallback::GreyedHeight,
        }
    }

    /// The region layer the map loads beside the heights, when it shows one.
    pub fn region_layer(self) -> Option<&'static str> {
        (self.stage == WorldStage::Region && !self.is_height()).then(|| self.spec().name)
    }

    /// The broad layer the map loads beside the heights, when it shows one.
    pub fn broad_layer(self) -> Option<&'static str> {
        (self.stage == WorldStage::Broad && !self.is_height()).then(|| self.spec().name)
    }
}

/// The colour range every tile of the world uses: the default for a height
/// layer over the playable broad pass, or the caller's options.
pub fn resolve_world(
    layout: &WorldLayout,
    broad: &BroadHeights,
    opts: &RenderOpts,
) -> Result<Resolved, RenderError> {
    resolve_world_view(layout, WorldView::default(), broad.as_grid(), opts)
}

/// The colour range every tile shares for `view`: from `grid` (the shown broad
/// layer, the broad height for the region height, or [`region_layer_grid`] for
/// another region layer) over the playable square, so tiles and levels agree.
/// NaN cells (regions not built) are left out of the range.
pub fn resolve_world_view(
    layout: &WorldLayout,
    view: WorldView,
    grid: BroadGrid,
    opts: &RenderOpts,
) -> Result<Resolved, RenderError> {
    let spec = view.spec();
    let values = grid.playable(layout);
    let ages;
    let opts = match view.region_layer() {
        Some(_) if opts.range.is_none() && !opts.log && spec.units == "Myr" => {
            ages = RenderOpts {
                range: Some(age_range(&values)),
                log: true,
                ..*opts
            };
            &ages
        }
        _ => opts,
    };
    let data = if view.nearest() {
        // Code layers hold u8 codes stored as f32.
        LayerData::U8(values.iter().map(|&v| v as u8).collect())
    } else {
        LayerData::F32(values)
    };
    resolve(spec, &data, opts)
}

/// An age layer's colour range on a log scale: from 1 Myr to its oldest
/// value. Ages mix young belts (tens of Myr) with old relict belts (hundreds),
/// which a linear scale squashes into one end; younger than 1 Myr (and 0, no
/// orogeny) takes the first colour.
fn age_range(values: &[f32]) -> (f32, f32) {
    let oldest = values
        .iter()
        .copied()
        .filter(|v| v.is_finite())
        .fold(0.0f32, f32::max);
    (1.0, oldest.max(10.0))
}

/// How a tile is coloured: the resolved colours, whether hillshade may apply
/// (it does when the colours ask for it too), and whether to show it as a
/// dimmed grey, for a layer with no data there yet.
#[derive(Debug, Clone, Copy)]
pub struct Paint<'a> {
    pub resolved: &'a Resolved,
    pub shade: bool,
    pub grey: bool,
}

impl<'a> Paint<'a> {
    pub fn new(resolved: &'a Resolved, shade: bool, grey: bool) -> Paint<'a> {
        Paint {
            resolved,
            shade,
            grey,
        }
    }
}

/// Colours `values` (`w` x `h`) with `paint`, hillshaded from them at
/// `metres` per cell when it applies.
fn paint_values(values: Vec<f32>, w: u32, h: u32, metres: f64, paint: Paint) -> Rgba {
    let r = paint.resolved;
    let shade = (paint.shade && r.hillshade).then(|| hillshade(&values, w, h, metres));
    let mut img = render_layer(&LayerData::F32(values), w, h, r, shade.as_deref());
    if paint.grey {
        for px in img.pixels.as_chunks_mut::<4>().0 {
            let [r, g, b, _] = px.map(u32::from);
            // Luminance at 55 %; at most 255 * 0.55, inside u8.
            let v = ((299 * r + 587 * g + 114 * b) * 55 / 100_000) as u8;
            px[..3].fill(v);
        }
    }
    img
}

/// Colours `values` with `paint`, and where a value is NaN takes the pixel of
/// `under` (the same cells coloured with its own paint) instead.
fn paint_over(
    values: Vec<f32>,
    under: Option<(Vec<f32>, Paint)>,
    (w, h): (u32, u32),
    metres: f64,
    paint: Paint,
) -> Rgba {
    let Some((below, below_paint)) = under else {
        return paint_values(values, w, h, metres, paint);
    };
    let gaps: Vec<bool> = values.iter().map(|v| v.is_nan()).collect();
    let mut img = paint_values(values, w, h, metres, paint);
    let base = paint_values(below, w, h, metres, below_paint);
    for ((px, b), gap) in img
        .pixels
        .as_chunks_mut::<4>()
        .0
        .iter_mut()
        .zip(base.pixels.as_chunks::<4>().0)
        .zip(gaps)
    {
        if gap {
            *px = *b;
        }
    }
    img
}

/// Colours `heights` (`w` x `h`) with `r`, hillshaded at `metres` per cell
/// when `r` asks for it.
fn shade_colour(heights: Vec<f32>, w: u32, h: u32, metres: f64, r: &Resolved) -> Rgba {
    paint_values(heights, w, h, metres, Paint::new(r, true, false))
}

/// The `w` x `h` detail cells from `x0` with a one-cell apron on every side:
/// a (w + 2) x (h + 2) image.
pub fn detail_tile(
    src: &DetailSource,
    (x0, z0): (i64, i64),
    (w, h): (usize, usize),
    r: &Resolved,
) -> Rgba {
    let heights = src.window((x0 - 1, z0 - 1), (w + 2, h + 2));
    shade_colour(
        heights,
        w as u32 + 2,
        h as u32 + 2,
        src.layout().detail_metres,
        r,
    )
}

/// Region `index`'s core with its apron.
pub fn region_tile(src: &DetailSource, index: (u32, u32), r: &Resolved) -> Rgba {
    let core = i64::from(REGION_CORE_CELLS);
    let n = REGION_CORE_CELLS as usize;
    detail_tile(
        src,
        (i64::from(index.0) * core, i64::from(index.1) * core),
        (n, n),
        r,
    )
}

/// Region `index` of a broad layer at the detail cell, with its apron:
/// `grid` sampled at every detail cell (nearest or bilinear as it says).
pub fn broad_region_tile(
    layout: &WorldLayout,
    grid: BroadGrid,
    index: (u32, u32),
    paint: Paint,
) -> Rgba {
    let core = i64::from(REGION_CORE_CELLS);
    let side = REGION_CORE_CELLS + 2;
    let (x0, z0) = (i64::from(index.0) * core - 1, i64::from(index.1) * core - 1);
    let mut values = Vec::with_capacity((side as usize).pow(2));
    for z in 0..i64::from(side) {
        for x in 0..i64::from(side) {
            values.push(grid.detail(x0 + x, z0 + z));
        }
    }
    paint_values(values, side, side, layout.detail_metres, paint)
}

/// Region `index` of a region layer other than height, with its apron, or
/// `None` when `regions` (region index to core values, row-major) lacks it.
/// Apron cells come from a loaded neighbour, else repeat the region's own
/// edge: there is no broad value in the layer's units to borrow.
pub fn region_layer_tile(
    layout: &WorldLayout,
    regions: &BTreeMap<(u32, u32), Vec<f32>>,
    index: (u32, u32),
    r: &Resolved,
) -> Option<Rgba> {
    let own = regions.get(&index)?;
    let core = i64::from(REGION_CORE_CELLS);
    let n = i64::from(layout.detail_cells);
    let side = REGION_CORE_CELLS + 2;
    let (x0, z0) = (i64::from(index.0) * core, i64::from(index.1) * core);
    let at = |values: &[f32], x: i64, z: i64| values[(z * core + x) as usize];
    let mut values = Vec::with_capacity((side as usize).pow(2));
    for z in z0 - 1..z0 + core + 1 {
        for x in x0 - 1..x0 + core + 1 {
            let inside = (0..n).contains(&x) && (0..n).contains(&z);
            let neighbour = inside
                .then(|| regions.get(&((x / core) as u32, (z / core) as u32)))
                .flatten();
            values.push(match neighbour {
                Some(v) => at(v, x % core, z % core),
                None => at(
                    own,
                    (x - x0).clamp(0, core - 1),
                    (z - z0).clamp(0, core - 1),
                ),
            });
        }
    }
    Some(paint_values(
        values,
        side,
        side,
        layout.detail_metres,
        Paint::new(r, false, false),
    ))
}

/// Region `index` without its apron, its edge cells hillshaded from its built
/// neighbours; `None` when it is not built (or is ocean-only). Used by
/// `tethys render --world --region` and the agent twin's `/world/map.png`.
pub fn region_image(
    files: &WorldFiles,
    layout: &WorldLayout,
    broad: &BroadHeights,
    index: (u32, u32),
    r: &Resolved,
) -> Result<Option<Rgba>, EngineError> {
    let side = i64::from(layout.regions_per_side);
    let mut regions = BTreeMap::new();
    for dz in -1i64..=1 {
        for dx in -1i64..=1 {
            let (x, z) = (i64::from(index.0) + dx, i64::from(index.1) + dz);
            if !(0..side).contains(&x) || !(0..side).contains(&z) {
                continue;
            }
            let at = (x as u32, z as u32);
            if let Some(h) = files.load_region_height(at)? {
                regions.insert(at, h);
            }
        }
    }
    if !regions.contains_key(&index) {
        return Ok(None);
    }
    let src = DetailSource::new(layout, broad, &regions);
    Ok(Some(crop_apron(&region_tile(&src, index, r))))
}

/// Broad chunk `c` with its apron, one pixel per broad cell.
pub fn chunk_tile(
    layout: &WorldLayout,
    broad: &BroadHeights,
    c: (u32, u32),
    max_side: u32,
    r: &Resolved,
) -> Rgba {
    chunk_tile_of(
        layout,
        broad.as_grid(),
        c,
        max_side,
        Paint::new(r, true, false),
    )
}

/// Broad chunk `c` of `grid` with its apron, one pixel per broad cell.
pub fn chunk_tile_of(
    layout: &WorldLayout,
    grid: BroadGrid,
    c: (u32, u32),
    max_side: u32,
    paint: Paint,
) -> Rgba {
    chunk_tile_over(layout, grid, c, max_side, paint, None)
}

/// [`chunk_tile_of`], with `under` (a grid and its paint) shown where `grid`
/// is NaN.
pub fn chunk_tile_over(
    layout: &WorldLayout,
    grid: BroadGrid,
    c: (u32, u32),
    max_side: u32,
    paint: Paint,
    under: Option<(BroadGrid, Paint)>,
) -> Rgba {
    let (x0, z0, w, h) = layout.chunk_rect(c, max_side);
    let a = i64::from(layout.broad_apron);
    let (gx, gz) = (a + i64::from(x0) - 1, a + i64::from(z0) - 1);
    let values_of = |g: &BroadGrid| {
        let mut values = Vec::with_capacity((w as usize + 2) * (h as usize + 2));
        for z in 0..i64::from(h) + 2 {
            for x in 0..i64::from(w) + 2 {
                values.push(g.grid(gx + x, gz + z));
            }
        }
        values
    };
    let under = under.map(|(g, p)| (values_of(&g), p));
    paint_over(
        values_of(&grid),
        under,
        (w + 2, h + 2),
        layout.broad_metres,
        paint,
    )
}

/// The whole playable world in one texture of at most `max_side` (and
/// [`OVERVIEW_MAX_SIDE`]) pixels a side, each pixel the mean of the broad
/// cells it covers.
pub fn overview(layout: &WorldLayout, broad: &BroadHeights, max_side: u32, r: &Resolved) -> Rgba {
    overview_of(
        layout,
        broad.as_grid(),
        max_side,
        Paint::new(r, true, false),
    )
}

/// The overview of `grid`: each pixel the mean of the broad cells it covers,
/// or for a code layer the code at its middle.
pub fn overview_of(layout: &WorldLayout, grid: BroadGrid, max_side: u32, paint: Paint) -> Rgba {
    overview_over(layout, grid, max_side, paint, None)
}

/// [`overview_of`], with `under` (a grid and its paint) shown where `grid` is
/// NaN. A pixel covering both built and unbuilt cells averages to NaN.
pub fn overview_over(
    layout: &WorldLayout,
    grid: BroadGrid,
    max_side: u32,
    paint: Paint,
    under: Option<(BroadGrid, Paint)>,
) -> Rgba {
    let k = layout.overview_factor(max_side) as usize;
    let side = layout.overview_side(max_side) as usize;
    let (a, n) = (layout.broad_apron as usize, layout.broad_cells as usize);
    let values_of = |g: &BroadGrid| {
        let cells = g.cells as usize;
        let at = |x: usize, z: usize| g.values[(a + z) * cells + a + x];
        let mut values = Vec::with_capacity(side * side);
        for oz in 0..side {
            for ox in 0..side {
                if g.nearest {
                    values.push(at((ox * k + k / 2).min(n - 1), (oz * k + k / 2).min(n - 1)));
                    continue;
                }
                let (mut sum, mut count) = (0.0f64, 0u32);
                for z in oz * k..((oz + 1) * k).min(n) {
                    for x in ox * k..((ox + 1) * k).min(n) {
                        sum += f64::from(at(x, z));
                        count += 1;
                    }
                }
                values.push((sum / f64::from(count.max(1))) as f32);
            }
        }
        values
    };
    let under = under.map(|(g, p)| (values_of(&g), p));
    paint_over(
        values_of(&grid),
        under,
        (side as u32, side as u32),
        layout.broad_metres * k as f64,
        paint,
    )
}

/// Region layer `name` over the whole broad grid, apron included: each broad
/// cell takes the detail cell at its centre from its region's file, NaN where
/// that region is not built (or is ocean-only) and in the apron. Reads every
/// built region once, so the zoomed-out map and the colour range cover the
/// whole world.
pub fn region_layer_grid(
    files: &WorldFiles,
    layout: &WorldLayout,
    name: &str,
) -> Result<Vec<f32>, EngineError> {
    let cells = layout.broad_grid_cells() as usize;
    let mut out = vec![f32::NAN; cells * cells];
    let (a, n) = (layout.broad_apron as usize, layout.broad_cells as usize);
    let (per, core) = (layout.per as usize, REGION_CORE_CELLS as usize);
    let side = layout.regions_per_side;
    // The broad cells whose centre detail cell lies in [d0, d0 + core).
    let span = |d0: usize| {
        (d0 / per..=((d0 + core) / per).min(n.saturating_sub(1)))
            .filter(move |b| (d0..d0 + core).contains(&(b * per + per / 2)))
    };
    for rz in 0..side {
        for rx in 0..side {
            let Some(values) = files.load_region_layer((rx, rz), name)? else {
                continue;
            };
            let (d0x, d0z) = (rx as usize * core, rz as usize * core);
            for bz in span(d0z) {
                let dz = bz * per + per / 2 - d0z;
                for bx in span(d0x) {
                    let dx = bx * per + per / 2 - d0x;
                    if let Some(&v) = values.get(dz * core + dx) {
                        out[(a + bz) * cells + a + bx] = v;
                    }
                }
            }
        }
    }
    Ok(out)
}

/// `img` without its one-pixel apron.
pub fn crop_apron(img: &Rgba) -> Rgba {
    let (w, h) = (img.width.saturating_sub(2), img.height.saturating_sub(2));
    let row = img.width as usize * 4;
    let mut pixels = Vec::with_capacity(w as usize * h as usize * 4);
    for z in 1..=h as usize {
        let start = z * row + 4;
        pixels.extend_from_slice(&img.pixels[start..start + w as usize * 4]);
    }
    Rgba {
        width: w,
        height: h,
        pixels,
    }
}
