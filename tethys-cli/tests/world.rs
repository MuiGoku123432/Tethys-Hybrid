//! The world cache commands: `tethys cache prune` keeps only the newest world
//! of each seed, and `tethys cache size` lists what is cached.

use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::{Duration, SystemTime};

fn fresh_dir(name: &str) -> PathBuf {
    let dir = Path::new(env!("CARGO_TARGET_TMPDIR"))
        .join("world-cli")
        .join(name);
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("create work dir");
    dir
}

/// A stand-in world directory holding `bytes` bytes in one region file,
/// written `age` ago.
fn fake_world(out: &Path, seed: u64, key16: &str, bytes: usize, age: Duration) -> PathBuf {
    let root = out.join("worlds").join(seed.to_string()).join(key16);
    let regions = root.join("regions");
    std::fs::create_dir_all(&regions).expect("create world dirs");
    let file = regions.join(format!("r0_0-{key16}.tmap"));
    std::fs::write(&file, vec![7u8; bytes]).expect("write region");
    std::fs::File::options()
        .write(true)
        .open(&file)
        .and_then(|f| f.set_modified(SystemTime::now() - age))
        .expect("set modification time");
    root
}

fn tethys(args: &[&str]) -> (bool, String) {
    let out = Command::new(env!("CARGO_BIN_EXE_tethys"))
        .args(args)
        .output()
        .expect("run tethys");
    (
        out.status.success(),
        String::from_utf8_lossy(&out.stdout).into_owned(),
    )
}

#[test]
fn cache_prune_keeps_the_newest_world_of_each_seed_and_reports_bytes_freed() {
    let out = fresh_dir("prune");
    let old = fake_world(&out, 7, "aaaaaaaaaaaaaaaa", 1000, Duration::from_secs(3600));
    let new = fake_world(&out, 7, "bbbbbbbbbbbbbbbb", 300, Duration::from_secs(60));
    let older = fake_world(&out, 7, "cccccccccccccccc", 500, Duration::from_secs(7200));
    let only = fake_world(&out, 9, "dddddddddddddddd", 200, Duration::from_secs(9000));
    let dir = out.to_str().expect("utf-8 path");

    let (ok, size) = tethys(&["cache", "size", "--out", dir]);
    assert!(ok, "{size}");
    assert!(size.contains("2000 bytes"), "{size}");

    let (ok, report) = tethys(&["cache", "prune", "--out", dir]);
    assert!(ok, "{report}");
    assert!(new.exists() && only.exists());
    assert!(!old.exists() && !older.exists());
    assert!(report.contains("freed 1500 bytes"), "{report}");
    assert!(report.contains("aaaaaaaaaaaaaaaa") && report.contains("cccccccccccccccc"));

    let (ok, size) = tethys(&["cache", "size", "--out", dir]);
    assert!(ok, "{size}");
    assert!(size.contains("500 bytes"), "{size}");
    let _ = std::fs::remove_dir_all(&out);
}
