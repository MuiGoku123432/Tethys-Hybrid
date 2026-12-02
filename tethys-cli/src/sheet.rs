//! `tethys sheet`: runs a landform setup of the plate-free thin sheet
//! (`tethys_engine::stages::sheet`) outside the world pipeline and writes its
//! report lines, renders and field dumps (no world key, no cache).

use std::cell::RefCell;
use std::path::{Path, PathBuf};
use std::time::Instant;

use clap::{Args, ValueEnum};
use tethys_engine::mapfile::{DType, LayerData};
use tethys_engine::params::{WORLD_METRES_PER_BLOCK, WorldMapParams, resolve_section};
use tethys_engine::pipeline::LayerSpec;
use tethys_engine::stages::sheet::{
    Belt, Domain, HE_AR, HE_N, HeCase, IndenterPlace, Setup, SheetEvent, SheetFields, SheetOutput,
    SheetParams, SheetSolver, SolveStats, belt, elevation_m, flatness, indenter_place, l20_km,
    range, rift, run, strain_rate_invariant, transcurrent_share, weak_zone_boundary,
};
use tethys_render as render;

use crate::{OverrideArgs, build_overrides, scale_image, set_threads, write_png};

#[derive(Clone, Copy, PartialEq, Eq, ValueEnum)]
pub enum SetupArg {
    /// A rigid indenter pushing into a continental sheet inside a rigid frame.
    Indenter,
    /// The indenter's Houseman and England (1986) sweeps: n = 1, 3, 10 at Ar
    /// = 3 (first solve) and Ar = 0, 1, 3, 10, 30 at n = 3 (half the
    /// indenter's width).
    HousemanEngland,
    /// A weak band inside a sheet shortened from one wall: the intraplate
    /// range.
    WeakZone,
    /// A weak band inside a sheet pulled apart: the rift.
    Rift,
    /// Indenter, Houseman-England, weak zone and rift into one `--out`, each
    /// at its declared length (indenter 30 Myr, weak zone and rift 20 Myr).
    All,
}

#[derive(Args)]
pub struct SheetArgs {
    /// The setup to run.
    #[arg(long, value_enum)]
    setup: SetupArg,
    /// Requested playable world width in blocks; the sheet covers the wrapped
    /// domain of that world (200000 gives 7,372.8 km).
    #[arg(long, default_value_t = 200_000)]
    width: i64,
    /// Output directory; the setup writes under OUT/SETUP/.
    #[arg(long)]
    out: PathBuf,
    /// Threads for the row-parallel work (0: all available). Output does not depend on it.
    #[arg(long, default_value_t = 0)]
    threads: usize,
    /// Only the `sheet` section is read: `--set sheet.grid=64`.
    #[command(flatten)]
    overrides: OverrideArgs,
}

/// Name of a setup's output directory and report prefix.
fn name_of(setup: SetupArg) -> &'static str {
    match setup {
        SetupArg::Indenter => "indenter",
        SetupArg::HousemanEngland => "houseman-england",
        SetupArg::WeakZone => "weak-zone",
        SetupArg::Rift => "rift",
        SetupArg::All => "all",
    }
}

/// First solve that counts toward the steady-state medians: the first ones
/// start cold and take more Picard passes.
const STEADY_FROM_SOLVE: u32 = 6;

/// What one solve and its transport step took, measured here: the engine does
/// no timing (ENG-04), it calls back and this side reads the clock.
struct SolveTiming {
    stats: SolveStats,
    solve_ms: f64,
    transport_ms: f64,
}

/// Timestamps of the events of one run, printed on stderr and never written
/// to the report.
struct Timing {
    last: Instant,
    solved: Option<(SolveStats, f64)>,
    rows: Vec<SolveTiming>,
}

impl Timing {
    fn new() -> Timing {
        Timing {
            last: Instant::now(),
            solved: None,
            rows: Vec::new(),
        }
    }

