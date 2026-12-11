//! Tectonics stage (D-10): the first pipeline stage, a coarse kinematic plate
//! history (D-01, D-02, D-03). Rigid plates move over epochs on a grid of about
//! `coarse_cell_m`; the boundary type comes from relative motion. The history runs
//! single-threaded in f64 with fixed-order loops and ties broken by plate rank then
//! cell index (D-19), and the stage writes its fields at full domain resolution
//! (D-14) so the map-file format, `read_cell`, hillshade and the viewer are
//! unchanged. All rules are in real metres and Myr (ENG-03).

use serde::{Deserialize, Serialize};

use crate::continent::ContinentSpec;
use crate::grid::upsample_bspline;
use crate::mapfile::{DType, Layer, LayerData};
use crate::noise;
use crate::params::{COARSE_CELL_BLOCKS, ParamError, resolve_section};
use crate::pipeline::{EngineError, Inputs, LayerSpec, Stage, StageCtx, WorldSpec};

mod contact;
pub mod features;
pub mod history;
mod history_params;
pub mod late;
pub(crate) mod mantle;
mod physical;
mod plates;
pub(crate) mod rules;
mod slabs;
mod subduction;
mod weld;
pub mod world_layout;

pub use history_params::{
    CONTACT_DRIVE_KM2, CONTACT_SCALE_KM, Contact, ContactMeasure, HISTORY_CODE_VERSION,
    HistoryParams, LATE_MYR, Late, LatePlace, OverlapRule, TERRANE_WELD_KM2,
};
pub use mantle::MantleDiag;
pub use physical::{PHYSICAL_CODE_VERSION, PhysicalParams, Rules};

use history::{History, WorldHistory};

const OUTPUTS: &[LayerSpec] = &[
    LayerSpec {
        name: "crust_type",
        units: "code: 1 oceanic, 2 continental",
        meaning: "crust type at the end of the plate history",
        valid: (1.0, 2.0),
        dtype: DType::U8,
        signed: false,
    },
    LayerSpec {
        name: "thickness",
        units: "m",
        meaning: "crustal thickness at the end of the plate history",
        valid: (0.0, 80_000.0),
        dtype: DType::F32,
        signed: false,
    },
    LayerSpec {
        name: "crust_age",
        units: "Myr",
        meaning: "oceanic: Myr since formation; continental: 1000 Myr plus elapsed history time",
        valid: (0.0, 4000.0),
        dtype: DType::F32,
        signed: false,
    },
    LayerSpec {
        name: "plate_id",
        units: "code: plate index 0-15 (rank order)",
        meaning: "plate owning the cell at the end of the plate history",
        valid: (0.0, 15.0),
        dtype: DType::U8,
        signed: false,
    },
    LayerSpec {
        name: "boundary_type",
        units: "code: 0 interior, 1 convergent, 2 divergent, 3 transform",
        meaning: "active plate boundary class from relative plate motion",
        valid: (0.0, 3.0),
        dtype: DType::U8,
        signed: false,
    },
    LayerSpec {
        name: "closing_rate",
        units: "mm/yr",
        meaning: "nominal closing speed across the active boundary (positive converges); 0 in plate interiors",
        valid: (-200.0, 200.0),
        dtype: DType::F32,
        signed: true,
    },
    LayerSpec {
        name: "shear_rate",
        units: "mm/yr",
        meaning: "nominal along-boundary slip (positive left-lateral); 0 in plate interiors",
        valid: (-200.0, 200.0),
        dtype: DType::F32,
        signed: true,
    },
    LayerSpec {
        name: "event_id",
        units: "code: 0 none, 1-255 event id in the tethys report event table",
        meaning: "plate-history episode that last thickened, created or thinned the cell",
        valid: (0.0, 255.0),
        dtype: DType::U8,
        signed: false,
    },
    LayerSpec {
        name: "orogeny_type",
        units: "code: 0 none, 1 collision, 2 arc, 3 rift, 4 strike-slip, 5 accreted terrane, 6 retro-arc fold-thrust belt",
        meaning: "setting of the episode that last thickened, created or thinned the cell",
        valid: (0.0, 6.0),
        dtype: DType::U8,
        signed: false,
    },
    LayerSpec {
        name: "orogeny_age",
        units: "Myr",
        meaning: "Myr since the last orogenic episode touched the cell (0 while active or where orogeny_type is 0)",
        valid: (0.0, 4000.0),
        dtype: DType::F32,
        signed: false,
    },
    LayerSpec {
        name: "plate_edge_dist",
        units: "m",
        meaning: "distance to the nearest active plate boundary",
        valid: (0.0, 3.0e6),
        dtype: DType::F32,
        signed: false,
    },
    LayerSpec {
        name: "trench_depth",
        units: "m",
        meaning: "extra seafloor depth of an active subduction trench on the downgoing plate (0 elsewhere)",
        valid: (0.0, 6000.0),
        dtype: DType::F32,
        signed: false,
    },
    LayerSpec {
        name: "fold_dir",
        units: "degrees (axial)",
        meaning: "axial strike of the last orogeny's folds, from +x toward +z (0 where orogeny_type is 0)",
        valid: (0.0, 180.0),
        dtype: DType::F32,
        signed: false,
    },
    LayerSpec {
        name: "strain",
        units: "ratio",
        meaning: "accumulated horizontal strain (shortening positive, extension negative)",
        valid: (-1.0, 4.0),
        dtype: DType::F32,
        signed: true,
    },
    LayerSpec {
        name: "upper_plate_regime",
        units: "code: 0 none, 1 shortening, 2 neutral, 3 extending",
        meaning: "upper-plate regime of the nearest subduction front from plate motion, on its trench and on its overriding plate behind the arc",
        valid: (0.0, 3.0),
        dtype: DType::U8,
        signed: false,
    },
    LayerSpec {
        name: "shortening_km",
        units: "km",
        meaning: "upper-plate shortening accumulated behind subduction margins; it sets the width of the advancing fold-thrust wedge",
        valid: (0.0, 10_000.0),
        dtype: DType::F32,
        signed: false,
    },
    LayerSpec {
        name: "wedge_position",
        units: "ratio",
        meaning: "position in an active fold-thrust wedge: 0 at its arc-side edge rising toward 1 at its front, 0 outside a wedge",
        valid: (0.0, 1.0),
        dtype: DType::F32,
        signed: false,
    },
    LayerSpec {
        name: "deform_age",
        units: "Myr",
        meaning: "Myr since a rule last thickened the cell without restamping its orogeny (the history length where none did)",
        valid: (0.0, 4000.0),
        dtype: DType::F32,
        signed: false,
    },
    LayerSpec {
        name: "cover_thickness",
        units: "m",
        meaning: "sediment cover above a nominal detachment: thick on old platform and in basins, thin in eroding orogens, none on oceanic crust",
        valid: (0.0, 40_000.0),
        dtype: DType::F32,
        signed: false,
    },
    LayerSpec {
        name: "belt_pos",
        units: "ratio",
        meaning: "position across a collision belt at its last collision stamp: 0 at the suture, 1 at the outermost cell its front stamped on that plate; off collision belts the nearest collision cell's value",
        valid: (0.0, 1.0),
        dtype: DType::F32,
        signed: false,
    },
    LayerSpec {
        name: "belt_fill",
        units: "ratio",
        meaning: "collision crust excess over the local collision ceiling's excess at the last collision stamp (0 empty, 1 full); off collision belts the nearest collision cell's value",
        valid: (0.0, 1.0),
        dtype: DType::F32,
        signed: false,
    },
];

/// Fastest valid `speed_max_mm_yr`. The history scales each step's motion so this
/// speed moves at most `history::MAX_STEP_CELLS` per step, so applied displacement
/// follows `speed_max_mm_yr` (shared with `TectonicsParams::validate`).
pub(super) const SPEED_LIMIT_MM_YR: f32 = 100.0;

/// Upper bound on history steps, ceil(wilson_cycles x cycle_myr / step_myr), so a
/// parameter choice cannot make the history run unboundedly long (T-01.2-01).
pub const MAX_STEPS: u32 = 600;

/// Fewest coarse history cells per domain side (IN-05): below this the plates and
/// fragments have no room to form.
pub const MIN_COARSE_CELLS: u64 = 8;
/// Most coarse history cells per domain side (IN-05, T-01.2-01): bounds the
/// history's cost before any work starts.
pub const MAX_COARSE_CELLS: u64 = 512;
/// Most coarse cells per side of the world's wrapped domain: the widest world
/// (393,216 blocks playable) simulates a 3,072-cell domain.
pub const MAX_WORLD_COARSE_CELLS: u64 = 3072;
/// Most plates on the world path: plate ids stay u8 codes.
pub const MAX_WORLD_PLATES: usize = 255;
const _: () = assert!(world_layout::WORLD_PLATES_MAX <= MAX_WORLD_PLATES);

