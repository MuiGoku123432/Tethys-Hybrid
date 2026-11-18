<p align="center">
  <img src="docs/assets/tethys-banner.jpg" alt="Tethys: a new approach to world generation" width="100%">
</p>

<p align="center">
  <b>An endless ocean of finite, fully simulated continents for Minecraft.</b><br>
  <i>Geography first, terrain second.</i>
</p>

<p align="center">
  <img alt="Minecraft 1.21.1" src="https://img.shields.io/badge/Minecraft-1.21.1-62B47A?style=for-the-badge">
  <img alt="NeoForge" src="https://img.shields.io/badge/NeoForge-Java%2021-E04E14?style=for-the-badge">
  <img alt="Rust engine" src="https://img.shields.io/badge/Engine-Rust%201.98-B7410E?style=for-the-badge&logo=rust&logoColor=white">
  <img alt="Build height" src="https://img.shields.io/badge/Build%20height-y%201024-3B6EA5?style=for-the-badge">
  <img alt="Status: pre-alpha" src="https://img.shields.io/badge/Status-pre--alpha-8A6D3B?style=for-the-badge">
  <a href="LICENSE"><img alt="Licence: ARR" src="https://img.shields.io/badge/Licence-ARR-555555?style=for-the-badge"></a>
</p>

<p align="center">
  <a href="#what-is-tethys">About</a> ·
  <a href="#features">Features</a> ·
  <a href="#how-it-works">How it works</a> ·
  <a href="#getting-started">Getting started</a> ·
  <a href="#the-viewer">Viewer</a> ·
  <a href="#roadmap">Roadmap</a> ·
  <a href="#how-ai-is-used">AI use</a> ·
  <a href="#compatibility">Compatibility</a>
</p>

---