    /// The time since the previous event is the work that led to this one: a
    /// solve (its body force and Picard passes included) or a transport step.
    fn record(&mut self, event: SheetEvent<'_>) {
        let now = Instant::now();
        let ms = now.duration_since(self.last).as_secs_f64() * 1000.0;
        self.last = now;
        match event {
            SheetEvent::Solved(stats) => self.solved = Some((*stats, ms)),
            SheetEvent::Transported { substeps } => {
                let Some((stats, solve_ms)) = self.solved.take() else {
                    return;
                };
                eprintln!(
                    "solve {}: {:.1} Myr, picard {}, pcg {}, solve {:.0} ms, transport {:.0} ms \
                     ({} sub-steps)",
                    stats.solve, stats.t_myr, stats.picard, stats.pcg, solve_ms, ms, substeps
                );
                self.rows.push(SolveTiming {
                    stats,
                    solve_ms,
                    transport_ms: ms,
                });
            }
        }
    }

    /// Medians over the solves from `STEADY_FROM_SOLVE` on, and the cost of
    /// one conjugate-gradient iteration (their solve time over their
    /// iterations, Picard bookkeeping included).
    /// Median, 90th percentile and maximum of the solve time, the PCG
    /// iterations and the Picard passes over every solve, and the summed solve
    /// and transport time (the run's history time without setup and output).
    fn summary(&self) {
        let steady: Vec<&SolveTiming> = self
            .rows
            .iter()
            .filter(|row| row.stats.solve >= STEADY_FROM_SOLVE)
            .collect();
        if steady.is_empty() {
            eprintln!(
                "sheet timing: fewer than {} solves, no steady medians",
                STEADY_FROM_SOLVE + 1
            );
            return;
        }
        // note: the same median as the private `tethys_engine::report::median`;
        // two uses in two crates, kept apart so the engine exposes no helper.
        let median = |value: fn(&SolveTiming) -> f64| {
            let mut v: Vec<f64> = steady.iter().map(|row| value(row)).collect();
            v.sort_by(f64::total_cmp);
            0.5 * (v[(v.len() - 1) / 2] + v[v.len() / 2])
        };
        let solve_ms: f64 = steady.iter().map(|row| row.solve_ms).sum();
        let pcg: f64 = steady.iter().map(|row| f64::from(row.stats.pcg)).sum();
        eprintln!(
            "sheet timing over solves {}..{}: median solve {:.1} ms, median transport {:.1} ms, \
             {:.2} ms per PCG iteration, median PCG iterations {:.0}, median Picard passes {:.1}",
            STEADY_FROM_SOLVE,
            self.rows.len() - 1,
            median(|row| row.solve_ms),
            median(|row| row.transport_ms),
            solve_ms / pcg,
            median(|row| f64::from(row.stats.pcg)),
            median(|row| f64::from(row.stats.picard)),
        );
    }
}

pub fn run_sheet(args: &SheetArgs) -> Result<(), String> {
    let overrides = build_overrides(&args.overrides)?;
    overrides
        .check_sections(&["sheet"])
        .map_err(|e| e.to_string())?;
    let (params, _): (SheetParams, _) =
        resolve_section(overrides.section("sheet"), "sheet").map_err(|e| e.to_string())?;
    params.validate().map_err(|e| e.to_string())?;
    let geometry = WorldMapParams {
        world_width_blocks: args.width,
        ..WorldMapParams::default()
    }
    .geometry()
    .map_err(|e| e.to_string())?;
    let domain = Domain {
        side_m: geometry.domain_blocks as f64 * WORLD_METRES_PER_BLOCK,
    };
    set_threads(args.threads, 1);
    if args.setup == SetupArg::All {
        return run_all(&args.out, &params, domain);
    }
    run_setup(args.setup, &args.out, &params, domain)
}

/// Run lengths `all` gives the setups (Myr), each the length its setup
/// declares: the indenter to one indenter width, the weak zone and the rift
/// 20 Myr (02.5 plan 07).
const ALL_MYR: [(SetupArg, f64); 3] = [
    (SetupArg::Indenter, 30.0),
    (SetupArg::WeakZone, 20.0),
    (SetupArg::Rift, 20.0),
];

/// `--setup all`: every landform setup into one `--out`.
fn run_all(out: &Path, params: &SheetParams, domain: Domain) -> Result<(), String> {
    let order = [
        SetupArg::Indenter,
        SetupArg::HousemanEngland,
        SetupArg::WeakZone,
        SetupArg::Rift,
    ];
    for arg in order {
        let myr = ALL_MYR
            .iter()
            .find(|(a, _)| *a == arg)
            .map_or(params.myr, |&(_, myr)| myr);
        let p = SheetParams {
            myr,
            ..params.clone()
        };
        run_setup(arg, out, &p, domain)?;
    }
    Ok(())
}

