//! ENG-08 manifest: `tethys manifest --dir DIR` lists every file with its blake3, sorted
//! by '/'-separated path, and fails loudly on an empty or missing directory so two broken
//! legs can never compare equal.

use std::path::{Path, PathBuf};
use std::process::{Command, Output};

use tethys_engine::determinism::hash_tree;
use tethys_engine::hex;

fn work_dir(name: &str) -> PathBuf {
    let dir = Path::new(env!("CARGO_TARGET_TMPDIR")).join(name);
    if dir.exists() {
        std::fs::remove_dir_all(&dir).expect("clear work dir");
    }
    dir
}

fn tethys(args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_tethys"))
        .args(args)
        .output()
        .expect("spawn tethys")
}

#[test]
fn manifest_lists_every_file_sorted_with_blake3() {
    let dir = work_dir("manifest-it");
    let dir_arg = dir.to_str().expect("utf-8 temp path");
    let generated = tethys(&[
        "generate",
        "--seed",
        "1",
        "--k",
        "0,0",
        "--out",
        dir_arg,
        "--set",
        "world.size_min_blocks=8192",
        "--set",
        "world.size_max_blocks=8192",
        "--through",
        "relief",
    ]);
    assert!(
        generated.status.success(),
        "generate failed: {}",
        String::from_utf8_lossy(&generated.stderr)
    );

    let output = tethys(&["manifest", "--dir", dir_arg]);
    assert!(
        output.status.success(),
        "manifest failed: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    let text = String::from_utf8(output.stdout).expect("manifest is UTF-8");
    assert!(
        text.ends_with('\n') && !text.contains('\r'),
        "LF line ends only"
    );

    let lines: Vec<(&str, &str)> = text
        .lines()
        .map(|line| {
            let (hash, path) = line.split_once("  ").expect("hash, two spaces, path");
            (hash, path)
        })
        .collect();
    for (hash, path) in &lines {
        assert_eq!(hash.len(), 64, "hash width in {path}");
        assert!(
            hash.bytes()
                .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b)),
            "lowercase hex in {path}"
        );
        assert!(!path.contains('\\'), "'/' separators in {path}");
    }
    assert!(
        lines.windows(2).all(|pair| pair[0].1 < pair[1].1),
        "paths strictly ascending"
    );

    let expected = hash_tree(&dir).expect("hash tree");
    assert!(!expected.is_empty(), "generate wrote files");
    let expected: Vec<(String, String)> = expected
        .iter()
        .map(|(path, hash)| (hex(hash), path.clone()))
        .collect();
    let got: Vec<(String, String)> = lines
        .iter()
        .map(|(hash, path)| ((*hash).to_owned(), (*path).to_owned()))
        .collect();
    assert_eq!(got, expected, "manifest equals hash_tree");

    std::fs::remove_dir_all(&dir).expect("remove work dir");
}

#[test]
fn manifest_of_an_empty_dir_fails() {
    let dir = work_dir("manifest-empty");
    std::fs::create_dir_all(&dir).expect("create dir");
    let output = tethys(&["manifest", "--dir", dir.to_str().expect("utf-8 temp path")]);
    assert!(!output.status.success(), "empty tree must fail");
    assert!(
        output.stdout.is_empty(),
        "nothing printed for an empty tree"
    );
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(stderr.contains("no files under"), "stderr: {stderr}");
    std::fs::remove_dir_all(&dir).expect("remove work dir");
}

#[test]
fn manifest_of_a_missing_dir_fails() {
    let dir = work_dir("manifest-missing");
    let output = tethys(&["manifest", "--dir", dir.to_str().expect("utf-8 temp path")]);
    assert!(!output.status.success(), "missing dir must fail");
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(stderr.contains("cannot hash"), "stderr: {stderr}");
}
