# Working on Tethys

This is the independent Tethys 2.0 foundation. Use the original repository as read-only research evidence. Work through the next accepted milestone in [the roadmap](docs/ROADMAP.md). The [fixture reader and headless probe](docs/plans/PHASE_1_LIVING_WATERSHED.md#recommended-next-implementation-prompt) are implemented in `crates/tethys-core` and `crates/tethys-cli` and await the owner's contract review. After that review, the next coding assignment is the reference watershed simulation in [Track A](docs/plans/PHASE_1_SIMULATION.md).

- Resolve conflicting claims in this order: current owner instruction, recorded owner answers, verified experimental results and source, player vision, design proposals, then historical plans. Trace an important claim to [evidence and assumptions](docs/research/EVIDENCE_AND_ASSUMPTIONS.md). Preserve the difference between an authored fixture, measured output and a proposed target.
- For decisions about terrain ownership or persistence, read [architecture](docs/ARCHITECTURE.md) and [storage and sampling](docs/STORAGE_AND_SAMPLING.md). Use [the glossary](GLOSSARY.md) for world, geological and sampling terms. Keep the reason for an architectural choice in one decision record and link its implementation contract.
- For simulation, refinement, Studio or boundaries, follow the relevant track's handoff and test its failure cases through the shared sampler. Collect evidence against the published [validation criteria](docs/VALIDATION.md). Record fixture, build, units, hardware and run conditions with a result.
- Before porting a kernel, identify its original revision, dependencies, assumptions, applicable notices, and the failing reference test it would address. [Inventory](docs/research/LEGACY_COMPONENT_INVENTORY.md)
- Before acquiring data or publishing model-derived outputs, follow the [source ledger and owner notification policy](docs/DATASETS_AND_LICENSING.md). Keep large maps, model weights, run caches and local machine paths out of commits.
- The rendered guide has editable source and [rebuild instructions](docs/visuals/NOTICES.md). Recheck the rendered offline page for changes to the figures or interactivity.

## Rust

The toolchain is pinned in `rust-toolchain.toml`. The lint policy in `Cargo.toml` (`[workspace.lints]`) and `clippy.toml` comes from the Beautiful Rust plugin; if that plugin is installed, follow its `rust-best-practices` skill when writing Rust and its `rust-review` skill when reviewing it. Before handing back Rust code, run these and fix what they report:

```sh
cargo fmt --all
cargo clippy --workspace --all-targets --all-features -- -D warnings
cargo test --workspace
cargo doc --no-deps --workspace
```

Fix a lint instead of silencing it. Where a lint is wrong for one item, use `#[expect(clippy::name, reason = "...")]` on the narrowest item.