/// Code version of the world tectonics history, the `world_tectonics` stage
/// of the world key. It changes when world history bytes change; the
/// per-tile stage keeps its own `code_version`.
pub const WORLD_CODE_VERSION: u32 = 9;

/// The world's `event_id` layer: a world history logs more than the 255
/// episodes a per-tile u8 layer can name, so world files store it as u16.
pub const WORLD_EVENT_ID: LayerSpec = LayerSpec {
    name: "event_id",
    units: "code: 0 none, 1-65535 event id in the world event table",
    meaning: "plate-history episode that last thickened, created or thinned the cell",
    valid: (0.0, 65535.0),
    dtype: DType::U16,
    signed: false,
};

/// Largest edge band as a fraction of the domain side (IN-05): two bands of a fifth
/// still leave three fifths of the side for continents.
pub const MAX_EDGE_BAND_FRAC: f64 = 0.2;
/// Fewest coarse history cells per domain side the history uses when the fine
/// grid allows it: a small continent gets cells finer than `coarse_cell_m`, so
/// its outline and belts are not a few blocks of a 4 km staircase (a 210 km
/// domain is 53 cells at 4 km).
pub const MIN_GRID_CELLS: usize = 160;
/// The edge band (`edge_band_m`) and crust's edge fade are at most this fraction
/// of the domain side, so a small domain keeps most of its side for land (two
/// 40 km bands take 38 % of a 210 km side).
pub const EDGE_BAND_SIDE_FRAC: f64 = 0.1;

/// Coarse history cells per side of `spec`'s domain: enough for cells of at most
/// `coarse_cell_m`, and at least `MIN_GRID_CELLS` (never more than the full grid).
pub fn coarse_cells(spec: &ContinentSpec, p: &TectonicsParams) -> usize {
    let side_m = f64::from(spec.width_cells) * spec.metres_per_cell;
    let by_size = (side_m / f64::from(p.coarse_cell_m)).ceil() as usize;
    by_size
        .max(MIN_GRID_CELLS.min(spec.width_cells as usize))
        .max(1)
}

/// The volcanic arc sits at most this fraction of the domain side from the
/// trench, and its half-width is at most `ARC_WIDTH_DISTANCE_FRAC` of that
/// distance. A 300 km domain holds a landmass about 150 km across, where the
/// full `arc_distance_m` is the middle of the continent, and arcs from several
/// subduction episodes then criss-cross the interior instead of lining coasts.
pub const ARC_DISTANCE_SIDE_FRAC: f64 = 0.08;
pub const ARC_WIDTH_DISTANCE_FRAC: f64 = 0.4;

/// Arc distance from the trench and arc half-width, in metres, on a `side_m`
/// domain: `arc_distance_m` and `arc_width_m`, or less on a small domain.
pub fn arc_band_m_for(side_m: f64, p: &TectonicsParams) -> (f64, f64) {
    let distance = f64::from(p.arc_distance_m).min(ARC_DISTANCE_SIDE_FRAC * side_m);
    let width = f64::from(p.arc_width_m).min(ARC_WIDTH_DISTANCE_FRAC * distance);
    (distance, width)
}

/// Arc-side edge (distance from the trench) and width cap, in metres, of the
/// retro-arc wedge on a `side_m` domain (KTD9). The edge is
/// `retro_arc_offset_m` inland of the arc band's inland edge (seaward of it
/// when negative); on a small domain, where the arc moves closer to the trench
/// (`arc_band_m_for`), the offset shrinks by the same factor, so the wedge
/// keeps its place behind the arc. The cap is `wedge_max_width_m`, or
/// `wedge_cap_frac` of the side if that is less: a looser bound than the arc
/// band's, so a small continent still grows a wedge with foothills.
pub fn wedge_band_m_for(side_m: f64, p: &TectonicsParams) -> (f64, f64) {
    let (distance, half) = arc_band_m_for(side_m, p);
    let scale = distance / f64::from(p.arc_distance_m);
    let inner = distance + half + f64::from(p.retro_arc_offset_m) * scale;
    let cap = f64::from(p.wedge_max_width_m).min(f64::from(p.wedge_cap_frac) * side_m);
    (inner, cap)
}

/// Reach of the arc massif inland of the volcanic front, in metres, on a
/// `side_m` domain (KTD10): the massif spans `arc_massif_width_m` from the arc
/// band's seaward edge, so it reaches that width less the band's half-width
/// inland of the front. On a small domain the width shrinks by the arc
/// distance's factor, as `wedge_band_m_for` shrinks the wedge's offset; the
/// reach is never less than the band's half-width.
pub fn massif_reach_m_for(side_m: f64, p: &TectonicsParams) -> f64 {
    let (distance, half) = arc_band_m_for(side_m, p);
    let scale = distance / f64::from(p.arc_distance_m);
    (f64::from(p.arc_massif_width_m) * scale - half).max(half)
}

/// The arc band's inland edge (distance from the trench) and the back-arc band
/// width, in metres, on a `side_m` domain: the width is `backarc_width_m`,
/// shrunk on a small domain by the arc distance's factor as
/// `wedge_band_m_for` shrinks the wedge's offset. The history opens the
/// band at the arc massif's inland edge (`massif_reach_m_for`), and never
/// closer than one margin-collapse reach inland of the arc band's edge.
pub fn backarc_band_m_for(side_m: f64, p: &TectonicsParams) -> (f64, f64) {
    let (distance, half) = arc_band_m_for(side_m, p);
    let scale = distance / f64::from(p.arc_distance_m);
    (distance + half, f64::from(p.backarc_width_m) * scale)
}

/// Width in metres of the band along the border of a `side_m` domain kept free of
/// continental crust: `edge_band_m`, or `EDGE_BAND_SIDE_FRAC` of the side if
/// that is less.
pub fn edge_band_m_for(side_m: f64, p: &TectonicsParams) -> f64 {
    f64::from(p.edge_band_m).min(EDGE_BAND_SIDE_FRAC * side_m)
}

pub struct Tectonics;

const SALT_CODE_WARP_U: u64 = 0x5443_5755; // "TCWU"
const SALT_CODE_WARP_V: u64 = 0x5443_5756; // "TCWV"
/// Largest displacement of the code-upsampling warp, in coarse cells. Below half
/// a cell, so a code moves at most one coarse cell and coarse topology holds.
const CODE_WARP_CELLS: f64 = 0.45;
/// Base wavelength of the code-upsampling warp in coarse cells, and its octaves
/// (the finest is half a coarse cell).
const CODE_WARP_WAVELENGTH_CELLS: f64 = 2.0;
const CODE_WARP_OCTAVES: u32 = 3;
const SALT_FIELD_WARP_U: u64 = 0x5446_5755; // "TFWU"
const SALT_FIELD_WARP_V: u64 = 0x5446_5756; // "TFWV"
/// Scale of the field warp in coarse cells: the world sampler reads every
/// continuous field and every code at a coordinate displaced by this times a
/// normalised gradient noise (typically 1 to 1.5 cells), clamped to
/// `FIELD_WARP_MAX_CELLS`. The history is a raster of coarse cells, and a long
/// straight run of cell edges (a coast, a belt edge, a plate edge) stays
/// straight and axis-aligned however smoothly it is interpolated; displacing
/// the sample point bends every such run into a meander of about a cell.
const FIELD_WARP_CELLS: f64 = 3.0;
/// Largest displacement of the field warp per axis, in coarse cells.
const FIELD_WARP_MAX_CELLS: f64 = 2.0;
/// Base wavelength of the field warp in coarse cells, and its octaves. Long
/// enough that the warp's slope stays well under 1 (no folds: the sampled
/// topology of the history is kept), short enough that a run of a dozen cells
/// is bent.
const FIELD_WARP_WAVELENGTH_CELLS: f64 = 10.0;
const FIELD_WARP_OCTAVES: u32 = 2;

