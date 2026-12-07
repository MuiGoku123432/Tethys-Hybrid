# Deferred items (phase 02.7)

## 2026-12-07, plan 5 checks: clippy on the pinned toolchain

- `cargo clippy --release --workspace --all-targets -- -D warnings` with the pinned toolchain's own clippy
  (0.1.98, `~/.rustup/toolchains/1.98.1-aarch64-apple-darwin/bin` first on PATH) fails on 12
  `needless_range_loop` lints, the same 12 on the plan-base tree 84e5b7f:
  `stages/tectonics/mantle.rs` 170, 177, 853; `stages/tectonics/plates.rs` 699, 1747;
  `stages/tectonics/rules.rs` 2526; `stages/sheet/solver.rs` 241, 270; `stages/crust/flexure.rs` 563;
  `world/cut_rule.rs` 891; `report/breathe.rs` 1214; `report.rs` 1692.
- Without the toolchain's bin on PATH, `cargo clippy` resolves to Homebrew's `cargo-clippy` (0.1.100),
  which passes; earlier "clippy clean" lines were that clippy.
- Not fixed here (outside the checks' scope; touches tectonics and sheet code). Fix with iterator forms or
  a scoped `#[allow]`, then run clippy with the pinned bin first on PATH.
- **Resolved 2026-12-07** (6187b93, 1407fbe): the 12 lints and a thirteenth in `tests/tectonics.rs` fixed;
  `scripts/gate.sh` now runs every gate step on the pinned toolchain and fails on any other. Full gate passed
  on 1.98.1 (`02.7-05-CHECKS.md`, addendum).