/// One setup (not `all`) into `out`.
fn run_setup(
    setup_arg: SetupArg,
    out: &Path,
    params: &SheetParams,
    domain: Domain,
) -> Result<(), String> {
    let dir = out.join(name_of(setup_arg));
    let setup = match setup_arg {
        SetupArg::HousemanEngland => {
            let started = Instant::now();
            run_houseman_england(&dir, (params, domain))?;
            eprintln!(
                "sheet houseman-england: {:.1} s",
                started.elapsed().as_secs_f64()
            );
            return Ok(());
        }
        SetupArg::All => unreachable!("handled by run_all"),
        SetupArg::Indenter => Setup::Indenter,
        SetupArg::WeakZone => Setup::WeakZone,
        SetupArg::Rift => Setup::Rift,
    };
    let started = Instant::now();
    let timing = RefCell::new(Timing::new());
    let output = run(setup, domain, params, &|event| {
        timing.borrow_mut().record(event)
    })
    .map_err(|e| e.to_string())?;
    // Wall time goes to stderr only: it must not reach the hashed output.
    eprintln!(
        "sheet {} ({setup:?}): {:.1} s",
        name_of(setup_arg),
        started.elapsed().as_secs_f64()
    );
    timing.borrow().summary();
    std::fs::create_dir_all(dir.join("fields"))
        .map_err(|e| format!("cannot create {}: {e}", dir.display()))?;
    match setup_arg {
        SetupArg::WeakZone => write_weak_zone(&dir, (params, domain), &output),
        SetupArg::Rift => write_rift(&dir, (params, domain), &output),
        _ => {
            // The belt's line at half the indenter's width, from a run that
            // stops there (the same run, cut short).
            let half = if params.myr > HALF_WIDTH_MYR {
                let p = SheetParams {
                    myr: HALF_WIDTH_MYR,
                    ..params.clone()
                };
                Some(run(Setup::Indenter, domain, &p, &|_| {}).map_err(|e| e.to_string())?)
            } else {
                None
            };
            write_indenter(&dir, (params, domain), &output, half.as_ref())
        }
    }
}

/// The `sheet:` report line of a run that took `myr` Myr.
fn sheet_line(
    name: &str,
    (params, domain): (&SheetParams, Domain),
    out: &SheetOutput,
    myr: f64,
) -> String {
    let solves = out.stats.len();
    let mean =
        |value: fn(&SolveStats) -> f64| out.stats.iter().map(value).sum::<f64>() / solves as f64;
    let max = |value: fn(&SolveStats) -> u32| out.stats.iter().map(value).max().unwrap_or(0);
    let thickening = thickening(out)
        .into_iter()
        .fold(0.0f64, |m, ratio| m.max(f64::from(ratio)));
    format!(
        "sheet: {}, {} cells of {:.1} km over {:.1} km, {} solves over {:.1} Myr, PCG iterations \
         per solve mean {:.1} max {}, Picard passes mean {:.1} max {}, clamped {:.1} %, max \
         thickening {:.3} [S / S_init over the whole domain; power-law n = {}, {}, contrast cap \
         {}]\n",
        name,
        out.m,
        out.cell_m / 1000.0,
        domain.side_m / 1000.0,
        solves,
        myr,
        mean(|s| f64::from(s.pcg)),
        max(|s| s.pcg),
        mean(|s| f64::from(s.picard)),
        max(|s| s.picard),
        100.0 * mean(|s| s.clamped),
        thickening,
        params.n_exp,
        match params.solver {
            SheetSolver::Fft => "FFT-preconditioned CG",
            SheetSolver::Multigrid => "multigrid-preconditioned CG, Anderson-accelerated Picard",
        },
        params.contrast_cap,
    )
}