/// Plate history parameters. Lengths are metres, times Myr, speeds mm/yr.
///
/// Tectonic compression (user decision 2026-11-20): the default zone widths are
/// about a quarter of the real ones in findings section 2. A continent is
/// 200-820 km across (8192-32768 blocks at 25 m per block), so real widths
/// (orogens 200-900 km) fill it with one belt; compressed, a collision range
/// is 1600-2400 blocks across and one landmass holds several settings. Heights
/// stay real metres (D-18 maps them to the 1024-block world height).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields, default)]
pub struct TectonicsParams {
    /// Largest side of one coarse history cell (`coarse_cells`: a small domain
    /// gets finer cells).
    pub coarse_cell_m: f32,
    /// History time step.
    pub step_myr: f32,
    /// History depth in Wilson cycles (D-03).
    pub wilson_cycles: u32,
    /// Length of one Wilson cycle.
    pub cycle_myr: f32,
    /// Plate motions are redrawn at every epoch boundary.
    pub epoch_myr: f32,
    /// Fewest plates per continent (D-03).
    pub plates_min: u32,
    /// Most plates per continent (D-03).
    pub plates_max: u32,
    /// Most continental fragments at the start of the history.
    pub fragments_max: u32,
    /// Initial continental area as a fraction of the domain (the IN-06 land-floor input).
    pub continent_area_frac: f32,
    /// Band along the domain border kept free of continental crust; crust entering
    /// it from outside is old ocean. A small domain uses a narrower band
    /// (`edge_band_m_for`).
    pub edge_band_m: f32,
    /// Fastest nominal plate speed.
    pub speed_max_mm_yr: f32,
    /// Initial continental crust thickness.
    pub continental_thickness_m: f32,
    /// Thickness of oceanic crust, old and new.
    pub oceanic_thickness_m: f32,
    /// A boundary is transform when |closing| < transform_ratio x |shear|.
    pub transform_ratio: f32,
    /// Base half-width of the thickened zone either side of a collision suture
    /// (real orogens are 200-900 km wide, findings section 2; compressed, see
    /// the struct note). Once its columns reach
    /// the thickness ceiling a collision widens up to min(2 x this, the domain
    /// diagonal).
    pub collision_zone_m: f32,
    /// Multiplier on collision thickening per km of convergence.
    pub collision_thickening: f32,
    /// Chance that a collision is the plateau kind: a wider belt whose inner
    /// part fills level below the crest (`rules::collision`).
    pub plateau_chance: f32,
    /// Distance of the volcanic arc from the trench on the overriding plate
    /// (really 100-300 km, findings section 2; compressed). A small domain
    /// uses less, and a narrower arc (`arc_band_m_for`).
    pub arc_distance_m: f32,
    /// Half-width of the arc band around `arc_distance_m`: the active
    /// volcanic front, stamped as arc crust.
    pub arc_width_m: f32,
    /// Width of the arc massif (KTD10), from the arc band's seaward edge
    /// inland: the arc's magmatic addition spreads over it, peaking at the
    /// volcanic front (`arc_distance_m`) and falling to nothing at both
    /// edges, so the arc stands on a broad range under a narrow volcanic
    /// crest. Massif cells outside the arc band thicken without taking the
    /// arc record. Arc massifs are about 50-100 km wide; a small domain
    /// uses less, by the arc distance's factor (`massif_reach_m_for`).
    pub arc_massif_width_m: f32,
    /// Net magmatic addition rate at the volcanic front at a 50 mm/yr
    /// closing rate, in km/Myr (KTD10: about 0.3-0.6); it scales with the
    /// closing rate and falls with the massif profile toward its edges.
    pub arc_addition_km_per_myr: f32,
    /// Most crust a margin arc adds at its volcanic front above normal
    /// continental crust (`continental_thickness_m`, standing in for the
    /// pre-arc thickness). Up to 4 km of it spreads over the broad massif and
    /// the rest stands on the arc band alone, so massif crust beyond the band
    /// stays under the report's 5 km belt bar. 10 km over 35 km crust lands
    /// near the Cascades' 40-45 km; only shortening (the retro-arc wedge)
    /// builds Andean 60-70 km roots.
    pub arc_massif_cap_m: f32,
    /// Mean coupling texture of a subduction margin: it scales the
    /// plate-motion regime's shortening and extension rates (KTD11). The
    /// texture varies along each margin as low-frequency noise in the
    /// overriding plate's frame; 0 (with `coupling_contrast` 0) turns
    /// upper-plate deformation off.
    pub coupling_mean: f32,
    /// Spread of the texture along a margin: it is `coupling_mean` plus this
    /// times noise in -1..1. It must stay below `coupling_mean`, so the texture
    /// varies the rates along strike but never switches a margin off; the
    /// regime alone decides whether a margin deforms.
    pub coupling_contrast: f32,
    /// Along-strike wavelength of the coupling noise.
    pub coupling_wavelength_m: f32,
    /// The offset `c` in the upper-plate regime criterion R = Vup + 0.5 Vsub -
    /// c (KTD11): Vup is the overriding plate's trench-normal velocity
    /// (seaward positive) and Vsub the downgoing plate's (trenchward
    /// positive), both in the no-net-rotation frame of all plates.
    pub regime_offset_mm_yr: f32,
    /// Half-width of the neutral band around R = 0: within it a margin keeps
    /// only its arc; above it the upper plate shortens at a rate proportional
    /// to R minus this, below it the upper plate extends at a rate
    /// proportional to minus R minus this.
    pub regime_neutral_mm_yr: f32,
    /// Back-arc stretching rate (1/Myr) per mm/yr of extension beyond the
    /// neutral band, at mean coupling texture: back-arc crust thins by
    /// exp(-rate x Myr), down to `backarc_min_thickness_m`.
    pub backarc_extension_per_mm_yr: f32,
    /// Thinnest crust back-arc extension leaves. Continental back-arc basins
    /// such as the Pannonian basin and the Aegean thin crust to about 25 km;
    /// back-arc seafloor spreading is out of scope. Above
    /// `breakup_thickness_m`, so back-arc thinning alone never brings a rift
    /// through the same crust to breakup.
    pub backarc_min_thickness_m: f32,
    /// Width of the back-arc band an extending margin thins, starting at the
    /// arc massif's inland edge, and at least one margin-collapse reach
    /// (`margin_taper_m` plus the upsampling reach) inland of the arc band,
    /// so the basin never pulls the volcanic front down (real back-arc
    /// basins are 100-400 km wide;
    /// compressed, see the struct note). A small domain uses less, by the arc
    /// distance's factor (`backarc_band_m_for`).
    pub backarc_width_m: f32,
    /// Gap between the inland edge of the arc band and the arc-side edge of
    /// the retro-arc fold-thrust wedge; negative overlaps the wedge with the
    /// arc's inland half (down to `-arc_width_m`, the arc front). Arc cells
    /// keep their arc record either way, so an overlap only moves the wedge's
    /// high interior under the arc and lets the belt rise right behind it. A
    /// small domain uses less (`wedge_band_m_for`).
    pub retro_arc_offset_m: f32,
    /// Widest a retro-arc wedge grows behind its arc-side edge (real retro-arc
    /// belts such as the Subandean ranges are 100-300 km wide; compressed, see
    /// the struct note). A small domain uses `wedge_cap_frac` of its side if
    /// that is less (`wedge_band_m_for`).
    pub wedge_max_width_m: f32,
    /// Widest a retro-arc wedge grows as a fraction of the domain side: looser
    /// than the arc band's `ARC_DISTANCE_SIDE_FRAC`, so a small continent
    /// still forms foothills.
    pub wedge_cap_frac: f32,
    /// Critical taper of the retro-arc wedge in degrees (surface slope plus
    /// detachment dip; frictional fold-thrust belts are about 4-9 degrees). A
    /// wedge grown by S km of shortening over cover h is W = sqrt(2 S h /
    /// tan(taper)) wide (KTD9), compressed like the other zone widths, so a
    /// lower taper gives wider wedges.
    pub wedge_taper_deg: f32,
    /// Share of a fully coupled margin's convergence taken up as upper-plate
    /// shortening; it widens the retro-arc wedge and thickens it like a
    /// collision zone.
    pub shortening_gain: f32,
    /// Thickest crust upper-plate shortening builds, over the inner half of
    /// the wedge (the ceiling then falls to `continental_thickness_m` at its
    /// front). Andean retro-arc crust is 60-70 km (findings section 2); the
    /// wedge keeps the crust it absorbs, so a long, strongly coupled margin
    /// fills to this ceiling and widens into a broad high belt instead of
    /// rising to the collision ceiling.
    pub retro_arc_max_thickness_m: f32,
    /// Sediment cover (above a nominal detachment) that stable continental
    /// platform approaches (KTD13); rift and back-arc basins and wedge
    /// forelands approach twice this. Thicker cover grows wider wedges.
    pub cover_max_m: f32,
    /// E-folding time of cover growth toward that thickness.
    pub cover_growth_myr: f32,
    /// E-folding time of cover loss in orogen hinterlands (crust 10 km or
    /// more above `continental_thickness_m`).
    pub cover_erosion_myr: f32,
    /// Width of the trench on the downgoing plate, from the subduction front.
    pub trench_width_m: f32,
    /// Extra seafloor depth at the trench axis at full closing rate (D-05).
    pub trench_depth_m: f32,
    /// Chance that an open half-cycle starts by rifting the largest continent. It
    /// applies to every open half except the last, which always rifts the
    /// reference continent (user gap decision 2026-11-19).
    pub rift_chance: f32,
    /// Half-width of the thinning zone either side of a rift axis.
    pub rift_zone_m: f32,
    /// Crust thickness at which a rift breaks up into new ocean.
    pub breakup_thickness_m: f32,
    /// Half-width of the strike-slip zone either side of a transform boundary.
    pub transform_zone_m: f32,
    /// Chance that the layout adds one microcontinent on its own microplate (D-03).
    pub microcontinent_chance: f32,
    /// Oceanic crust thicker than this (an island arc) accretes as a terrane
    /// instead of subducting under a continent.
    pub accrete_thickness_m: f32,
    /// E-folding time of an orogen's excess thickness once its episode ends.
    pub relax_myr: f32,
    /// Distance over which continental excess thickness (above
    /// `continental_thickness_m`) ramps up inland of oceanic or thinned crust,
    /// so thickened crust never sits against the sea (orogens collapse and
    /// erode at margins).
    pub margin_taper_m: f32,
}

