//! Visit-order determinism check (ENG-05, D-07): generate the 3x3 continent grid in
//! several hash-derived shuffled orders, each into its own fresh directory, and
//! compare the blake3 of every file across the trees. Single-threaded by design.
//!
//! The world form creates one finite world twice and builds its regions in two
//! orders with different worker counts, then compares the two trees the same
//! way: a region's bytes must not depend on build order or on which regions
//! were built before it.

use std::collections::BTreeMap;
use std::fmt;
use std::path::{Path, PathBuf};

use crate::hash::hash;
use crate::params::Overrides;
use crate::pipeline::{EngineError, Request, generate};
use crate::world::{
    BuildControl, BuildEvent, BuildOptions, OnlyRegions, RegionJobs, WorldConfig, WorldRegions,
    build_regions, create_world,
};

/// Salt for visit-order shuffles. Never used by any stage, so orders cannot
/// correlate with generated content.
const SALT_ORDER: u64 = 0x4f52_4445; // "ORDE"

/// Every k in {-1,0,1}x{-1,0,1}, row-major. Negative cells are included on purpose.
pub const GRID: [(i32, i32); 9] = [
    (-1, -1),
    (0, -1),
    (1, -1),
    (-1, 0),
    (0, 0),
    (1, 0),
    (-1, 1),
    (0, 1),
    (1, 1),
];

/// `n` Fisher-Yates permutations of [`GRID`]; step `s` of order `o` draws from
/// `hash(seed, SALT_ORDER, 0, 0, o * 16 + s)`, so orders are reproducible.
pub fn visit_orders(seed: u64, n: usize) -> Vec<Vec<(i32, i32)>> {
    (0..n as u64)
        .map(|o| {
            let mut order = GRID.to_vec();
            for step in (1..order.len()).rev() {
                let h = hash(seed, SALT_ORDER, 0, 0, o * 16 + step as u64);
                let j = (h % (step as u64 + 1)) as usize;
                order.swap(step, j);
            }
            order
        })
        .collect()
}

/// blake3 of every regular file under `root`, keyed by its '/'-separated path
/// relative to `root`. Entries are visited in name order; anything that is neither
/// a directory nor a regular file (or a non-UTF-8 name) is an error.
pub fn hash_tree(root: &Path) -> std::io::Result<BTreeMap<String, [u8; 32]>> {
    let mut out = BTreeMap::new();
    walk(root, "", &mut out)?;
    Ok(out)
}

fn walk(dir: &Path, prefix: &str, out: &mut BTreeMap<String, [u8; 32]>) -> std::io::Result<()> {
    let mut entries = std::fs::read_dir(dir)?.collect::<Result<Vec<_>, _>>()?;
    entries.sort_by_key(|e| e.file_name());
    for entry in entries {
        let name = entry.file_name().into_string().map_err(|n| {
            std::io::Error::new(
                std::io::ErrorKind::InvalidData,
                format!("non-UTF-8 file name {n:?} under {}", dir.display()),
            )
        })?;
        let rel = if prefix.is_empty() {
            name
        } else {
            format!("{prefix}/{name}")
        };
        let kind = entry.file_type()?;
        if kind.is_dir() {
            walk(&entry.path(), &rel, out)?;
        } else if kind.is_file() {
            let bytes = std::fs::read(entry.path())?;
            out.insert(rel, *blake3::hash(&bytes).as_bytes());
        } else {
            return Err(std::io::Error::new(
                std::io::ErrorKind::InvalidData,
                format!("unexpected non-regular entry {rel} under {}", dir.display()),
            ));
        }
    }
    Ok(())
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DiffKind {
    OnlyInReference,
    OnlyInCandidate,
    ContentDiffers,
}

impl fmt::Display for DiffKind {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            DiffKind::OnlyInReference => "only in reference",
            DiffKind::OnlyInCandidate => "only in candidate",
            DiffKind::ContentDiffers => "content differs",
        })
    }
}

/// One file that is not identical between the reference tree and tree `tree`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Difference {
    pub tree: String,
    pub path: String,
    pub kind: DiffKind,
}

/// Compares path sets and content hashes; `label` names the candidate tree.
pub fn compare_trees(
    reference: &BTreeMap<String, [u8; 32]>,
    candidate: &BTreeMap<String, [u8; 32]>,
    label: &str,
) -> Vec<Difference> {
    let diff = |path: &str, kind| Difference {
        tree: label.to_owned(),
        path: path.to_owned(),
        kind,
    };
    let mut out = Vec::new();
    for (path, h) in reference {
        match candidate.get(path) {
            None => out.push(diff(path, DiffKind::OnlyInReference)),
            Some(c) if c != h => out.push(diff(path, DiffKind::ContentDiffers)),
            Some(_) => {}
        }
    }
    for path in candidate.keys() {
        if !reference.contains_key(path) {
            out.push(diff(path, DiffKind::OnlyInCandidate));
        }
    }
    out
}