/// Row-major little-endian f64 dumps of the end state.
fn write_fields(dir: &Path, out: &SheetOutput) -> Result<(), String> {
    let fields: [(&str, &[f64]); 4] = [
        ("thickness_m", &out.thickness_m),
        ("initial_thickness_m", &out.initial_thickness_m),
        ("u_m_s", &out.velocity_m_s.0),
        ("v_m_s", &out.velocity_m_s.1),
    ];
    for (name, values) in fields {
        let bytes: Vec<u8> = values.iter().flat_map(|v| v.to_le_bytes()).collect();
        let path = dir.join("fields").join(format!("{name}.f64"));
        std::fs::write(&path, bytes)
            .map_err(|e| format!("cannot write {}: {e}", path.display()))?;
    }
    Ok(())
}

/// S / S_init per cell.
fn thickening(out: &SheetOutput) -> Vec<f32> {
    out.thickness_m
        .iter()
        .zip(&out.initial_thickness_m)
        .map(|(s, s0)| (s / s0) as f32)
        .collect()
}

/// The thickening map, north up, grown to at least 384 pixels a side.
fn write_thickening(dir: &Path, out: &SheetOutput) -> Result<(), String> {
    let m = out.m;
    let ratio = thickening(out);
    let north_up: Vec<f32> = (0..m)
        .rev()
        .flat_map(|j| ratio[j * m..(j + 1) * m].iter().copied())
        .collect();
    let data = LayerData::F32(north_up);
    let spec = LayerSpec {
        name: "thickening",
        units: "S / S_init",
        meaning: "crust thickness over the initial thickness of the material in the column",
        valid: (0.0, f32::MAX),
        dtype: DType::F32,
        signed: false,
    };
    let top = ratio.iter().copied().fold(1.0f32, f32::max).max(1.01);
    let opts = render::RenderOpts {
        cmap: Some(render::Cmap::Viridis),
        range: Some((1.0, top)),
        log: false,
        hillshade: false,
    };
    let resolved = render::resolve(&spec, &data, &opts).map_err(|e| e.to_string())?;
    let image = render::render_layer(&data, m as u32, m as u32, &resolved, None);
    write_png(
        &dir.join("thickening.png"),
        &scale_image(&image, 384usize.div_ceil(m)),
    )
}

// ---------------------------------------------------------------------------
// Landforms (plan 07): the indenter's belt, the Houseman-England sweeps, the
// weak-zone range and the rift, each with its report line and renders.

/// Half of the indenter's width in Myr of advance at its speed (750 km at 50
/// mm/yr): when the Houseman-England Ar sweep and the belt's 0.5-width line
/// are read.
const HALF_WIDTH_MYR: f64 = 15.0;

/// The sheet fields of a run, every cell continental (the synthetic sheets).
fn fields_of<'a>(out: &'a SheetOutput, continental: &'a [bool]) -> SheetFields<'a> {
    SheetFields {
        m: out.m,
        cell_m: out.cell_m,
        thickness_m: &out.thickness_m,
        initial_thickness_m: &out.initial_thickness_m,
        continental,
    }
}

/// Model time of the last solve of a run (the indenter's last prescribed
/// position).
fn last_solve_myr(out: &SheetOutput) -> f64 {
    out.stats.last().map_or(0.0, |s| s.t_myr)
}

/// The cells ahead of the indenter's front at its last solve.
fn indenter_front(place: &IndenterPlace, out: &SheetOutput) -> Vec<usize> {
    let front = place.front_column(out.cell_m, last_solve_myr(out));
    (place.rows.0..place.rows.1)
        .map(|j| j * out.m + front)
        .collect()
}

/// The belt line of an indenter run.
fn belt_line(
    prefix: &str,
    out: &SheetOutput,
    (place, myr): (&IndenterPlace, f64),
) -> (String, Belt) {
    let continental = vec![true; out.m * out.m];
    let b = belt(&fields_of(out, &continental), &indenter_front(place, out));
    let line = format!(
        "{prefix}: width {:.0} km, plateau {:.0} km at >= 2000 m over {} transects, {} at {:.1} \
         Myr [crust thickened >= 15 % touching the contact; median of transects normal to it, \
         50 km apart over its middle half; pass: width >= 300 km and plateau >= 200 km]\n",
        b.width_km,
        b.plateau_km,
        b.transects,
        b.verdict.as_str(),
        myr,
    );
    (line, b)
}