impl Default for TectonicsParams {
    fn default() -> Self {
        Self {
            coarse_cell_m: 4000.0,
            step_myr: 2.0,
            wilson_cycles: 2,
            cycle_myr: 250.0,
            epoch_myr: 50.0,
            plates_min: 4,
            plates_max: 8,
            fragments_max: 2,
            continent_area_frac: 0.30,
            // 0.2 x the 204800 m side of the smallest default continent (8192
            // blocks at 25 m per block) is 40960 m, so check_spec passes.
            edge_band_m: 40_000.0,
            speed_max_mm_yr: 60.0,
            continental_thickness_m: 35_000.0,
            oceanic_thickness_m: 7000.0,
            transform_ratio: 0.5,
            collision_zone_m: 20_000.0,
            // About a seventh of the India-Asia rate (`rules::COLLISION_M_PER_KM`):
            // only a long-lived collision reaches full height, so 12-20 % of
            // land is above 1500 m on average (user target 2026-11-20) and not
            // 40 %.
            collision_thickening: 0.13,
            plateau_chance: 0.25,
            arc_distance_m: 50_000.0,
            arc_width_m: 10_000.0,
            // U11 (KTD10): at full domain size the massif reaches 90 km
            // inland of the front, so crust 1 km or more above normal spans
            // more than three times the 20 km arc band (2 km or more, about
            // 70 km); the 16384-block review domain uses 0.66 of the width.
            // 0.4 km/Myr fills the 10 km cap at the front in 25 Myr at
            // 50 mm/yr.
            arc_massif_width_m: 100_000.0,
            arc_addition_km_per_myr: 0.4,
            arc_massif_cap_m: 10_000.0,
            // U12 (KTD11): the plate-motion regime decides where margins
            // deform; the texture only varies the rate along strike, between
            // 0.4 and 1.6 of the regime's rate.
            coupling_mean: 1.0,
            coupling_contrast: 0.6,
            coupling_wavelength_m: 400_000.0,
            // Set in U12 and kept by the U16 survey. Across the five survey
            // seeds at 16k (2026-11-23), active trench length was 71 %
            // shortening and 18 % neutral at c = 0; at c = 20, 42 % shortening,
            // 32 % neutral and 26 % extending; neutral peaks near a third
            // between c = 20 and 30, and from c = 30 extension dominates
            // (about 40 %) and retro-arc belts become rare. At their default
            // sizes after U15 (U16 survey) the same seeds pool to 33 %
            // shortening, 35 % neutral and 31 % extending, with all three
            // regimes on every seed. The neutral band is the published
            // 10 mm/yr.
            regime_offset_mm_yr: 20.0,
            regime_neutral_mm_yr: 10.0,
            // At 20 mm/yr of extension, 0.01/Myr: 35 km crust thins to about
            // 21 km over 50 Myr, a basin below sea level.
            backarc_extension_per_mm_yr: 0.0005,
            backarc_width_m: 40_000.0,
            // Survey seed 8 (2026-11-23): thinning back-arc crust down to the
            // breakup floor broke the final rift up 42 Myr early, so its half
            // drifted too far to collide again in the final close half.
            backarc_min_thickness_m: 25_000.0,
            // Survey 2026-11-23 (02.1-SURVEY.md): the band starts at the arc
            // front, so the belt rises right behind the arc instead of past a
            // strip of plain land; 60 km gives room for several fold ridges.
            // At gain 0.15 belts stood a few hundred metres high and read as
            // corrugated plains; at 0.7 strongly coupled segments fill the
            // 62 km ceiling (about 4.5 km of relief, the arc's height) while
            // weakly coupled ones stay low or below the stamping threshold.
            // Without the ceiling a long-coupled segment reached the 75 km
            // collision cap and stood 6.5 km high (surface y 994).
            retro_arc_offset_m: -10_000.0,
            // U10 (KTD9): the fixed 60 km band becomes a wedge whose width
            // follows accumulated shortening. 150 km is a compressed broad
            // retro-arc system; on most continents the side fraction binds
            // first (0.15: 31 km on an 8192-block continent, beyond the 20 km
            // band it replaces there, and 61 km at 16384 blocks).
            wedge_max_width_m: 150_000.0,
            wedge_cap_frac: 0.15,
            // Within the frictional fold-thrust range (4-9 degrees). At 6
            // degrees (2026-11-23) one seed-15 collision-belt cell at the
            // edge of a wedge stood at 1519 m on 39 988 m crust, 12 m short of
            // criterion 5's thickened-crust bar; 7 and 8 pass, 5 does not.
            // The U16 survey kept 7: peak heights are accepted as they are
            // (R2 revised 2026-11-23), so belt heights were not retuned.
            wedge_taper_deg: 7.0,
            shortening_gain: 0.7,
            retro_arc_max_thickness_m: 70_000.0,
            // Cratonic platform cover is a few kilometres; foreland basins
            // reach about twice that. Cover reaches 63 % of its target in
            // 100 Myr and an orogen hinterland loses it over about 30 Myr.
            cover_max_m: 4000.0,
            cover_growth_myr: 100.0,
            cover_erosion_myr: 30.0,
            trench_width_m: 24_000.0,
            trench_depth_m: 2500.0,
            rift_chance: 0.6,
            // Narrower than `collision_zone_m`: the final Wilson cycle closes on
            // a rifted margin, and a collision only rebuilds thinned crust inside
            // its own zone. At 24 km the mountain share fell from 16 % to 8 %.
            rift_zone_m: 16_000.0,
            breakup_thickness_m: 15_000.0,
            transform_zone_m: 8000.0,
            microcontinent_chance: 0.35,
            // Island arcs grow toward 20 km (rules::ISLAND_ARC_THICKNESS_M) at
            // `arc_addition_km_per_myr`, so the threshold sits below that.
            accrete_thickness_m: 15_000.0,
            relax_myr: 150.0,
            margin_taper_m: 24_000.0,
        }
    }
}

/// Inclusive `(lo, hi)` bounds `validate` enforces on the four parameters the
/// world path shifts (`history::world_params`). Defined once so `validate`
/// and the world clamp cannot drift apart.
pub(crate) const REGIME_OFFSET_MM_YR_BOUNDS: (f32, f32) = (-100.0, 100.0);
pub(crate) const REGIME_NEUTRAL_MM_YR_BOUNDS: (f32, f32) = (0.0, 50.0);
pub(crate) const WEDGE_MAX_WIDTH_M_BOUNDS: (f32, f32) = (10_000.0, 600_000.0);
pub(crate) const WEDGE_TAPER_DEG_BOUNDS: (f32, f32) = (1.0, 20.0);

