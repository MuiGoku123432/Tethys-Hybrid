//! `tethys report` at default world sizes (D-21): the counted D-09 checks pass on
//! fixed seeds, and the continent directory holds only what `generate` writes (D-22).

use std::path::{Path, PathBuf};
use std::process::{Command, Output};

/// A fresh `CARGO_TARGET_TMPDIR/{name}` directory.
fn fresh_dir(name: &str) -> PathBuf {
    let dir = Path::new(env!("CARGO_TARGET_TMPDIR")).join(name);
    if dir.exists() {
        std::fs::remove_dir_all(&dir).expect("clear work dir");
    }
    dir
}

fn tethys_report(args: &[&str], out: &Path) -> Output {
    Command::new(env!("CARGO_BIN_EXE_tethys"))
        .arg("report")
        .args(args)
        .arg("--out")
        .arg(out)
        .output()
        .expect("spawn tethys report")
}

/// File names in `dir` that are neither `continent-*.json` nor `*.tmap`.
fn foreign_files(dir: &Path) -> Vec<String> {
    std::fs::read_dir(dir)
        .expect("read continent dir")
        .map(|e| {
            e.expect("dir entry")
                .file_name()
                .to_string_lossy()
                .into_owned()
        })
        .filter(|n| {
            let continent = n.starts_with("continent-") && n.ends_with(".json");
            !(continent || n.ends_with(".tmap"))
        })
        .collect()
}

#[test]
#[cfg_attr(
    debug_assertions,
    ignore = "full-size report runs in release (D-17): cargo test --release -p tethys-cli --test report"
)]
fn report_passes_on_seed_1_and_writes_nothing_extra() {
    let out = fresh_dir("report-it");
    let output = tethys_report(&["--seed", "1", "--k", "0,0"], &out);
    let stdout = String::from_utf8_lossy(&output.stdout);
    println!("{stdout}");
    assert!(
        output.status.success(),
        "report failed:\n{stdout}\n{}",
        String::from_utf8_lossy(&output.stderr)
    );
    assert!(
        stdout.lines().any(|l| l.starts_with("PASS coast_step")),
        "{stdout}"
    );
    let continent = out.join("1").join("k0_0");
    assert_eq!(foreign_files(&continent), Vec::<String>::new());
}