#[derive(Debug)]
pub struct DeterminismReport {
    pub seed: u64,
    pub orders: Vec<Vec<(i32, i32)>>,
    /// All trees hashed, including the `order-0` reference.
    pub trees_compared: usize,
    /// Files in the `order-0` reference tree.
    pub files_per_tree: usize,
    pub differences: Vec<Difference>,
}

/// Generates [`GRID`] once per visit order into `{work_dir}/order-{i}` (removed and
/// recreated; nothing else under `work_dir` is deleted), full pipeline, no cache,
/// sequentially. Every other order tree and every `extra_trees` entry is compared
/// against `order-0`.
pub fn check_determinism(
    seed: u64,
    overrides: &Overrides,
    work_dir: &Path,
    orders: usize,
    extra_trees: &[(String, PathBuf)],
) -> Result<DeterminismReport, EngineError> {
    if orders == 0 {
        return Err(EngineError::Io(std::io::Error::new(
            std::io::ErrorKind::InvalidInput,
            "check_determinism needs at least one visit order",
        )));
    }
    let visit = visit_orders(seed, orders);
    let mut trees: Vec<(String, PathBuf)> = Vec::with_capacity(orders + extra_trees.len());
    for (i, order) in visit.iter().enumerate() {
        let dir = work_dir.join(format!("order-{i}"));
        if dir.exists() {
            std::fs::remove_dir_all(&dir)?;
        }
        std::fs::create_dir_all(&dir)?;
        for &k in order {
            generate(&Request {
                seed,
                k,
                overrides,
                out_dir: &dir,
                through: None,
                no_cache: true,
            })?;
        }
        trees.push((format!("order-{i}"), dir));
    }
    trees.extend(extra_trees.iter().cloned());

    let (files_per_tree, differences) = compare_tree_set(&trees)?;
    Ok(DeterminismReport {
        seed,
        orders: visit,
        trees_compared: trees.len(),
        files_per_tree,
        differences,
    })
}

/// Compares every tree in `trees` against the first, returning the number of
/// files in the first and every difference.
pub fn compare_tree_set(trees: &[(String, PathBuf)]) -> std::io::Result<(usize, Vec<Difference>)> {
    let Some((_, first)) = trees.first() else {
        return Ok((0, Vec::new()));
    };
    let reference = hash_tree(first)?;
    let mut differences = Vec::new();
    for (label, dir) in &trees[1..] {
        differences.extend(compare_trees(&reference, &hash_tree(dir)?, label));
    }
    Ok((reference.len(), differences))
}

#[derive(Debug)]
pub struct WorldDeterminismReport {
    pub seed: u64,
    /// Each tree's label and directory; the first is the reference.
    pub trees: Vec<(String, PathBuf)>,
    /// Files in the reference tree: world sidecars, broad tiles and regions.
    pub files_per_tree: usize,
    /// Regions built in each tree.
    pub regions_built: usize,
    pub differences: Vec<Difference>,
}