impl TectonicsParams {
    /// Range checks naming `tectonics.{field}`. NaN fails every range check.
    fn validate(&self) -> Result<(), ParamError> {
        let ranges: [(&str, f32, f32, f32); 45] = [
            ("coarse_cell_m", self.coarse_cell_m, 2000.0, 5000.0),
            ("step_myr", self.step_myr, 0.5, 5.0),
            ("cycle_myr", self.cycle_myr, 100.0, 400.0),
            ("epoch_myr", self.epoch_myr, 10.0, 200.0),
            ("continent_area_frac", self.continent_area_frac, 0.15, 0.60),
            ("edge_band_m", self.edge_band_m, 1000.0, 200_000.0),
            (
                "speed_max_mm_yr",
                self.speed_max_mm_yr,
                10.0,
                SPEED_LIMIT_MM_YR,
            ),
            (
                "continental_thickness_m",
                self.continental_thickness_m,
                25_000.0,
                45_000.0,
            ),
            (
                "oceanic_thickness_m",
                self.oceanic_thickness_m,
                4000.0,
                10_000.0,
            ),
            ("transform_ratio", self.transform_ratio, 0.0, 4.0),
            (
                "collision_zone_m",
                self.collision_zone_m,
                20_000.0,
                450_000.0,
            ),
            ("collision_thickening", self.collision_thickening, 0.0, 4.0),
            ("plateau_chance", self.plateau_chance, 0.0, 1.0),
            ("arc_distance_m", self.arc_distance_m, 20_000.0, 300_000.0),
            ("arc_width_m", self.arc_width_m, 10_000.0, 150_000.0),
            (
                "arc_massif_width_m",
                self.arc_massif_width_m,
                20_000.0,
                400_000.0,
            ),
            (
                "arc_addition_km_per_myr",
                self.arc_addition_km_per_myr,
                0.05,
                3.0,
            ),
            ("arc_massif_cap_m", self.arc_massif_cap_m, 1000.0, 30_000.0),
            ("coupling_mean", self.coupling_mean, 0.0, 2.0),
            ("coupling_contrast", self.coupling_contrast, 0.0, 2.0),
            (
                "regime_offset_mm_yr",
                self.regime_offset_mm_yr,
                REGIME_OFFSET_MM_YR_BOUNDS.0,
                REGIME_OFFSET_MM_YR_BOUNDS.1,
            ),
            (
                "regime_neutral_mm_yr",
                self.regime_neutral_mm_yr,
                REGIME_NEUTRAL_MM_YR_BOUNDS.0,
                REGIME_NEUTRAL_MM_YR_BOUNDS.1,
            ),
            (
                "backarc_extension_per_mm_yr",
                self.backarc_extension_per_mm_yr,
                0.0,
                0.01,
            ),
            ("backarc_width_m", self.backarc_width_m, 0.0, 300_000.0),
            (
                "backarc_min_thickness_m",
                self.backarc_min_thickness_m,
                8000.0,
                45_000.0,
            ),
            (
                "coupling_wavelength_m",
                self.coupling_wavelength_m,
                50_000.0,
                2_000_000.0,
            ),
            (
                "retro_arc_offset_m",
                self.retro_arc_offset_m,
                -150_000.0,
                100_000.0,
            ),
            (
                "wedge_max_width_m",
                self.wedge_max_width_m,
                WEDGE_MAX_WIDTH_M_BOUNDS.0,
                WEDGE_MAX_WIDTH_M_BOUNDS.1,
            ),
            ("wedge_cap_frac", self.wedge_cap_frac, 0.02, 0.3),
            (
                "wedge_taper_deg",
                self.wedge_taper_deg,
                WEDGE_TAPER_DEG_BOUNDS.0,
                WEDGE_TAPER_DEG_BOUNDS.1,
            ),
            ("shortening_gain", self.shortening_gain, 0.0, 2.0),
            ("cover_max_m", self.cover_max_m, 500.0, 15_000.0),
            ("cover_growth_myr", self.cover_growth_myr, 10.0, 2000.0),
            ("cover_erosion_myr", self.cover_erosion_myr, 5.0, 1000.0),
            (
                "retro_arc_max_thickness_m",
                self.retro_arc_max_thickness_m,
                40_000.0,
                75_000.0,
            ),
            ("trench_width_m", self.trench_width_m, 10_000.0, 200_000.0),
            ("trench_depth_m", self.trench_depth_m, 0.0, 5000.0),
            ("rift_chance", self.rift_chance, 0.0, 1.0),
            ("rift_zone_m", self.rift_zone_m, 10_000.0, 150_000.0),
            (
                "breakup_thickness_m",
                self.breakup_thickness_m,
                8000.0,
                25_000.0,
            ),
            ("transform_zone_m", self.transform_zone_m, 5000.0, 80_000.0),
            (
                "microcontinent_chance",
                self.microcontinent_chance,
                0.0,
                1.0,
            ),
            (
                "accrete_thickness_m",
                self.accrete_thickness_m,
                12_000.0,
                35_000.0,
            ),
            ("relax_myr", self.relax_myr, 20.0, 1000.0),
            ("margin_taper_m", self.margin_taper_m, 4000.0, 200_000.0),
        ];
        for (field, value, lo, hi) in ranges {
            if !(lo..=hi).contains(&value) {
                return Err(tectonics_error(
                    field,
                    &format!("must be finite and in {lo}..={hi}"),
                ));
            }
        }
        let counts = [
            ("wilson_cycles", self.wilson_cycles, 1, 3),
            ("plates_min", self.plates_min, 2, 8),
            ("plates_max", self.plates_max, 2, 8),
            ("fragments_max", self.fragments_max, 1, 2),
        ];
        for (field, value, lo, hi) in counts {
            if !(lo..=hi).contains(&value) {
                return Err(tectonics_error(field, &format!("must be in {lo}..={hi}")));
            }
        }
        if self.retro_arc_max_thickness_m <= self.continental_thickness_m {
            return Err(tectonics_error(
                "retro_arc_max_thickness_m",
                "must exceed tectonics.continental_thickness_m",
            ));
        }
        if self.arc_massif_width_m < 2.0 * self.arc_width_m {
            return Err(tectonics_error(
                "arc_massif_width_m",
                "must be at least twice tectonics.arc_width_m (the massif holds the arc band)",
            ));
        }
        if self.retro_arc_offset_m < -self.arc_width_m {
            return Err(tectonics_error(
                "retro_arc_offset_m",
                "must not be below -tectonics.arc_width_m (the band would start seaward \
                 of the arc front)",
            ));
        }
        if self.backarc_min_thickness_m < self.breakup_thickness_m {
            return Err(tectonics_error(
                "backarc_min_thickness_m",
                "must not be below tectonics.breakup_thickness_m",
            ));
        }
        let switched_off = self.coupling_mean == 0.0 && self.coupling_contrast == 0.0;
        if self.coupling_contrast >= self.coupling_mean && !switched_off {
            return Err(tectonics_error(
                "coupling_contrast",
                "must be below tectonics.coupling_mean (the texture never switches a margin \
                 off), or 0 with coupling_mean 0",
            ));
        }
        if self.plates_min > self.plates_max {
            return Err(tectonics_error(
                "plates_min",
                "must not exceed tectonics.plates_max",
            ));
        }
        if self.steps() > u64::from(MAX_STEPS) {
            return Err(tectonics_error(
                "step_myr",
                &format!(
                    "gives more than {MAX_STEPS} steps for wilson_cycles x cycle_myr; \
                     use a larger step"
                ),
            ));
        }
        Ok(())
    }

    /// Number of history steps: ceil(wilson_cycles x cycle_myr / step_myr).
    fn steps(&self) -> u64 {
        let total = f64::from(self.wilson_cycles) * f64::from(self.cycle_myr);
        (total / f64::from(self.step_myr)).ceil() as u64
    }
}

fn tectonics_error(field: &str, message: &str) -> ParamError {
    ParamError {
        field: format!("tectonics.{field}"),
        message: message.to_owned(),
    }
}

/// Re-runs the plate history from resolved parameter bytes. Public because the
/// report re-derives the history on demand (D-22) from the same canonical bytes the
/// stage used.
pub fn history_for(spec: &ContinentSpec, params_json: &[u8]) -> Result<History, EngineError> {
    let p: TectonicsParams =
        serde_json::from_slice(params_json).map_err(|e| EngineError::Stage {
            stage: "tectonics",
            message: format!("bad resolved parameters: {e}"),
        })?;
    Ok(history::run(spec, &p))
}

/// Runs the whole-world plate history of `spec` on its wrapped domain at the
/// world's 4.8 km coarse cell (`history::run_world`) under the legacy
/// `history` rules (`HistoryParams::default`). Coarse fields only: the broad
/// and regional passes sample them later.
pub fn world_history(
    spec: &WorldSpec,
    p: &TectonicsParams,
    physical: &PhysicalParams,
) -> Result<WorldHistory, EngineError> {
    world_history_with(spec, p, physical, &HistoryParams::default())
}

/// [`world_history`] under the `history` rules `history`.
pub fn world_history_with(
    spec: &WorldSpec,
    p: &TectonicsParams,
    physical: &PhysicalParams,
    history: &HistoryParams,
) -> Result<WorldHistory, EngineError> {
    world_history_reporting(spec, p, physical, history, &|_, _| {})
}