/// A crop of the domain around `cells` (15 cells of margin, the whole domain
/// when empty), north up, each cell coloured by `colour`, the cells of
/// `cells` that border a cell outside them drawn white and the `marks` cells
/// red; grown to at least 384 pixels a side.
fn write_crop(
    path: &Path,
    m: usize,
    (cells, marks): (&[usize], &[bool]),
    colour: &dyn Fn(usize) -> [u8; 3],
) -> Result<(), String> {
    let mut inside = vec![false; m * m];
    for &c in cells {
        inside[c] = true;
    }
    let (mut lo, mut hi) = ((m, m), (0, 0));
    for &c in cells {
        lo = (lo.0.min(c % m), lo.1.min(c / m));
        hi = (hi.0.max(c % m), hi.1.max(c / m));
    }
    if cells.is_empty() {
        lo = (0, 0);
        hi = (m - 1, m - 1);
    }
    let (x0, y0) = (lo.0.saturating_sub(15), lo.1.saturating_sub(15));
    let (x1, y1) = ((hi.0 + 15).min(m - 1), (hi.1 + 15).min(m - 1));
    let (w, h) = (x1 - x0 + 1, y1 - y0 + 1);
    let mut pixels = Vec::with_capacity(w * h * 4);
    for j in (y0..=y1).rev() {
        for i in x0..=x1 {
            let c = j * m + i;
            let edge = inside[c]
                && [
                    (i + m - 1) % m + j * m,
                    (i + 1) % m + j * m,
                    i + ((j + m - 1) % m) * m,
                    i + ((j + 1) % m) * m,
                ]
                .iter()
                .any(|&n| !inside[n]);
            let rgb = if marks[c] {
                [220, 30, 30]
            } else if edge {
                [255, 255, 255]
            } else {
                colour(c)
            };
            pixels.extend_from_slice(&[rgb[0], rgb[1], rgb[2], 255]);
        }
    }
    let image = render::Rgba {
        width: w as u32,
        height: h as u32,
        pixels,
    };
    write_png(path, &scale_image(&image, 384usize.div_ceil(w.min(h))))
}

/// Hillshaded elevation colour of every cell of a run.
fn shaded_elevation(out: &SheetOutput) -> Vec<[u8; 3]> {
    let m = out.m;
    let e: Vec<f32> = out
        .thickness_m
        .iter()
        .map(|&s| elevation_m(s) as f32)
        .collect();
    let shade = render::hillshade(&e, m as u32, m as u32, out.cell_m);
    e.iter()
        .zip(&shade)
        .map(|(&e, &k)| render::elevation_colour(e).map(|v| (f32::from(v) * k) as u8))
        .collect()
}

/// S / S_init as a blue (0.5 and under) - white (1) - red (2 and over) ramp.
fn ratio_colour(ratio: f64) -> [u8; 3] {
    let t = ratio.log2().clamp(-1.0, 1.0);
    let fade = |x: f64| (255.0 * (1.0 - x)) as u8;
    if t < 0.0 {
        [fade(-t), fade(-t), 255]
    } else {
        [255, fade(t), fade(t)]
    }
}

