//! ENG-05 acceptance at default world sizes (D-17): the 3x3 grid generated in three
//! shuffled visit orders and by fresh `tethys generate` processes is byte-identical,
//! and a one-byte tamper is reported as exactly one differing file.

use std::path::{Path, PathBuf};
use std::process::Command;

use tethys_engine::determinism::{DiffKind, GRID, check_determinism, compare_trees, hash_tree};
use tethys_engine::params::Overrides;
use tethys_engine::stages::PIPELINE;

const SEED: u64 = 20261118;

/// First `.tmap` file under `dir`, in name order.
fn first_map_file(dir: &Path) -> Option<PathBuf> {
    let mut entries: Vec<_> = std::fs::read_dir(dir)
        .expect("read dir")
        .map(|e| e.expect("dir entry").path())
        .collect();
    entries.sort();
    entries.into_iter().find_map(|p| {
        if p.is_dir() {
            first_map_file(&p)
        } else {
            (p.extension().is_some_and(|e| e == "tmap")).then_some(p)
        }
    })
}

#[test]
#[cfg_attr(
    debug_assertions,
    ignore = "full-size 3x3 determinism grid runs in release (D-17): cargo test --release -p tethys-cli --test determinism"
)]
fn grid_is_byte_identical_across_orders_and_processes() {
    let work = Path::new(env!("CARGO_TARGET_TMPDIR")).join("determinism-it");
    if work.exists() {
        std::fs::remove_dir_all(&work).expect("clear work dir");
    }
    std::fs::create_dir_all(&work).expect("create work dir");
    let fresh = work.join("fresh");

    // note: deliberately duplicates the fresh-process loop in main.rs
    // (generate_fresh_processes); two uses, so no shared helper yet.
    for (x, z) in GRID {
        let output = Command::new(env!("CARGO_BIN_EXE_tethys"))
            .arg("generate")
            .arg("--seed")
            .arg(SEED.to_string())
            .arg(format!("--k={x},{z}"))
            .arg("--out")
            .arg(&fresh)
            .output()
            .expect("spawn tethys generate");
        assert!(
            output.status.success(),
            "generate --k={x},{z} failed: {}",
            String::from_utf8_lossy(&output.stderr)
        );
    }

    let report = check_determinism(
        SEED,
        &Overrides::default(),
        &work,
        3,
        &[("fresh-process".into(), fresh.clone())],
    )
    .expect("check_determinism");
    assert!(
        report.differences.is_empty(),
        "differences: {:?}",
        report.differences
    );
    assert_eq!(report.trees_compared, 4);
    assert!(
        report.files_per_tree >= 9 * (1 + PIPELINE.len()),
        "files per tree {} < {}",
        report.files_per_tree,
        9 * (1 + PIPELINE.len())
    );

    // Non-vacuity: flip one byte of one map file in the fresh tree.
    let target = first_map_file(&fresh).expect("a map file in the fresh tree");
    let mut bytes = std::fs::read(&target).expect("read map file");
    let mid = bytes.len() / 2;
    bytes[mid] ^= 0xff;
    std::fs::write(&target, &bytes).expect("write tampered map file");
    let rel = target
        .strip_prefix(&fresh)
        .expect("under fresh")
        .components()
        .map(|c| c.as_os_str().to_str().expect("utf-8 path"))
        .collect::<Vec<_>>()
        .join("/");

    let reference = hash_tree(&work.join("order-0")).expect("hash order-0");
    let tampered = hash_tree(&fresh).expect("hash fresh");
    let diffs = compare_trees(&reference, &tampered, "fresh-process");
    assert_eq!(diffs.len(), 1, "expected one difference, got {diffs:?}");
    assert_eq!(diffs[0].path, rel);
    assert_eq!(diffs[0].kind, DiffKind::ContentDiffers);

    std::fs::remove_dir_all(&work).expect("cleanup");
}