/// [`world_history_with`] that calls `on_step(done, total)` after every
/// history step. It only reports: the history is the same bytes.
pub fn world_history_reporting(
    spec: &WorldSpec,
    p: &TectonicsParams,
    physical: &PhysicalParams,
    history: &HistoryParams,
    on_step: &dyn Fn(usize, usize),
) -> Result<WorldHistory, EngineError> {
    p.validate().map_err(EngineError::Param)?;
    physical.validate().map_err(EngineError::Param)?;
    let n = spec.geometry.domain_coarse_cells();
    let n = u64::try_from(n)
        .ok()
        .filter(|n| (MIN_COARSE_CELLS..=MAX_WORLD_COARSE_CELLS).contains(n))
        .ok_or_else(|| EngineError::Stage {
            stage: "tectonics",
            message: format!(
                "world domain of {n} coarse cells is outside \
                 {MIN_COARSE_CELLS}..={MAX_WORLD_COARSE_CELLS}"
            ),
        })?;
    if physical.rules == Rules::Physical {
        mantle::solve_cells(n as usize)?;
    }
    Ok(history::run_world_reporting(
        spec.salt, n as usize, p, physical, history, on_step,
    ))
}

/// Samples a world history's coarse fields at points of the playable world,
/// given in playable blocks (north-west corner at (0, 0)); playable block `p`
/// lies at domain block `(p + offset) mod domain_blocks` on each axis (the
/// crop). Continuous fields take the wrapped cubic B-spline
/// (`torus::sample_bspline`), axial angles the doubled-angle form of it, and
/// codes one coarse cell picked by a weighted vote (`WorldSampler::code_cell`)
/// of the 4 x 4 B-spline taps; every sample is read at a coordinate displaced
/// by the field warp (`FIELD_WARP_CELLS`), codes by a second, finer
/// band-limited warp as well (the one of the per-tile `code_index`), all keyed
/// by the world salt at playable coordinates. A sample depends only on its
/// world position, so the broad grid and every region read the same
/// tectonics where they meet.
pub struct WorldSampler {
    n: usize,
    salt: u64,
    offset: (f64, f64),
    domain_blocks: f64,
}

impl WorldSampler {
    pub fn new(n: usize, salt: u64, offset_blocks: (i64, i64), domain_blocks: i64) -> Self {
        WorldSampler {
            n,
            salt,
            offset: (offset_blocks.0 as f64, offset_blocks.1 as f64),
            domain_blocks: domain_blocks as f64,
        }
    }

    /// Domain block of playable block (`x`, `z`).
    fn domain(&self, x: f64, z: f64) -> (f64, f64) {
        (
            crate::torus::wrap_period(x + self.offset.0, self.domain_blocks),
            crate::torus::wrap_period(z + self.offset.1, self.domain_blocks),
        )
    }

    /// The field warp at playable block (`x`, `z`): the displacement in
    /// coarse cells (u, v) that every sample is read at, at most
    /// `FIELD_WARP_MAX_CELLS` per axis.
    fn field_warp(&self, x: f64, z: f64) -> (f64, f64) {
        let cell = COARSE_CELL_BLOCKS as f64;
        let (u, v) = (x / cell, z / cell);
        let warp = |salt: u64| {
            let d = noise::fbm(
                self.salt,
                salt,
                (0, 0),
                FIELD_WARP_OCTAVES,
                2.0,
                0.5,
                u / FIELD_WARP_WAVELENGTH_CELLS,
                v / FIELD_WARP_WAVELENGTH_CELLS,
            );
            (FIELD_WARP_CELLS * d).clamp(-FIELD_WARP_MAX_CELLS, FIELD_WARP_MAX_CELLS)
        };
        (warp(SALT_FIELD_WARP_U), warp(SALT_FIELD_WARP_V))
    }

    /// A continuous coarse field at playable block (`x`, `z`), read at the
    /// field-warped position.
    pub fn continuous(&self, field: &[f64], x: f64, z: f64) -> f64 {
        self.continuous_fields([field], x, z)[0]
    }

    /// Sample layers at one playable position using a single field warp.
    pub(crate) fn continuous_fields<const N: usize>(
        &self,
        fields: [&[f64]; N],
        x: f64,
        z: f64,
    ) -> [f64; N] {
        let cell = COARSE_CELL_BLOCKS as f64;
        let (dx, dz) = self.domain(x, z);
        let (wu, wv) = self.field_warp(x, z);
        crate::torus::sample_bspline_fields(fields, self.n, cell, dx + wu * cell, dz + wv * cell)
    }

    /// An axial angle field (degrees, [0, 180)) at playable block (`x`, `z`),
    /// from its doubled-angle components (`axial_components`).
    pub fn axial(&self, (cos, sin): (&[f64], &[f64]), x: f64, z: f64) -> f64 {
        let [cos, sin] = self.continuous_fields([cos, sin], x, z);
        let v = axial_angle(cos, sin);
        if v >= 180.0 { 0.0 } else { v }
    }

    /// The warped coarse coordinate of playable block (`x`, `z`) in cells
    /// (not wrapped): the domain position plus the field warp and a finer
    /// band-limited displacement of at most `CODE_WARP_CELLS` per axis.
    fn warped(&self, x: f64, z: f64) -> (f64, f64) {
        let cell = COARSE_CELL_BLOCKS as f64;
        let (u, v) = (x / cell, z / cell);
        let warp = |salt: u64| {
            let d = noise::fbm(
                self.salt,
                salt,
                (0, 0),
                CODE_WARP_OCTAVES,
                2.0,
                0.5,
                u / CODE_WARP_WAVELENGTH_CELLS,
                v / CODE_WARP_WAVELENGTH_CELLS,
            );
            (CODE_WARP_CELLS * d).clamp(-CODE_WARP_CELLS, CODE_WARP_CELLS)
        };
        let (dx, dz) = self.domain(x, z);
        let (wu, wv) = self.field_warp(x, z);
        (
            dx / cell + wu + warp(SALT_CODE_WARP_U),
            dz / cell + wv + warp(SALT_CODE_WARP_V),
        )
    }

    /// The coarse cell whose codes playable block (`x`, `z`) takes, the same
    /// cell for every code layer so they stay consistent with each other.
    ///
    /// The 16 B-spline taps of the warped coordinate (laid out as in
    /// `torus::sample_bspline`, weight `wx * wz`) vote for their cell's key
    /// (`code_keys`): the key with the largest summed weight wins, the first
    /// key met in tap order on an exact tie. The nearest cell (the one
    /// containing the warped coordinate, always a tap) answers if its key wins
    /// or ties for the win; otherwise the heaviest tap with the winning key
    /// does (ties to the first in tap order). Code boundaries so become
    /// iso-lines of a B-spline indicator, smooth
    /// curves rather than cell edges. A one-cell strip survives (its indicator
    /// peaks at 2/3, and stays above 1/2 within 0.45 cells of its centre line,
    /// which the sample point never leaves except by the warp, a smooth
    /// displacement that bends the strip but does not cut it); a
    /// lone cell inside one other key does not (at most 4/9).
    pub fn code_cell(&self, keys: &[u32], x: f64, z: f64) -> usize {
        let (pu, pv) = self.warped(x, z);
        self.vote(keys, pu, pv)
    }

    /// The vote of `code_cell` at warped coarse coordinate (`pu`, `pv`) in
    /// cells.
    fn vote(&self, keys: &[u32], pu: f64, pv: f64) -> usize {
        let n = self.n as i64;
        let nearest = {
            let i = (pu.floor() as i64).rem_euclid(n);
            let j = (pv.floor() as i64).rem_euclid(n);
            j as usize * self.n + i as usize
        };
        let taps = |p: f64| -> ([usize; 4], [f64; 4]) {
            let u = p - 0.5;
            let base = u.floor();
            let t = u - base;
            let base = base as i64;
            let index = [base - 1, base, base + 1, base + 2].map(|k| k.rem_euclid(n) as usize);
            (index, crate::grid::bspline_weights(t))
        };
        let (xi, xw) = taps(pu);
        let (zi, zw) = taps(pv);
        // The distinct keys among the taps with their summed weights, in the
        // order first met; no map, so the order is fixed.
        let mut votes = [(0u32, 0.0f64); 16];
        let mut distinct = 0;
        let mut tap_cells = [0usize; 16];
        let mut tap_weights = [0.0f64; 16];
        for (jz, &row) in zi.iter().enumerate() {
            for (ix, &col) in xi.iter().enumerate() {
                let tap = jz * 4 + ix;
                let cell = row * self.n + col;
                let w = xw[ix] * zw[jz];
                tap_cells[tap] = cell;
                tap_weights[tap] = w;
                let key = keys[cell];
                match votes[..distinct].iter().position(|v| v.0 == key) {
                    Some(at) => votes[at].1 += w,
                    None => {
                        votes[distinct] = (key, w);
                        distinct += 1;
                    }
                }
            }
        }
        let mut best = votes[0];
        for &vote in &votes[1..distinct] {
            if vote.1 > best.1 {
                best = vote;
            }
        }
        let nearest_key = keys[nearest];
        let nearest_sum = votes[..distinct]
            .iter()
            .find(|v| v.0 == nearest_key)
            .map_or(0.0, |v| v.1);
        if nearest_sum >= best.1 {
            return nearest;
        }
        let mut pick = usize::MAX;
        for tap in 0..16 {
            if keys[tap_cells[tap]] == best.0
                && (pick == usize::MAX || tap_weights[tap] > tap_weights[pick])
            {
                pick = tap;
            }
        }
        tap_cells[pick]
    }
}

