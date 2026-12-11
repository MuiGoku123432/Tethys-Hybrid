//! Conformance tests for the first fixture reader.
//!
//! The expected values are the hand-written answers in `docs/STORAGE_AND_SAMPLING.md` and the
//! hand-checked oracle for `tiny-fall-v1` below. None of them is computed by the reader.

use std::path::{Path, PathBuf};

use tethys_core::{
    BlockBox, FieldValue, Fixture, Occupancy, OpenError, ReadError, Span, Violation, XzWindow,
    validate_playable,
};

fn fixtures() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../docs/fixtures")
}

fn reach() -> Fixture {
    Fixture::open(fixtures().join("tiny-reach-v1")).expect("tiny-reach-v1 opens")
}

fn fall() -> Fixture {
    Fixture::open(fixtures().join("tiny-fall-v1")).expect("tiny-fall-v1 opens")
}

const WATER: [&str; 6] = [
    "ground_m",
    "water_top_m",
    "water_body",
    "receiver",
    "discharge_m3_s",
    "outlet",
];

fn num(n: f64) -> FieldValue {
    FieldValue::Number(n)
}

fn text(s: &str) -> FieldValue {
    FieldValue::Text(s.to_string())
}

fn outlet(s: &str) -> FieldValue {
    FieldValue::Outlet {
        outlet: s.to_string(),
    }
}

fn span(lo: i64, hi: i64, occupancy: Occupancy, material: Option<&str>) -> Span {
    Span {
        lo,
        hi,
        occupancy,
        material: material.map(str::to_string),
    }
}

/// A private copy of a fixture that a test may damage.
struct Scratch(PathBuf);

