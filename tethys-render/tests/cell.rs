//! `read_cell` (D-10, VWR-04) on an 8192-block continent at 16 blocks per cell: stage and layer order,
//! cell-centre block coordinates, bounds naming the axis, and idempotency.

use std::path::{Path, PathBuf};

use tethys_engine::params::Overrides;
use tethys_engine::pipeline::{Request, Run, generate};
use tethys_engine::stages::PIPELINE;
use tethys_render::cell::{CellError, read_cell};

fn fresh_dir(name: &str) -> PathBuf {
    let dir = Path::new(env!("CARGO_TARGET_TMPDIR"))
        .join("render-cell")
        .join(name);
    let _ = std::fs::remove_dir_all(&dir);
    dir
}

fn at_8192() -> Overrides {
    let mut overrides = Overrides::default();
    for (field, value) in [
        ("world.size_min_blocks", "8192"),
        ("world.size_max_blocks", "8192"),
        ("world.metres_per_block", "25"),
        ("world.blocks_per_cell", "16"),
    ] {
        overrides.set(field, value).expect("valid override");
    }
    overrides
}

fn generate_into(out: &Path, overrides: &Overrides) -> Run {
    generate(&Request {
        seed: 42,
        k: (0, 0),
        overrides,
        out_dir: out,
        through: None,
        no_cache: false,
    })
    .expect("generate succeeds")
}

#[test]
fn read_cell_lists_stages_and_layers_in_pipeline_order_at_the_cell_centre() {
    let run = generate_into(&fresh_dir("order"), &at_8192());
    let cell = read_cell(&run, 10, 20).expect("in-domain cell reads");
    let c = &run.continent;
    assert_eq!((cell.seed, cell.k, cell.x, cell.z), (42, (0, 0), 10, 20));
    // 16 blocks per cell: the centre block of cell 10 is 10 * 16 + 8 in.
    assert_eq!(cell.block_x, c.origin_x + 10 * 16 + 8);
    assert_eq!(cell.block_z, c.origin_z + 20 * 16 + 8);
    let names: Vec<&str> = cell.stages.iter().map(|s| s.stage).collect();
    let expected: Vec<&str> = PIPELINE.iter().map(|s| s.name()).collect();
    assert_eq!(names, expected);
    for (stage, got) in PIPELINE.iter().zip(&cell.stages) {
        let record = run
            .stages
            .iter()
            .find(|r| r.name == stage.name())
            .expect("stage ran");
        assert_eq!(got.code_version, stage.code_version(), "{}", stage.name());
        assert_eq!(got.cache_key, record.cache_key, "{}", stage.name());
        let layers: Vec<(&str, &str)> = got.layers.iter().map(|l| (l.name, l.units)).collect();
        let specs: Vec<(&str, &str)> = stage.outputs().iter().map(|s| (s.name, s.units)).collect();
        assert_eq!(layers, specs, "{}", stage.name());
    }
}

#[test]
fn read_cell_accepts_the_last_cell_and_rejects_one_past_naming_the_axis() {
    let run = generate_into(&fresh_dir("bounds"), &at_8192());
    let (w, h) = (run.continent.width_cells, run.continent.height_cells);
    assert!(read_cell(&run, w - 1, h - 1).is_ok());
    assert_eq!(
        read_cell(&run, w, 0),
        Err(CellError::OutOfDomain {
            axis: "x",
            message: format!("x {w} is outside the domain; valid 0..{w}"),
        })
    );
    assert_eq!(
        read_cell(&run, 0, h),
        Err(CellError::OutOfDomain {
            axis: "z",
            message: format!("z {h} is outside the domain; valid 0..{h}"),
        })
    );
}

#[test]
fn read_cell_is_idempotent_and_regeneration_reuses_every_stage() {
    let out = fresh_dir("idempotent");
    let overrides = at_8192();
    let first = generate_into(&out, &overrides);
    let a = read_cell(&first, 100, 200).expect("cell reads");
    let b = read_cell(&first, 100, 200).expect("cell reads");
    assert_eq!(a, b);
    let second = generate_into(&out, &overrides);
    assert_eq!(first.stages.len(), second.stages.len());
    for (r1, r2) in first.stages.iter().zip(&second.stages) {
        assert!(r2.cached, "{} is cached", r2.name);
        assert_eq!(r1.cache_key, r2.cache_key, "{}", r1.name);
        assert_eq!(r1.path, r2.path, "{} wrote no new map file", r1.name);
    }
    assert_eq!(read_cell(&second, 100, 200).expect("cell reads"), a);
}