/// The key `WorldSampler::code_cell` votes on, per world cell: crust type,
/// orogeny type and event id packed together, so a winning cell carries every
/// code layer consistently.
pub fn code_keys(crust_type: &[u8], orogeny_type: &[u8], event_id: &[u16]) -> Vec<u32> {
    crust_type
        .iter()
        .zip(orogeny_type)
        .zip(event_id)
        .map(|((&c, &o), &e)| u32::from(c) << 24 | u32::from(o) << 16 | u32::from(e))
        .collect()
}

/// The doubled-angle components (cos 2theta, sin 2theta) of an axial-angle
/// field in degrees, for `WorldSampler::axial`.
pub fn axial_components(field: &[f64]) -> (Vec<f64>, Vec<f64>) {
    field.iter().map(|&a| axial_vector(a)).unzip()
}

impl Stage for Tectonics {
    fn name(&self) -> &'static str {
        "tectonics"
    }

    fn code_version(&self) -> u32 {
        28
    }

    fn inputs(&self) -> &'static [(&'static str, &'static str)] {
        &[]
    }

    fn outputs(&self) -> &'static [LayerSpec] {
        OUTPUTS
    }

    fn resolve_params(&self, section: Option<&serde_json::Value>) -> Result<Vec<u8>, ParamError> {
        let (params, bytes): (TectonicsParams, Vec<u8>) = resolve_section(section, "tectonics")?;
        params.validate()?;
        Ok(bytes)
    }

    fn check_spec(&self, spec: &ContinentSpec, params_json: &[u8]) -> Result<(), ParamError> {
        let p: TectonicsParams = serde_json::from_slice(params_json).map_err(|e| ParamError {
            field: "tectonics".to_owned(),
            message: format!("bad resolved parameters: {e}"),
        })?;
        let side_m = f64::from(spec.width_cells) * spec.metres_per_cell;
        let band_limit = MAX_EDGE_BAND_FRAC * side_m;
        if f64::from(p.edge_band_m) > band_limit {
            return Err(tectonics_error(
                "edge_band_m",
                &format!(
                    "must be at most {band_limit} m (0.2 x the {side_m} m domain side) \
                     for this continent"
                ),
            ));
        }
        // The floor is on what `coarse_cell_m` gives (IN-05: a domain narrower
        // than eight of its cells is refused); the cap is on the cells used.
        let by_size = (side_m / f64::from(p.coarse_cell_m)).ceil() as u64;
        let n = if by_size < MIN_COARSE_CELLS {
            by_size
        } else {
            coarse_cells(spec, &p) as u64
        };
        if !(MIN_COARSE_CELLS..=MAX_COARSE_CELLS).contains(&n) {
            return Err(tectonics_error(
                "coarse_cell_m",
                &format!(
                    "gives {n} coarse cells across the {side_m} m domain side; \
                     must give {MIN_COARSE_CELLS}..={MAX_COARSE_CELLS}"
                ),
            ));
        }
        Ok(())
    }

    fn run(
        &self,
        ctx: &StageCtx,
        _inputs: &Inputs,
        params_json: &[u8],
    ) -> Result<Vec<Layer>, EngineError> {
        let h = history_for(ctx.spec, params_json)?;
        let w = ctx.spec.width_cells as usize;
        debug_assert_eq!(ctx.spec.width_cells, ctx.spec.height_cells);
        // Continuous fields: cubic B-spline (no facet grid, stays inside `valid`);
        // codes: nearest at a warped coordinate; fold direction: doubled angle
        // (RESEARCH Pattern 6).
        let continuous = |field: &[f64]| LayerData::F32(upsample_bspline(field, h.n, w));
        let index = code_index(h.n, w, ctx.spec.seed, ctx.spec.k);
        let code = |field: &[u8]| LayerData::U8(index.iter().map(|&k| field[k]).collect());
        let layers = [
            ("crust_type", code(&h.crust_type)),
            ("thickness", continuous(&h.thickness)),
            ("crust_age", continuous(&h.age)),
            ("plate_id", code(&h.plate_id)),
            ("boundary_type", code(&h.boundary_type)),
            ("closing_rate", continuous(&h.closing_rate)),
            ("shear_rate", continuous(&h.shear_rate)),
            ("event_id", code(&h.event_id)),
            ("orogeny_type", code(&h.orogeny_type)),
            ("orogeny_age", continuous(&h.orogeny_age)),
            ("plate_edge_dist", continuous(&h.plate_edge_dist)),
            ("trench_depth", continuous(&h.trench_depth)),
            (
                "fold_dir",
                LayerData::F32(upsample_axial(&h.fold_dir, h.n, w)),
            ),
            ("strain", continuous(&h.strain)),
            ("upper_plate_regime", code(&h.upper_plate_regime)),
            ("shortening_km", continuous(&h.shortening_km)),
            ("wedge_position", continuous(&h.wedge_position)),
            ("deform_age", continuous(&h.deform_age)),
            ("cover_thickness", continuous(&h.cover_thickness)),
            ("belt_pos", continuous(&h.belt_pos)),
            ("belt_fill", continuous(&h.belt_fill)),
        ];
        Ok(layers
            .into_iter()
            .map(|(name, data)| Layer {
                name: name.to_owned(),
                data,
            })
            .collect())
    }
}

/// Doubled-angle upsampling of an n x n axial-angle field in degrees (RESEARCH
/// Pattern 6): cos 2theta and sin 2theta are upsampled with the B-spline and
/// theta = atan2(s, c) / 2, so the 0/180 wrap never blends through 90 (an angle is
/// never interpolated as a scalar). atan2(0, 0) is 0, so there is no NaN.
fn upsample_axial(coarse: &[f64], n: usize, w: usize) -> Vec<f32> {
    let (c, s): (Vec<f64>, Vec<f64>) = coarse.iter().map(|&a| axial_vector(a)).unzip();
    let (c, s) = (upsample_bspline(&c, n, w), upsample_bspline(&s, n, w));
    c.iter()
        .zip(&s)
        .map(|(&c, &s)| {
            // An angle just below 180 can round up to 180 in f32.
            let v = axial_angle(f64::from(c), f64::from(s)) as f32;
            if v >= 180.0 { 0.0 } else { v }
        })
        .collect()
}

/// The doubled-angle vector (cos 2theta, sin 2theta) of an axial angle in degrees.
fn axial_vector(deg: f64) -> (f64, f64) {
    let r = (2.0 * deg).to_radians();
    (libm::cos(r), libm::sin(r))
}

/// The axial angle in degrees [0, 180) of a doubled-angle vector.
fn axial_angle(c: f64, s: f64) -> f64 {
    plates::wrap_axial(libm::atan2(s, c).to_degrees() / 2.0)
}