/// A whole-domain map of `values`, north up, Viridis over `range`.
fn write_map(
    path: &Path,
    m: usize,
    values: &[f32],
    (name, range): (&'static str, (f32, f32)),
) -> Result<(), String> {
    let north_up: Vec<f32> = (0..m)
        .rev()
        .flat_map(|j| values[j * m..(j + 1) * m].iter().copied())
        .collect();
    let data = LayerData::F32(north_up);
    let spec = LayerSpec {
        name,
        units: "",
        meaning: name,
        valid: (f32::MIN, f32::MAX),
        dtype: DType::F32,
        signed: true,
    };
    let opts = render::RenderOpts {
        cmap: Some(render::Cmap::Viridis),
        range: Some(range),
        log: false,
        hillshade: false,
    };
    let resolved = render::resolve(&spec, &data, &opts).map_err(|e| e.to_string())?;
    let image = render::render_layer(&data, m as u32, m as u32, &resolved, None);
    write_png(path, &scale_image(&image, 384usize.div_ceil(m)))
}

/// `strain_rate.png`: log10 of the second invariant of the strain rate.
fn write_strain_rate(dir: &Path, out: &SheetOutput) -> Result<(), String> {
    let e = strain_rate_invariant(
        out.m,
        out.cell_m,
        (&out.velocity_m_s.0, &out.velocity_m_s.1),
    );
    let log: Vec<f32> = e.iter().map(|&x| x.max(1e-18).log10() as f32).collect();
    write_map(
        &dir.join("strain_rate.png"),
        out.m,
        &log,
        ("log10 strain rate", (-17.0, -13.0)),
    )
}

/// The indenter's report: the sheet line, the belt at the end and at half the
/// indenter's width, the renders.
fn write_indenter(
    dir: &Path,
    (params, domain): (&SheetParams, Domain),
    out: &SheetOutput,
    half: Option<&SheetOutput>,
) -> Result<(), String> {
    let place = indenter_place(domain, params).ok_or("the indenter does not fit")?;
    let (line, b) = belt_line("belt", out, (&place, params.myr));
    let mut text = sheet_line("indenter", (params, domain), out, params.myr) + &line;
    if let Some(half) = half {
        text += &belt_line("belt at 0.5 indenter width", half, (&place, HALF_WIDTH_MYR)).0;
    }
    std::fs::write(dir.join("report.txt"), text).map_err(|e| e.to_string())?;
    write_fields(dir, out)?;
    write_thickening(dir, out)?;
    write_strain_rate(dir, out)?;
    let colours = shaded_elevation(out);
    write_crop(
        &dir.join("belt.png"),
        out.m,
        (&b.cells, &vec![false; out.m * out.m]),
        &|c| colours[c],
    )
}

/// The weak zone's report: the range line and renders.
fn write_weak_zone(
    dir: &Path,
    (params, domain): (&SheetParams, Domain),
    out: &SheetOutput,
) -> Result<(), String> {
    let boundary = weak_zone_boundary(domain, params).ok_or("the weak zone does not fit")?;
    let continental = vec![true; out.m * out.m];
    let r = range(&fields_of(out, &continental), &boundary);
    let text = sheet_line("weak-zone", (params, domain), out, params.myr)
        + &format!(
            "range: length {:.0} km, relief {:.0} m above both sides, {:.0} km from the nearest \
             plate boundary, {} [relief >= 500 m component; crest >= 1000 m above the lowest \
             ground within 300 km on both sides; pass: length >= 200 km, relief >= 1000 m, \
             distance >= 500 km]\n",
            r.length_km,
            r.relief_m,
            r.distance_km,
            r.verdict.as_str()
        );
    std::fs::write(dir.join("report.txt"), text).map_err(|e| e.to_string())?;
    write_fields(dir, out)?;
    write_thickening(dir, out)?;
    write_strain_rate(dir, out)?;
    let colours = shaded_elevation(out);
    write_crop(&dir.join("range.png"), out.m, (&r.cells, &boundary), &|c| {
        colours[c]
    })
}

/// The rift's report: the rift line and renders.
fn write_rift(
    dir: &Path,
    (params, domain): (&SheetParams, Domain),
    out: &SheetOutput,
) -> Result<(), String> {
    let continental = vec![true; out.m * out.m];
    let r = rift(&fields_of(out, &continental));
    let text = sheet_line("rift", (params, domain), out, params.myr)
        + &format!(
            "rift: width {:.0} km, length {:.0} km, thinning {:.0} %, {} [continental crust with \
             S / S_init <= 0.70; median transect width; pass: width >= 50 km and length >= 300 \
             km]\n",
            r.width_km,
            r.length_km,
            100.0 * r.thinning,
            r.verdict.as_str()
        );
    std::fs::write(dir.join("report.txt"), text).map_err(|e| e.to_string())?;
    write_fields(dir, out)?;
    write_thickening(dir, out)?;
    write_strain_rate(dir, out)?;
    let ratio: Vec<f64> = out
        .thickness_m
        .iter()
        .zip(&out.initial_thickness_m)
        .map(|(s, s0)| s / s0)
        .collect();
    write_crop(
        &dir.join("rift.png"),
        out.m,
        (&r.cells, &vec![false; out.m * out.m]),
        &|c| ratio_colour(ratio[c]),
    )
}

/// The Houseman-England runs: the n sweep (first solve), then the Ar sweep
/// (to half the indenter's width); the three lines and an `ar-{Ar}.png` each.
fn run_houseman_england(
    dir: &Path,
    (params, domain): (&SheetParams, Domain),
) -> Result<(), String> {
    let place = indenter_place(domain, params).ok_or("the indenter does not fit")?;
    let row = (place.rows.0 + place.rows.1) / 2;
    let one = |case: HeCase, myr: f64| -> Result<SheetOutput, String> {
        let p = SheetParams {
            myr,
            ..params.clone()
        };
        let started = Instant::now();
        let out =
            run(Setup::HousemanEngland(case), domain, &p, &|_| {}).map_err(|e| e.to_string())?;
        eprintln!(
            "sheet houseman-england {case:?}: {:.1} s",
            started.elapsed().as_secs_f64()
        );
        Ok(out)
    };
    std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    let mut l20 = Vec::new();
    for k in 0..HE_N.len() {
        let out = one(HeCase::N(k as u8), params.solve_myr)?;
        let front = place.front_column(out.cell_m, 0.0);
        l20.push(l20_km(
            out.m,
            out.cell_m,
            &out.velocity_m_s.0,
            (row, front),
            place.speed_m_s(),
        ));
    }
    let width_km =
        (place.rows.1 - place.rows.0) as f64 * domain.side_m / params.grid as f64 / 1000.0;
    let mut text = format!(
        "houseman-england n sweep: L20 {:.0} / {:.0} / {:.0} km for n = 1 / 3 / 10, L20(1)/L20(3) \
         {:.2} against sqrt(3) +/- 30 % (1.21-2.25), L20(3) {:.2} of twice the indenter width \
         (expected 0.10-0.33) [distance ahead of the indenter where the axial velocity falls to \
         20 %, Ar = 3, first solve]\n",
        l20[0],
        l20[1],
        l20[2],
        l20[0] / l20[1],
        l20[1] / (2.0 * width_km),
    );
    let (mut flat, mut share) = (Vec::new(), Vec::new());
    for (k, ar) in HE_AR.iter().enumerate() {
        let out = one(HeCase::Ar(k as u8), HALF_WIDTH_MYR)?;
        let front = place.front_column(out.cell_m, last_solve_myr(&out));
        let s0 = out.initial_thickness_m[row * out.m + front];
        flat.push(flatness(out.m, &out.thickness_m, s0, (row, front)));
        let box_cells: Vec<usize> = (place.box_start..place.box_start + place.box_cells)
            .flat_map(|j| (place.box_start..place.box_start + place.box_cells).map(move |i| (i, j)))
            .map(|(i, j)| j * out.m + i)
            .collect();
        share.push(transcurrent_share(
            out.m,
            out.cell_m,
            (&out.velocity_m_s.0, &out.velocity_m_s.1),
            3.0,
            &box_cells,
        ));
        let ratio: Vec<f32> = thickening(&out);
        write_map(
            &dir.join(format!("ar-{ar}.png")),
            out.m,
            &ratio,
            ("S / S0", (1.0, 2.0)),
        )?;
    }
    let list = |v: &[String]| v.join(" / ");
    text += &format!(
        "houseman-england Ar sweep: flatness {} for Ar = 0 / 1 / 3 / 10 / 30 (thickened zone {} \
         cells) [share of the S > 1.2 S0 zone with |dS/dy| under 10 % of its maximum, n = 3, \
         after 0.5 indenter width; plateau expected for Ar 1-10]\n",
        list(
            &flat
                .iter()
                .map(|f| format!("{:.2}", f.0))
                .collect::<Vec<_>>()
        ),
        list(&flat.iter().map(|f| f.1.to_string()).collect::<Vec<_>>()),
    );
    text += &format!(
        "houseman-england dissipation: transcurrent share {} for Ar = 0 / 1 / 3 / 10 / 30 [share \
         of dissipation in shear-dominated cells; expected to rise with Ar]\n",
        list(&share.iter().map(|s| format!("{s:.2}")).collect::<Vec<_>>()),
    );
    std::fs::write(dir.join("report.txt"), text).map_err(|e| e.to_string())
}