> [!WARNING]
> **Tethys is pre-alpha.** The Rust engine and its inspection tools exist and
> work today. **There is no Minecraft mod jar yet:** the NeoForge integration
> arrives in phase 2 of the [roadmap](#roadmap). Everything below marked
> *planned* is designed but not built.

> [!IMPORTANT]
> **AI was used to make this mod.** Read [how AI is used](#how-ai-is-used)
> before you play with it or rely on it.

## What is Tethys?

Most Minecraft world generators work one block column at a time. They ask a
stack of noise functions "how high is the ground here?", and they never see the
landscape as a whole. That works for hills. It cannot make a river that truly
runs downhill to the sea, a lake that spills through its outlet, or a desert
that sits in the rain shadow of the range beside it.

Tethys does it the other way round. The world is an **endless ocean** dotted
with **finite continents and islands**. Each landmass is **simulated whole**
before any chunk exists: plate boundaries raise mountain belts, rock layers
resist or give way, rivers carve valleys and fill lakes, climate follows the
mountains, glaciers cut fjords, and the sea rises into drowned valleys. Only
then does Minecraft build the blocks, straight from the simulation.

> *What if Minecraft generated not just terrain, but the geographical systems
> responsible for that terrain?*

The goal is not taller mountains or more biomes. It is **relationships**: a
river that belongs to its basin, a fjord that belongs to its glaciated coast, a
green river corridor crossing a dry plain like the Nile. Earth is a library of
analogues, never a template to copy.

## Features

| Feature | Status |
|---|---|
| **Endless ocean, finite continents.** Continents sit on a jittered grid, each one closed: every drop of rain ends at its own coast or in a lake. | Built: engine |
| **Byte-identical determinism.** The same seed gives the same files on any machine, in any generation order. Checked on a 3×3 grid of continents. | Built: engine |
| **Tectonic mountain belts.** Plate-lite crust with convergent and divergent boundaries; ranges follow uplift, not noise. | Built: engine |
| **Every stage inspectable.** Each stage writes its own versioned map file, viewable as a heat map with legend, scale and per-cell values. | Built: engine + viewer |
| **Built for AI co-working.** Every image has a JSON sidecar, every view has an agent URL with a JSON twin, and `layers.json` documents every layer. | Built: engine + viewer |
| **Rivers and lakes that are correct by construction.** Lake-aware drainage and implicit stream-power erosion, with zero leaking rivers as a counted check. | Planned: phase 3 |
| **Real rock strata.** Hard bands stand as ridges and headlands, soft rock wears into valleys, and cliffs show their layers in game. | Planned: phases 3, 5 |
| **Simulated climate.** Wet windward coasts, rain-shadow steppes and green river corridors, mapped onto Minecraft's own climate parameters. | Planned: phase 4 |
| **Glaciers and sea-level change.** U-valleys, hanging valleys, fjords, skerries, rias and estuaries emerge from processes. | Planned: phase 4 |
| **Terrain to y 1024.** Huge ranges well above vanilla's 320, built from the same Rust column function the viewer shows. | Planned: phase 2 |
| **Blocky 3D view.** Fly over exactly what Minecraft will build, before you ever launch the game. | Planned: phase 6 |

**No scene is hand-authored.** Nothing in the code knows what a "fjord" or a
"delta" is. Landscapes emerge from a few processes, a seed and a climate band,
and good seeds are found by surveying many, never by special-casing one.

## How it works

<p align="center">
  <img src="docs/assets/architecture.svg" alt="Tethys architecture: a seed places a continent; the Rust engine runs crust, uplift and relief (built) then drainage, erosion and climate (planned); each stage writes a versioned map file; the CLI and viewer read the cache; a planned column function feeds the NeoForge mod through one JNI call per chunk" width="100%">
</p>

**Implemented stages today:** `crust` (continent footprint, plates and
boundaries), `uplift` (mountain belts from convergent boundaries) and `relief`
(height in metres). The later stages are on the roadmap.

**Design rules the engine holds to:**

- **One continent, one simulation.** Each continent is simulated in full, with
  closed drainage, then cached. The world never ends: new continents are
  simulated as players approach.
- **Determinism is enforced, not hoped for.** Pure-Rust maths, no fused
  multiply-add, fixed-order reductions. Clippy bans the non-deterministic APIs
  in the engine crate, and `tethys check-determinism` compares blake3 hashes
  across shuffled generation orders and a fresh process.
- **Metres are the engine unit.** Heights in layers and legends are real
  metres; the mod maps them to blocks.
- **Stages are additive.** A new process is a new stage file and one pipeline
  entry. No existing stage changes.
- **What you inspect is what you get.** The viewer's block zoom and the game
  call the same column function.

## Getting started

### Requirements

- [rustup](https://rustup.rs/). The toolchain (Rust 1.98.1, with clippy and
  rustfmt) is pinned in `rust-toolchain.toml` and installs itself on first build.
- macOS, Linux or Windows.

### Build

```sh
git clone https://github.com/MuiGoku123432/Tethys.git tethys
cd tethys
cargo build --release
```

The binaries are `target/release/tethys` (CLI and agent server) and
`target/release/tethys-viewer` (desktop viewer).

### Generate your first continent

```sh
# Simulate the continent in grid cell (0,0) for seed 42.
tethys generate --seed 42 --k 0,0
# crust  c21a95503c1c9112  870 ms computed
# uplift 1251d89055b46856   59 ms computed
# relief 6f3f952fd1c07cf6  111 ms computed
```

Stage outputs land in `tethys-cache/42/k0_0/`. A rerun reuses the cache; pass
`--no-cache` to recompute, or `--through <stage>` to stop after a stage.

### Render a layer

```sh
tethys render --seed 42 --k 0,0 --stage relief --layer height --out renders/
# renders/s42_k0_0_relief_height.png   heat map with legend, scale and hillshade
# renders/s42_k0_0_relief_height.json  layer, units, range, colour map, seed, k,
#                                      parameter hash, engine version
```

Options include `--cmap viridis|vik|categorical`, `--min`/`--max`, `--log` and
`--no-hillshade`.

### Check determinism

```sh
tethys check-determinism --seed 42
```

Generates the 3×3 grid of continents around (0,0) in several shuffled orders
plus a fresh-process rerun, and reports any file whose hash differs.

### List every layer

```sh
tethys layers --out docs-out/   # writes docs-out/layers.json
```

### Tune parameters

Every generating command takes overrides:

```sh
tethys generate --seed 42 --k 0,0 --params my-world.json   # {"section": {"field": value}}
tethys generate --seed 42 --k 0,0 --set relief.noise_amplitude_m=0
# uplift 1251d89055b46856  24 ms cached
# relief 8dfc59a7a34a5093  27 ms computed     only the changed stage reruns
```

`--set` is repeatable and applies after `--params`. With the noise amplitude at
zero the mountain ranges are still there, because they come from uplift, not
noise. Continent sizes below 4096
blocks need `world.experimental_small_sizes=true`.

## The viewer

People inspect continents in a native desktop app; agents read the same views
as JSON from `tethys serve`. Both use the engine and render core the CLI uses.

### Native viewer

Run from the repository root (the cache is shared with the CLI):

```sh
cargo run --release -p tethys-viewer -- --seed 42 --k 0,0
# or, after cargo build --release:
target/release/tethys-viewer --seed 42 --k 0,0
```

| Flag | Default | Meaning |
|---|---|---|
| `--seed` | `1` | World seed (decimal u64) |
| `--k` | `0,0` | Continent grid cell as X,Z, e.g. `0,0` or `-1,2` |
| `--cache` | `tethys-cache` | Map-file cache root, shared with `tethys generate` and `tethys serve` |
| `--agent-port` | `8787` | Port of the `tethys serve` that copied agent URLs point at (the viewer opens no socket) |

In the window you can:

- Step through the stages and layers with Previous/Next, or the `[` `]` keys
  (stages) and `,` `.` keys (layers).
- Pan by dragging; zoom with the wheel or a trackpad pinch.
- Turn any scalar layer into a heat map: colour map, range, log scale and
  hillshade, with a legend.
- Click a cell to see its values at every stage.
- Edit any world or stage parameter and press Regenerate.
- Copy the view as an agent URL or as the equivalent `tethys render` command.

### Agent interface

```sh
tethys serve              # http://127.0.0.1:8787
tethys serve --port 0     # pick a free port (printed on start)
```

`tethys serve` is the viewer's machine-readable twin:

- `/` answers the JSON twin of a view (seed, k, stage, layer, render options
  and parameters in the query string); `/cell` answers one cell's values at
  every stage as JSON.
- `/map.png` and `/legend.png` answer the PNG map and legend, or their JSON
  sidecar when requested with `Accept: application/json`.

The server binds to `127.0.0.1` only and refuses cross-site requests.

## Roadmap

<p align="center">
  <img src="docs/assets/roadmap.svg" alt="Roadmap: phase 1 built, phase 1.1 next, phases 2 to 6 planned" width="100%">
</p>

The first milestone, **v1.0 POC**, is a real first slice of Tethys: one
~8k-block continent simulated whole, inspected stage by stage, verified by
counted checks, and built in game. It succeeds when a glaciated fjord coast and
a river delta both emerge on survey-chosen seeds with zero leaking rivers.

**Full roadmap, with what each phase must prove: [docs/ROADMAP.md](docs/ROADMAP.md)**

## How AI is used

Tethys is a one-person project built with heavy help from AI coding assistants
(mainly Anthropic's Claude, plus OpenAI's Codex). You should know this before
you use it.

**What AI did:**

- Wrote most of the Rust code, the tests and the documentation, from the
  developer's direction.
- Took part in design discussions, research summaries and the phase plans
  under `.planning/`.
- **Generated the artwork.** The banner and the logo are AI-generated images.

**What the developer did:**

- Set the vision, made the design decisions, and reviewed and accepted the work.
- Judged the results by eye in the viewer.

**What the project does to catch mistakes:** deterministic output, counted
checks (such as zero leaking rivers), a determinism test across generation
orders, automated code review, and a human sign-off at the end of each phase.
These reduce the risk. They do not remove it.

**What this means for you as a player:**

- AI-written code can contain mistakes that look correct. Expect bugs beyond
  the usual pre-alpha ones.
- **Back up any world before you use Tethys with it,** and try it in a test
  world or a copy of your modpack first.
- Do not run it on a server or world you cannot afford to lose.
- If something looks wrong in game or in the viewer, report it. Bug reports
  help most.

## Compatibility

Tethys targets **Minecraft Java 1.21.1 on NeoForge (Java 21)** and is
developed against the *F&F Terra* modpack, where it replaces FreeTerraForged in
the overworld.

- **Structure mods:** carvers, features, structures and lighting stay vanilla,
  so structure mods keep working.
- **Biome mods:** biomes come from Tethys climate fed into Minecraft's
  multi-noise biome source. Whether TerraBlender packs such as Regions
  Unexplored work without per-biome mapping is the phase-2 spike.
- **Servers:** the native engine is needed only where the world is generated.
  Clients joining a dedicated server need no native library (*planned*).
- **Native packaging:** one jar carrying natives for {macOS, Linux, Windows} ×
  {x86_64, aarch64}, extracted and loaded at startup, with Rust panics turned
  into Java exceptions (*planned*).

## Repository layout

```text
tethys-engine/   Rust library: continent grid, stage pipeline, map files, determinism
tethys-render/   Shared render core: heat maps, legend tables, catalogue, cell reader, view URLs
tethys-cli/      `tethys` binary: generate, render, layers, serve (agent JSON twin), check-determinism
tethys-viewer/   `tethys-viewer` binary: native egui/eframe viewer
docs/ROADMAP.md  Public roadmap: phases, done-when criteria, beyond the POC
docs/vision/     The full Tethys vision (v0.1)
docs/brainstorm/ Origin and engine/POC decisions
docs/research/   Survey of existing Rust world engines, crates and datasets
.planning/       Project, requirements, working roadmap and per-phase plans
.claude/skills/  Project skills for Claude Code (visual-explainer, MIT)
THIRD_PARTY.md   Every embedded third-party asset, with source, licence and sha256
```

## Acknowledgements

Tethys stands on other people's work. No code is copied from the projects
below unless it is listed in [THIRD_PARTY.md](THIRD_PARTY.md).

**Research:**

- Braun & Willett (2013), implicit stream-power erosion (the FastScape approach).
- Barnes et al. (2014) and Cordonnier et al. (2016, 2019), priority-flood
  drainage and large-scale terrain with lakes.

**Inspiration and prior art:**

- Portolan, for showing what whole-continent generation can feel like.
- TerraForged and FreeTerraForged. Working on a FreeTerraForged fork showed the
  limits of per-column noise and started this project.
- Sable, whose way of shipping Rust natives inside a mod jar Tethys follows.
- vnovak404/worldgen, a Rust world engine read as a reference for its viewer
  and grid conventions.
- [Undiscovered Worlds Classic](https://github.com/JonathanCRH/Undiscovered_Worlds_Classic)
  by Jonathan Hill (with contributions from Frank Gennari), a procedural world
  and map creator that simulates geography at global and regional scales. It is
  a reference for ideas only: it is GPL-3.0, so no code from it is used in
  Tethys.

**Data and tools:**

- Colour maps: viridis (CC0) and Fabio Crameri's Scientific colour maps (MIT).
  See [THIRD_PARTY.md](THIRD_PARTY.md).
- [visual-explainer](https://github.com/nicobailon/visual-explainer) by Nico
  Bailon (MIT), the Claude Code skill used for the project's diagrams.
- The Rust crates in `Cargo.lock`, each under its own licence.

### Missing a credit?

Tethys is built by one person with AI assistance, and AI tools can reproduce
ideas or code without saying where they came from. If you see your work, or
anyone else's, in Tethys without credit, please
[open an issue](https://github.com/MuiGoku123432/Tethys/issues). I will add
the credit, and remove or rewrite the material if its licence requires it.

## Licence

**All Rights Reserved.** See [LICENSE](LICENSE). The licence may become more
open later. Third-party material keeps its own licence (see
[THIRD_PARTY.md](THIRD_PARTY.md)).

<p align="center">
  <img src="docs/assets/tethys-logo.png" alt="Tethys logo" width="420">
</p>