/// For every full cell of a w x w grid, the index of the n x n coarse cell whose
/// code it takes (RESEARCH Pattern 6): nearest lookup at the full cell's coarse
/// coordinate displaced by a band-limited `noise::fbm` warp of at most
/// `CODE_WARP_CELLS`, clamped to the grid. The 4 km staircase then does not show as
/// 10-cell steps, and since the displacement stays below half a cell a code moves
/// at most one coarse cell. Every code layer uses the same index, so codes stay
/// consistent with each other.
fn code_index(n: usize, w: usize, seed: u64, k: (i32, i32)) -> Vec<usize> {
    let warp = |salt: u64, u: f64, v: f64| {
        let (qu, qv) = (
            u / CODE_WARP_WAVELENGTH_CELLS,
            v / CODE_WARP_WAVELENGTH_CELLS,
        );
        let d = noise::fbm(seed, salt, k, CODE_WARP_OCTAVES, 2.0, 0.5, qu, qv);
        (CODE_WARP_CELLS * d).clamp(-CODE_WARP_CELLS, CODE_WARP_CELLS)
    };
    let last = (n - 1) as f64;
    let mut out = Vec::with_capacity(w * w);
    for z in 0..w {
        for x in 0..w {
            // Coarse coordinates: coarse cell k spans [k, k + 1).
            let u = (x as f64 + 0.5) * n as f64 / w as f64;
            let v = (z as f64 + 0.5) * n as f64 / w as f64;
            let ci = (u + warp(SALT_CODE_WARP_U, u, v)).floor().clamp(0.0, last) as usize;
            let cj = (v + warp(SALT_CODE_WARP_V, u, v)).floor().clamp(0.0, last) as usize;
            out.push(cj * n + ci);
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn defaults_pass_validation() {
        assert_eq!(TectonicsParams::default().validate(), Ok(()));
    }

    #[test]
    fn too_many_steps_names_step_myr() {
        let p = TectonicsParams {
            step_myr: 0.5,
            wilson_cycles: 3,
            cycle_myr: 400.0,
            ..TectonicsParams::default()
        };
        assert_eq!(p.validate().unwrap_err().field, "tectonics.step_myr");
    }

    #[test]
    fn plates_min_above_max_is_rejected() {
        let p = TectonicsParams {
            plates_min: 6,
            plates_max: 5,
            ..TectonicsParams::default()
        };
        assert_eq!(p.validate().unwrap_err().field, "tectonics.plates_min");
    }

    #[test]
    fn nan_fails_range_checks() {
        let p = TectonicsParams {
            coarse_cell_m: f32::NAN,
            ..TectonicsParams::default()
        };
        assert_eq!(p.validate().unwrap_err().field, "tectonics.coarse_cell_m");
    }

    /// Equal-weight doubled-angle blend of `angles` (degrees).
    fn blend(angles: &[f64]) -> f64 {
        let (c, s) = angles.iter().fold((0.0, 0.0), |(c, s), &a| {
            let (ac, as_) = axial_vector(a);
            (c + ac, s + as_)
        });
        axial_angle(c, s)
    }

    #[test]
    fn axial_blend_crosses_the_wrap_at_0_not_90() {
        let v = blend(&[179.0, 1.0]);
        assert!(v.min(180.0 - v) < 1e-9, "179 and 1 blend to {v}");
        assert!((blend(&[10.0, 30.0]) - 20.0).abs() < 1e-9);
    }

    #[test]
    fn axial_angle_stays_in_0_to_180() {
        for (c, s) in [
            (0.0, 0.0),
            (1.0, -1e-300),
            (-1.0, 1e-17),
            (-1.0, -1e-17),
            (0.3, -0.7),
        ] {
            let v = axial_angle(c, s);
            assert!((0.0..180.0).contains(&v), "({c}, {s}) gives {v}");
        }
        for k in 0..3600 {
            let v = blend(&[f64::from(k) * 0.05]);
            assert!((0.0..180.0).contains(&v), "{k}: {v}");
        }
    }

    #[test]
    fn axial_upsampling_keeps_the_wrap() {
        let full = upsample_axial(&[179.0, 1.0, 1.0, 179.0], 2, 16);
        for v in full {
            assert!((0.0..180.0).contains(&v), "{v}");
            assert!(v.min(180.0 - v) < 1.5, "{v} is not near the 0/180 wrap");
        }
    }

    #[test]
    fn warped_code_index_stays_within_one_coarse_cell() {
        let (n, w) = (7, 64);
        let index = code_index(n, w, 5, (1, -2));
        assert_eq!(index, code_index(n, w, 5, (1, -2)), "repeatable");
        let own = |x: usize| ((2 * x + 1) * n / (2 * w)).min(n - 1);
        let mut moved = 0;
        for (c, &k) in index.iter().enumerate() {
            let (ci, cj) = (own(c % w), own(c / w));
            let (ki, kj) = (k % n, k / n);
            assert!(
                ki.abs_diff(ci) <= 1 && kj.abs_diff(cj) <= 1,
                "cell {c}: {k}"
            );
            moved += usize::from((ki, kj) != (ci, cj));
        }
        assert!(moved > 0, "the warp moves some cells across a coarse edge");
    }
    /// Fine sample positions (blocks) of a 16-cell world, 8 per coarse cell.
    fn fine_positions(n: usize) -> Vec<f64> {
        let step = COARSE_CELL_BLOCKS as f64 / 8.0;
        (0..n * 8).map(|k| (k as f64 + 0.5) * step).collect()
    }

    #[test]
    fn code_votes_keep_uniform_areas_and_thin_strips_and_drop_lone_cells() {
        let n = 16;
        let sampler = WorldSampler::new(n, 7, (0, 0), n as i64 * COARSE_CELL_BLOCKS);
        let fine = fine_positions(n);
        let cell = COARSE_CELL_BLOCKS as f64;

        // Uniform keys: the answer is the warped nearest cell.
        let uniform = vec![5u32; n * n];
        for &z in &fine {
            for &x in &fine {
                let (pu, pv) = sampler.warped(x, z);
                let nearest = (pv.floor() as i64).rem_euclid(n as i64) as usize * n
                    + (pu.floor() as i64).rem_euclid(n as i64) as usize;
                assert_eq!(sampler.code_cell(&uniform, x, z), nearest, "({x}, {z})");
            }
        }

        // One column of key 1 (column 8) in key 0: a warped coordinate within
        // 0.45 cells of its centre line returns it, and one two columns or more
        // away does not.
        let column: Vec<u32> = (0..n * n).map(|c| u32::from(c % n == 8)).collect();
        let along: Vec<f64> = fine.iter().map(|&b| b / cell).collect();
        for &pv in &along {
            for step in -9..=9 {
                let pu = 8.5 + f64::from(step) * 0.05;
                assert_eq!(column[sampler.vote(&column, pu, pv)], 1, "({pu}, {pv})");
            }
            for &pu in along.iter().filter(|&&p| (p - 8.5).abs() >= 2.0) {
                assert_eq!(column[sampler.vote(&column, pu, pv)], 0, "({pu}, {pv})");
            }
        }

        // A lone cell of key 1 in key 0 is outvoted everywhere.
        let mut lone = vec![0u32; n * n];
        lone[8 * n + 8] = 1;
        for &pv in &along {
            for &pu in &along {
                assert_eq!(lone[sampler.vote(&lone, pu, pv)], 0, "({pu}, {pv})");
            }
        }
        for &z in &fine {
            for &x in &fine {
                assert_eq!(lone[sampler.code_cell(&lone, x, z)], 0, "({x}, {z})");
            }
        }
    }

    #[test]
    fn the_field_warp_is_bounded_bends_runs_and_does_not_fold() {
        let n = 64;
        let sampler = WorldSampler::new(n, 7, (0, 0), n as i64 * COARSE_CELL_BLOCKS);
        let cell = COARSE_CELL_BLOCKS as f64;
        let step = 0.25;
        let side = 400;
        let at =
            |i: usize, j: usize| sampler.field_warp(i as f64 * step * cell, j as f64 * step * cell);
        let (mut biggest, mut slope, mut spread) = (0.0f64, 0.0f64, 0.0f64);
        for j in 0..side {
            for i in 0..side {
                let (u, v) = at(i, j);
                biggest = biggest.max(u.abs()).max(v.abs());
                spread = spread.max(u.abs());
                let (u1, v1) = at(i + 1, j);
                let (u2, v2) = at(i, j + 1);
                for d in [u1 - u, v1 - v, u2 - u, v2 - v] {
                    slope = slope.max(d.abs() / step);
                }
            }
        }
        println!("field warp: reaches {biggest:.2} cells, steepest slope {slope:.2}");
        assert!(biggest <= FIELD_WARP_MAX_CELLS, "{biggest}");
        assert!(
            spread > 0.5,
            "the warp reaches {spread} cells: it bends nothing"
        );
        assert!(slope < 0.9, "a slope of {slope} folds the field");
        // A constant field stays constant under the warp.
        let flat = vec![3.25; n * n];
        assert!((sampler.continuous(&flat, 12_345.0, 6_789.0) - 3.25).abs() < 1e-12);
    }

    #[test]
    fn code_keys_pack_the_three_code_layers() {
        let keys = code_keys(&[2, 1], &[3, 0], &[258, 7]);
        assert_eq!(keys, vec![2 << 24 | 3 << 16 | 258, 1 << 24 | 7]);
    }
}