/// Creates the world of `seed` twice, each into its own fresh directory under
/// `work_dir` (`order-0` and `order-1`, removed and recreated; nothing else
/// there is deleted), and builds its regions (only those in `only`, when
/// given) once from the north-west corner on one worker and once from the
/// south-east corner on `workers`, then compares the two trees file by file.
/// Build events (pauses for low disk space among them) go to `events`. A
/// region that fails to build is an error.
pub fn check_world_determinism(
    seed: u64,
    overrides: &Overrides,
    work_dir: &Path,
    workers: usize,
    only: Option<&[(u32, u32)]>,
    events: &(dyn Fn(&BuildEvent) + Sync),
) -> Result<WorldDeterminismReport, EngineError> {
    let config = WorldConfig::resolve(seed, overrides)?;
    let corner = config.spec.geometry.playable_blocks;
    let runs = [
        ("order-0", "north-west", (0, 0), 1),
        ("order-1", "south-east", (corner, corner), workers.max(1)),
    ];
    let mut trees = Vec::with_capacity(runs.len());
    let mut regions_built = 0;
    for (label, from, focus, workers) in runs {
        let dir = work_dir.join(label);
        if dir.exists() {
            std::fs::remove_dir_all(&dir)?;
        }
        std::fs::create_dir_all(&dir)?;
        let world = create_world(&dir, config.clone())?;
        let all = WorldRegions::new(&world);
        let selected;
        let jobs: &dyn RegionJobs = match only {
            Some(only) => {
                crate::world::check_in_grid(only, all.side())?;
                selected = OnlyRegions::new(&all, only);
                &selected
            }
            None => &all,
        };
        let opts = BuildOptions {
            workers,
            ..BuildOptions::default()
        };
        let summary = build_regions(jobs, &BuildControl::new(focus), &opts, events)?;
        if let Some((index, error)) = summary.failed.first() {
            return Err(EngineError::Stage {
                stage: "determinism",
                message: format!("{label}: region ({}, {}) failed: {error}", index.0, index.1),
            });
        }
        regions_built = summary.built + summary.cached;
        trees.push((format!("{label} (from the {from}, {workers} workers)"), dir));
    }
    let (files_per_tree, differences) = compare_tree_set(&trees)?;
    Ok(WorldDeterminismReport {
        seed,
        trees,
        files_per_tree,
        regions_built,
        differences,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp_dir(test: &str) -> PathBuf {
        let dir =
            std::env::temp_dir().join(format!("tethys-determinism-{}-{test}", std::process::id()));
        if dir.exists() {
            std::fs::remove_dir_all(&dir).expect("clear temp dir");
        }
        std::fs::create_dir_all(&dir).expect("create temp dir");
        dir
    }

    fn sorted(mut v: Vec<(i32, i32)>) -> Vec<(i32, i32)> {
        v.sort_unstable();
        v
    }

    #[test]
    fn visit_orders_are_reproducible_distinct_permutations_of_the_grid() {
        let orders = visit_orders(7, 3);
        assert_eq!(orders.len(), 3);
        let grid = sorted(GRID.to_vec());
        for order in &orders {
            assert_eq!(sorted(order.clone()), grid, "not a permutation: {order:?}");
        }
        let distinct = orders
            .iter()
            .enumerate()
            .filter(|(i, o)| orders[..*i].iter().all(|p| p != *o))
            .count();
        assert!(distinct >= 2, "orders do not differ: {orders:?}");
        assert!(
            orders.iter().any(|o| o.as_slice() != GRID.as_slice()),
            "every order is the unshuffled grid"
        );
        assert_eq!(visit_orders(7, 3), orders);
        assert_ne!(visit_orders(8, 3), orders);
    }

    #[test]
    fn compare_trees_reports_changed_removed_and_added_paths() {
        let reference: BTreeMap<String, [u8; 32]> = [
            ("a".to_owned(), [1; 32]),
            ("b/c".to_owned(), [2; 32]),
            ("d".to_owned(), [3; 32]),
        ]
        .into_iter()
        .collect();
        assert!(compare_trees(&reference, &reference.clone(), "same").is_empty());

        let mut candidate = reference.clone();
        candidate.insert("b/c".to_owned(), [9; 32]);
        candidate.remove("d");
        candidate.insert("e".to_owned(), [4; 32]);
        let diff = |path: &str, kind| Difference {
            tree: "cand".to_owned(),
            path: path.to_owned(),
            kind,
        };
        assert_eq!(
            compare_trees(&reference, &candidate, "cand"),
            vec![
                diff("b/c", DiffKind::ContentDiffers),
                diff("d", DiffKind::OnlyInReference),
                diff("e", DiffKind::OnlyInCandidate),
            ]
        );
    }

    #[test]
    fn hash_tree_changes_only_the_flipped_file() {
        let root = temp_dir("hash-tree");
        std::fs::create_dir_all(root.join("7/k-1_0")).expect("mkdir");
        std::fs::write(root.join("top.json"), b"{}\n").expect("write");
        std::fs::write(root.join("7/k-1_0/crust.tmap"), [0u8, 1, 2, 3]).expect("write");
        std::fs::write(root.join("7/k-1_0/continent.json"), b"{\"k\":1}").expect("write");
        let before = hash_tree(&root).expect("hash");
        assert_eq!(
            before.keys().map(String::as_str).collect::<Vec<_>>(),
            vec!["7/k-1_0/continent.json", "7/k-1_0/crust.tmap", "top.json"]
        );
        assert_eq!(before["top.json"], *blake3::hash(b"{}\n").as_bytes());

        std::fs::write(root.join("7/k-1_0/crust.tmap"), [0u8, 1, 0xfd, 3]).expect("flip");
        let after = hash_tree(&root).expect("hash");
        let changed: Vec<&str> = before
            .keys()
            .filter(|p| before[*p] != after[*p])
            .map(String::as_str)
            .collect();
        assert_eq!(changed, vec!["7/k-1_0/crust.tmap"]);
        std::fs::remove_dir_all(&root).expect("cleanup");
    }
}