impl Scratch {
    fn copy_of(name: &str, tag: &str) -> Self {
        let dir = std::env::temp_dir().join(format!("tethys-{tag}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).expect("scratch directory is creatable");
        for entry in
            std::fs::read_dir(fixtures().join(name)).expect("fixture directory is listable")
        {
            let entry = entry.expect("fixture directory entry is readable");
            std::fs::copy(entry.path(), dir.join(entry.file_name()))
                .expect("fixture file copies to scratch");
        }
        Self(dir)
    }
}

impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

#[test]
fn lists_both_checkpoints_in_order() {
    let fixture = reach();
    let ids: Vec<(&str, f64)> = fixture
        .checkpoints()
        .map(|c| (c.id.as_str(), c.elapsed_years))
        .collect();
    assert_eq!(ids, [("c0", 0.0), ("c1", 1.0)]);
    assert_eq!(fixture.id(), "tiny-reach-v1");
}

#[test]
fn describes_bounds_fields_and_provenance() {
    let d = reach().snapshot("c0").unwrap().describe();
    assert_eq!(d.origin, "authored-contract-example");
    assert_eq!(d.grid.xz_min, [-2, 0]);
    assert_eq!(d.grid.xz_max_exclusive, [2, 3]);
    assert_eq!(
        (d.block_mapping.min_y, d.block_mapping.max_y_exclusive),
        (-4, 8)
    );
    assert_eq!(
        d.payload_sha256,
        "6352d76d417b926b5745985c8fdc8b9c9c290f37070e32570de12b4c5b7100e3"
    );
    assert!(d.surface_fields.iter().any(|f| f == "outlet"));
    assert_eq!(d.volume_fields, ["solid_occupancy", "material"]);
}

#[test]
fn surface_at_negative_one_zero_crosses_the_child_cut() {
    let c0 = reach().snapshot("c0").unwrap();
    let batch = c0.sample_surface(XzWindow::cell(-1, 0), &WATER).unwrap();
    let cell = &batch.cells[0];
    assert_eq!((cell.x, cell.z), (-1, 0));
    assert_eq!(cell.get("ground_m"), Some(&num(3.0)));
    assert_eq!(cell.get("water_top_m"), Some(&num(4.0)));
    assert_eq!(cell.get("water_body"), Some(&text("brook")));
    assert_eq!(cell.get("discharge_m3_s"), Some(&num(1.0)));
    assert_eq!(cell.get("receiver"), Some(&FieldValue::Cell { x: 0, z: 0 }));
}

#[test]
fn surface_at_origin_names_next_cell_and_ultimate_outlet() {
    let c0 = reach().snapshot("c0").unwrap();
    let batch = c0.sample_surface(XzWindow::cell(0, 0), &WATER).unwrap();
    let cell = &batch.cells[0];
    assert_eq!(cell.get("ground_m"), Some(&num(2.0)));
    assert_eq!(cell.get("water_top_m"), Some(&num(3.0)));
    assert_eq!(cell.get("water_body"), Some(&text("brook")));
    assert_eq!(cell.get("receiver"), Some(&FieldValue::Cell { x: 1, z: 0 }));
    assert_eq!(cell.get("outlet"), Some(&outlet("east-mouth")));
}

#[test]
fn gapped_rock_column_keeps_its_lower_gap() {
    let c0 = reach().snapshot("c0").unwrap();
    let block_box = BlockBox {
        min: [-2, -4, 1],
        max_exclusive: [-1, 8, 2],
    };
    let batch = c0
        .sample_volume(block_box, &["solid_occupancy", "material"])
        .unwrap();
    assert_eq!(batch.columns.len(), 1);
    assert_eq!(
        batch.columns[0].spans,
        [
            span(-4, 0, Occupancy::Solid, Some("rock")),
            span(0, 2, Occupancy::Air, None),
            span(2, 6, Occupancy::Solid, Some("rock")),
            span(6, 8, Occupancy::Air, None),
        ]
    );
}

#[test]
fn lake_cell_is_still_and_below_spill_at_both_checkpoints() {
    let fixture = reach();
    for id in ["c0", "c1"] {
        let snapshot = fixture.snapshot(id).unwrap();
        let fields = [
            "ground_m",
            "water_top_m",
            "discharge_m3_s",
            "receiver",
            "basins",
        ];
        let batch = snapshot
            .sample_surface(XzWindow::cell(0, 2), &fields)
            .unwrap();
        let cell = &batch.cells[0];
        assert_eq!(cell.get("ground_m"), Some(&num(2.0)));
        assert_eq!(cell.get("water_top_m"), Some(&num(3.0)));
        assert_eq!(
            cell.get("discharge_m3_s"),
            Some(&num(0.0)),
            "a still pool has zero discharge"
        );
        assert_eq!(cell.get("receiver"), Some(&FieldValue::Absent));
        let Some(FieldValue::Basin(basin)) = cell.get("basins") else {
            panic!("lake cell carries its basin at {id}");
        };
        assert_eq!(basin.stored_m3.to_bits(), 1.0_f64.to_bits());
        assert_eq!(basin.spill_y_m.to_bits(), 4.0_f64.to_bits());
        assert_eq!(basin.state, "below_spill");
    }
}

#[test]
fn wet_and_dry_cells_differ_in_water_fields_and_blocks() {
    let c0 = reach().snapshot("c0").unwrap();
    let dry = &c0
        .sample_surface(XzWindow::cell(1, 1), &WATER)
        .unwrap()
        .cells[0];
    assert_eq!(dry.get("ground_m"), Some(&num(5.0)));
    for field in [
        "water_top_m",
        "water_body",
        "receiver",
        "discharge_m3_s",
        "outlet",
    ] {
        assert_eq!(
            dry.get(field),
            Some(&FieldValue::Absent),
            "dry cell has no {field}"
        );
    }
    let wet = BlockBox {
        min: [0, -4, 0],
        max_exclusive: [1, 8, 1],
    };
    let column = &c0
        .sample_volume(wet, &["solid_occupancy", "material"])
        .unwrap()
        .columns[0];
    assert_eq!(
        column.spans,
        [
            span(-4, 2, Occupancy::Solid, Some("rock")),
            span(2, 3, Occupancy::Fluid, Some("fresh_water")),
            span(3, 8, Occupancy::Air, None),
        ]
    );
}

#[test]
fn two_pinned_readers_keep_their_own_checkpoint_when_interleaved() {
    let fixture = reach();
    let c0 = fixture.snapshot("c0").unwrap();
    let c1 = fixture.snapshot("c1").unwrap();
    let ground = |s: &tethys_core::Snapshot| {
        s.sample_surface(XzWindow::cell(-2, 0), &["ground_m"])
            .unwrap()
            .cells[0]
            .get("ground_m")
            .and_then(FieldValue::as_number)
    };
    for _ in 0..3 {
        assert_eq!(ground(&c0), Some(4.0));
        assert_eq!(ground(&c1), Some(3.0));
    }
    assert_eq!((c0.checkpoint_id(), c1.checkpoint_id()), ("c0", "c1"));
}

#[test]
fn outside_the_authored_domain_is_an_error_not_extrapolated() {
    let fixture = reach();
    for id in ["c0", "c1"] {
        let snapshot = fixture.snapshot(id).unwrap();
        let surface = snapshot.sample_surface(XzWindow::cell(2, 0), &["ground_m"]);
        assert!(
            matches!(surface, Err(ReadError::OutsideDomain { .. })),
            "{surface:?}"
        );
        let straddling = XzWindow {
            min: [1, 0],
            max_exclusive: [3, 1],
        };
        assert!(matches!(
            snapshot.sample_surface(straddling, &["ground_m"]),
            Err(ReadError::OutsideDomain { .. })
        ));
        let column = BlockBox {
            min: [2, -4, 0],
            max_exclusive: [3, 8, 1],
        };
        assert!(matches!(
            snapshot.sample_volume(column, &["solid_occupancy"]),
            Err(ReadError::OutsideDomain { .. })
        ));
        let too_tall = BlockBox {
            min: [0, -4, 0],
            max_exclusive: [1, 9, 1],
        };
        assert!(matches!(
            snapshot.sample_volume(too_tall, &["solid_occupancy"]),
            Err(ReadError::OutsideDomain { .. })
        ));
    }
}

#[test]
fn a_missing_field_inside_the_domain_is_unsupported() {
    let c0 = reach().snapshot("c0").unwrap();
    let climate = c0.sample_surface(XzWindow::cell(0, 0), &["ground_m", "climate"]);
    assert!(
        matches!(&climate, Err(ReadError::UnsupportedField { field, .. }) if field == "climate"),
        "{climate:?}"
    );
    // A declared field asked of the wrong kind of query is also refused, with the reason.
    let wrong_kind = c0.sample_surface(XzWindow::cell(0, 0), &["material"]);
    assert!(matches!(
        wrong_kind,
        Err(ReadError::UnsupportedField { .. })
    ));
    let velocity = c0.sample_volume(
        BlockBox {
            min: [0, 0, 0],
            max_exclusive: [1, 1, 1],
        },
        &["velocity"],
    );
    assert!(matches!(velocity, Err(ReadError::UnsupportedField { .. })));
    // tiny-fall-v1 does not declare basins, so the same request is refused there.
    let fall = fall().snapshot("c0").unwrap();
    assert!(matches!(
        fall.sample_surface(XzWindow::cell(0, 0), &["basins"]),
        Err(ReadError::UnsupportedField { .. })
    ));
}

#[test]
fn empty_requests_are_rejected() {
    let c0 = reach().snapshot("c0").unwrap();
    let empty = XzWindow {
        min: [0, 0],
        max_exclusive: [0, 1],
    };
    assert!(matches!(
        c0.sample_surface(empty, &["ground_m"]),
        Err(ReadError::InvalidRequest { .. })
    ));
    assert!(matches!(
        c0.sample_surface(XzWindow::cell(0, 0), &[]),
        Err(ReadError::InvalidRequest { .. })
    ));
}

#[test]
fn a_batch_equals_the_same_cells_read_one_at_a_time() {
    let fixture = reach();
    for id in ["c0", "c1"] {
        let snapshot = fixture.snapshot(id).unwrap();
        let whole = XzWindow {
            min: [-2, 0],
            max_exclusive: [2, 3],
        };
        let fields = [
            "ground_m",
            "water_top_m",
            "water_body",
            "receiver",
            "basins",
            "outlet",
        ];
        let batch = snapshot.sample_surface(whole, &fields).unwrap();
        assert_eq!(batch.cells.len(), 12);
        let block_box = BlockBox {
            min: [-2, -4, 0],
            max_exclusive: [2, 8, 3],
        };
        let volume = snapshot
            .sample_volume(block_box, &["solid_occupancy", "material"])
            .unwrap();
        assert_eq!(volume.columns.len(), 12);
        let mut i = 0;
        for z in 0..3 {
            for x in -2..2 {
                let one = snapshot
                    .sample_surface(XzWindow::cell(x, z), &fields)
                    .unwrap();
                assert_eq!(batch.cells[i], one.cells[0], "surface ({x},{z}) at {id}");
                let one_box = BlockBox {
                    min: [x, -4, z],
                    max_exclusive: [x + 1, 8, z + 1],
                };
                let one = snapshot
                    .sample_volume(one_box, &["solid_occupancy", "material"])
                    .unwrap();
                assert_eq!(
                    volume.columns[i], one.columns[0],
                    "column ({x},{z}) at {id}"
                );
                i += 1;
            }
        }
    }
}

#[test]
fn spans_cover_the_requested_range_without_overlap() {
    let c0 = reach().snapshot("c0").unwrap();
    let block_box = BlockBox {
        min: [-2, -3, 0],
        max_exclusive: [2, 7, 3],
    };
    for column in c0
        .sample_volume(block_box, &["solid_occupancy"])
        .unwrap()
        .columns
    {
        assert_eq!(column.spans.first().unwrap().lo, -3);
        assert_eq!(column.spans.last().unwrap().hi, 7);
        for pair in column.spans.windows(2) {
            assert_eq!(pair[0].hi, pair[1].lo);
            assert_ne!(pair[0].occupancy, pair[1].occupancy);
        }
        assert!(
            column
                .spans
                .iter()
                .all(|s| s.lo < s.hi && s.material.is_none())
        );
    }
}

#[test]
fn a_corrupted_payload_is_refused_before_decoding() {
    let scratch = Scratch::copy_of("tiny-reach-v1", "corrupt");
    let path = scratch.0.join("c1.json");
    let mut bytes = std::fs::read(&path).unwrap();
    // Turn one digit into another: the file is still valid JSON of the right shape, so only
    // the digest can catch it.
    let at = bytes.iter().position(|b| *b == b'4').unwrap();
    bytes[at] = b'5';
    std::fs::write(&path, bytes).unwrap();
    match Fixture::open(&scratch.0) {
        Err(OpenError::CorruptArtifact {
            file,
            expected,
            actual,
        }) => {
            assert_eq!(file, "c1.json");
            assert_eq!(
                expected,
                "90678e10e75c548e123cba2c8650f5e313050b6559eee5ece971de3e5bc31426"
            );
            assert_ne!(actual, expected);
        }
        other => panic!("expected CorruptArtifact, got {:?}", other.err()),
    }
}

#[test]
fn an_unsupported_schema_is_refused() {
    let scratch = Scratch::copy_of("tiny-reach-v1", "schema");
    let path = scratch.0.join("manifest.json");
    let manifest = std::fs::read_to_string(&path).unwrap();
    std::fs::write(
        &path,
        manifest.replace("tethys.fixture/1", "tethys.fixture/2"),
    )
    .unwrap();
    match Fixture::open(&scratch.0) {
        Err(OpenError::UnsupportedSchema { found }) => assert_eq!(found, "tethys.fixture/2"),
        other => panic!("expected UnsupportedSchema, got {:?}", other.err()),
    }
}

#[test]
fn an_unknown_checkpoint_and_a_missing_fixture_are_typed_errors() {
    assert!(matches!(
        reach().snapshot("c9"),
        Err(OpenError::UnknownCheckpoint { .. })
    ));
    assert!(matches!(
        Fixture::open(fixtures().join("no-such-fixture")),
        Err(OpenError::Io { .. })
    ));
}

#[test]
fn the_authored_stepped_river_is_reproduced_then_rejected_as_unplayable() {
    let fixture = reach();
    for id in ["c0", "c1"] {
        let report = validate_playable(&fixture.snapshot(id).unwrap());
        assert!(
            !report.playable,
            "the negative control must be rejected at {id}"
        );
        assert_eq!(report.flowing_cells, 4);
    }
    // At c0 each of the three steps touches the next only along an edge:
    // water blocks y=4, y=3, y=2, y=1 in cells x=-2..1.
    let report = validate_playable(&fixture.snapshot("c0").unwrap());
    assert_eq!(
        report.violations,
        [
            Violation::NotFaceConnected {
                from: [-2, 0],
                to: [-1, 0],
                from_fluid_y: [4, 5],
                to_fluid_y: [3, 4],
            },
            Violation::NotFaceConnected {
                from: [-1, 0],
                to: [0, 0],
                from_fluid_y: [3, 4],
                to_fluid_y: [2, 3],
            },
            Violation::NotFaceConnected {
                from: [0, 0],
                to: [1, 0],
                from_fluid_y: [2, 3],
                to_fluid_y: [1, 2],
            },
        ]
    );
    // At c1 the first cell's bed drops to 3, so its water spans y=3..5 and now meets the
    // second cell at y=3. The other two steps stay broken.
    let report = validate_playable(&fixture.snapshot("c1").unwrap());
    assert_eq!(report.violations.len(), 2);
}

/// Hand-checked oracle for `tiny-fall-v1`, one row of four cells at z=0:
///
/// ```text
/// x        -2      -1       0       1
/// ground    4       3       1       1
/// water     5       5       4       2
/// fluid y  [4,5)   [3,5)   [1,4)   [1,2)
/// ```
///
/// Each cell shares a water block face with the next: y=4, then y=3, then y=1. The third cell
/// is the fall: its water column stands three blocks tall against the upstream cell.
#[test]
fn the_face_connected_fall_matches_its_hand_checked_oracle_and_passes() {
    let fixture = fall();
    let c0 = fixture.snapshot("c0").unwrap();
    let row = XzWindow {
        min: [-2, 0],
        max_exclusive: [2, 1],
    };
    let batch = c0
        .sample_surface(row, &["ground_m", "water_top_m", "outlet"])
        .unwrap();
    let got: Vec<(f64, f64)> = batch
        .cells
        .iter()
        .map(|c| {
            assert_eq!(c.get("outlet"), Some(&outlet("east-mouth")));
            (
                c.get("ground_m").and_then(FieldValue::as_number).unwrap(),
                c.get("water_top_m")
                    .and_then(FieldValue::as_number)
                    .unwrap(),
            )
        })
        .collect();
    assert_eq!(got, [(4.0, 5.0), (3.0, 5.0), (1.0, 4.0), (1.0, 2.0)]);

    let block_box = BlockBox {
        min: [-2, -4, 0],
        max_exclusive: [2, 8, 1],
    };
    let volume = c0.sample_volume(block_box, &["solid_occupancy"]).unwrap();
    let fluid: Vec<(i64, i64)> = volume
        .columns
        .iter()
        .map(|c| {
            let s = c
                .spans
                .iter()
                .find(|s| s.occupancy == Occupancy::Fluid)
                .unwrap();
            (s.lo, s.hi)
        })
        .collect();
    assert_eq!(fluid, [(4, 5), (3, 5), (1, 4), (1, 2)]);

    let report = validate_playable(&c0);
    assert!(report.playable, "{:?}", report.violations);
    assert_eq!(report.flowing_cells, 4);
}
