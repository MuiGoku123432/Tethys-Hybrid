//! `tethys sheet` writes report lines, renders and field dumps, and a second
//! run writes the same bytes.

use std::path::{Path, PathBuf};
use std::process::Command;

use tethys_engine::determinism::hash_tree;

fn work_dir(name: &str) -> PathBuf {
    let dir = Path::new(env!("CARGO_TARGET_TMPDIR")).join(name);
    if dir.exists() {
        std::fs::remove_dir_all(&dir).expect("clear work dir");
    }
    dir
}

/// Runs `setup` of the sheet into `out` and returns what it wrote on stderr.
fn sheet(setup: &str, out: &Path) -> String {
    let output = Command::new(env!("CARGO_BIN_EXE_tethys"))
        .args([
            "sheet",
            "--setup",
            setup,
            "--width",
            "100000",
            "--set",
            "sheet.grid=64",
            "--set",
            "sheet.myr=4",
            "--out",
        ])
        .arg(out)
        .output()
        .expect("spawn tethys");
    assert!(
        output.status.success(),
        "sheet failed: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    String::from_utf8_lossy(&output.stderr).into_owned()
}

#[test]
fn the_sheet_writes_reports_renders_and_fields_and_repeats_bit_for_bit() {
    let (first, second) = (work_dir("sheet-a"), work_dir("sheet-b"));
    let stderr = sheet("indenter", &first);
    sheet("indenter", &second);
    for setup in ["weak-zone", "rift"] {
        sheet(setup, &first);
        sheet(setup, &second);
    }
    // Timings go to stderr, a line per solve and a summary from the seventh
    // solve on, and never into the hashed output.
    assert!(stderr.contains("solve 7: 3.5 Myr"), "{stderr}");
    assert!(
        stderr.contains("sheet timing over solves 6..7: median solve"),
        "{stderr}"
    );

    for (setup, line, render) in [
        ("indenter", "belt: ", "belt.png"),
        ("weak-zone", "range: ", "range.png"),
        ("rift", "rift: ", "rift.png"),
    ] {
        let dir = first.join(setup);
        let report = std::fs::read_to_string(dir.join("report.txt")).expect("report.txt");
        assert!(
            report.starts_with(&format!("sheet: {setup}, 64 cells")),
            "{report}"
        );
        assert!(report.contains(line), "{setup}: {report}");
        assert!(!report.contains(" ms"), "timing in the report: {report}");
        for line in report.lines() {
            assert!(
                line.ends_with(']'),
                "report line without its bracket: {line}"
            );
        }
        for png in ["thickening.png", "strain_rate.png", render] {
            assert!(dir.join(png).is_file(), "{setup}: {png}");
        }
        for field in ["thickness_m", "initial_thickness_m", "u_m_s", "v_m_s"] {
            let bytes = std::fs::metadata(dir.join("fields").join(format!("{field}.f64")))
                .unwrap_or_else(|e| panic!("{setup} {field}: {e}"))
                .len();
            assert_eq!(bytes, 8 * 64 * 64, "{setup} {field}");
        }
    }

    let (a, b) = (hash_tree(&first), hash_tree(&second));
    assert_eq!(a.expect("hash first"), b.expect("hash second"));
    std::fs::remove_dir_all(&first).expect("remove first");
    std::fs::remove_dir_all(&second).expect("remove second");
}

#[test]
fn the_sheet_reads_only_its_own_section() {
    let out = work_dir("sheet-section");
    let output = Command::new(env!("CARGO_BIN_EXE_tethys"))
        .args([
            "sheet",
            "--setup",
            "indenter",
            "--set",
            "lithosphere.grid=64",
            "--out",
        ])
        .arg(&out)
        .output()
        .expect("spawn tethys");
    assert!(!output.status.success());
    assert!(!out.exists(), "nothing is written on a bad section");
}
