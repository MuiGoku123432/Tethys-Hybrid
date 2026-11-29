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
> work today, and a first NeoForge mod builds terrain from the Rust column
> function up to y 1024. Water bodies beyond the sea, rock strata, climate
> biomes and caves are later phases of the [roadmap](#roadmap). Everything
> below marked *planned* is designed but not built.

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
| **Tectonic mountain belts.** A kinematic plate history (collisions, arcs, rifts, strike-slip, accreted terranes) sets crust thickness and structure; belts curve, taper and branch, and ranges follow the crust, not noise. | Built: engine |
| **Every stage inspectable.** Each stage writes its own versioned map file, viewable as a heat map with legend, scale and per-cell values. | Built: engine + viewer |
| **Built for AI co-working.** Every image has a JSON sidecar, every view has an agent URL with a JSON twin, and `layers.json` documents every layer. | Built: engine + viewer |
| **Rivers and lakes that are correct by construction.** Lake-aware drainage and implicit stream-power erosion, with zero leaking rivers as a counted check. | Planned: phase 3 |
| **Real rock strata.** Hard bands stand as ridges and headlands, soft rock wears into valleys, and cliffs show their layers in game. | Planned: phases 3, 5 |
| **Simulated climate.** Wet windward coasts, rain-shadow steppes and green river corridors, mapped onto Minecraft's own climate parameters. | Planned: phase 4 |
| **Glaciers and sea-level change.** U-valleys, hanging valleys, fjords, skerries, rias and estuaries emerge from processes. | Planned: phase 4 |
| **Terrain to y 1024.** Huge ranges well above vanilla's 320, built from the same Rust column function the viewer shows. | Built: mod (first terrain) |
| **Blocky 3D view.** Fly over exactly what Minecraft will build, before you ever launch the game. | Planned: phase 6 |

**No scene is hand-authored.** Nothing in the code knows what a "fjord" or a
"delta" is. Landscapes emerge from a few processes, a seed and a climate band,
and good seeds are found by surveying many, never by special-casing one.

## How it works

<p align="center">
  <img src="docs/assets/architecture.svg" alt="Tethys architecture: a seed places a continent; the Rust engine runs crust, uplift and relief (built) then drainage, erosion and climate (planned); each stage writes a versioned map file; the CLI and viewer read the cache; a planned column function feeds the NeoForge mod through one JNI call per chunk" width="100%">
</p>

**Implemented stages today** run as `tectonics -> crust -> uplift -> relief ->
erosion_preview`. The later stages are on the roadmap.

- `tectonics` moves rigid plates over a few hundred million years on a coarse
  grid and turns each setting (collision, arc, rift, strike-slip, accreted
  terrane) into crust type, thickness, age and structure by rules, then writes
  the result at full resolution.
- `crust` turns that crust into elevation: isostasy and flexure on land,
  seafloor age, trenches, shelf and slope at sea, a fade to plain abyssal depth
  near the domain edge, and the cause of any enclosed low ground.
- `uplift` gives the present-day rock uplift rate in m/Myr, the erodibility
  that Phase 3 erosion will use, and the structural grain, with fold trains
  along each belt.
- `relief` is crust elevation plus detail noise. Ranges stand as smooth
  highlands on thick crust; fold ridges show in the uplift rate and the preview.
- `erosion_preview` is a labelled analytical stream-power preview of how the
  ranges will look once eroded. No other stage reads it, and it is not the
  Phase 3 erosion.

Layers by stage (`tethys layers` lists every one with units and meaning):

| Stage | Layers |
|---|---|
| `tectonics` | `crust_type`, `thickness`, `crust_age`, `plate_id`, `boundary_type`, `closing_rate`, `shear_rate`, `event_id`, `orogeny_type`, `orogeny_age`, `plate_edge_dist`, `trench_depth`, `fold_dir`, `strain` |
| `crust` | `elevation`, `low_cause` (0 none, 1 thin crust, 2 foreland basin, 3 rift) |
| `uplift` | `uplift_rate` (m/Myr), `erodibility`, `fabric` |
| `relief` | `height` |
| `erosion_preview` | `preview_height` (preview only) |

The default horizontal scale is 50 m per block (`world.metres_per_block`, 400 m
cells of 8 blocks); it is a setting.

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

### Build and run the mod

The mod is a NeoForge 1.21.1 project in `tethys-mod/` (Java 21, Gradle wrapper
included). It calls the Rust engine through a small JNI native, one call per
chunk. Building the natives needs Docker; running the mod from source on your
own machine does not.

**Build the six natives (Docker).** One pinned image cross-builds the native
for {Linux, macOS, Windows} x {x86_64, aarch64} and packs them into one
LZ4-framed zip:

```sh
docker build --platform linux/arm64 -f tethys-mod/docker/Dockerfile.natives -t tethys-natives:local tethys-mod/docker
docker run --rm --platform linux/arm64 -v "$PWD":/io -w /io tethys-natives:local bash tethys-mod/docker/build-natives.sh
```

The output is `target/natives/tethys_natives.zip.l4z` (with `SHA256SUMS`).
`--platform linux/amd64` works too; the toolchain pins are in
[DEC-P2-02](.planning/PROJECT.md).

**Build the mod jar.**

```sh
./tethys-mod/gradlew -p tethys-mod build
```

The jar carries `natives/tethys/tethys_natives.zip.l4z`. At startup, on a
generating side only, the matching native is extracted to
`<game dir>/.tethys/natives/<hash>/` and loaded.

**Run from source.**

```sh
./tethys-mod/gradlew -p tethys-mod runClient    # singleplayer client
./tethys-mod/gradlew -p tethys-mod runServer    # dedicated server
./tethys-mod/gradlew -p tethys-mod runProbeServer   # headless world check, ends with verdict=PASS
```

Dev runs build the host `tethys-jni` library with cargo and load it through the
`tethys.native.path` system property. Add `-Ptethys.nativeFromArchive=true` to
load the native from the Docker-built archive instead, exactly as the shipped
jar does. `runProbeServer` writes `tethys-mod/run/probe/tethys-probe.txt`; you
must accept the Minecraft EULA locally.

**Play a Tethys world.** In Create New World choose World Type **Tethys**. On a
dedicated server set `level-type=tethys\:tethys` in `server.properties`. The
world save gets a `tethys/` directory with the continent cache and `world.pin`
(engine version, seed and parameters; the native refuses a mismatch instead of
silently re-simulating). Carvers are off in this phase, so there are no caves.

Clients joining a dedicated server need no native library: the engine is bound
only on the generating side.

### Generate your first continent

```sh
# Simulate the continent in grid cell (0,0) for seed 42.
tethys generate --seed 42 --k 0,0
# tectonics       2345ebe21f33d273  1309 ms computed
# crust           d7eebe268ee253e5   200 ms computed
# uplift          f7786a989dfb0eb6   303 ms computed
# relief          18a2ef35f4f3eb25   122 ms computed
# erosion_preview 68c2cf9193146e8d  1482 ms computed
```

Stage outputs land in `tethys-cache/42/k0_0/`. A rerun reuses the cache; pass
`--no-cache` to recompute, or `--through <stage>` to stop after a stage.

Map files are large: a 16k-block continent takes about 277 MB per generate
(tectonics 172 MB, uplift 50, crust 21, relief 17, erosion preview 17); a
6k-block continent takes about 34 MB. Files from earlier Tethys versions are
never read again (each stage's code version is part of its cache key), so an
old `tethys-cache/` can be deleted.

### Render a layer

```sh
tethys render --seed 42 --k 0,0 --stage relief --layer height --out renders/
# renders/s42_k0_0_relief_height.png   heat map with legend, scale and hillshade
# renders/s42_k0_0_relief_height.json  layer, units, range, colour map, seed, k,
#                                      parameter hash, engine version
```

Options include `--cmap viridis|vik|categorical|cyclic`, `--min`/`--max`,
`--log` and `--no-hillshade`. `tectonics/fold_dir` renders with a cyclic map by
default, and the erosion preview is hillshaded from its own heights.

### Run the counted checks

```sh
tethys report --seed 42                      # continent 0,0, determinism with 2 orders
tethys report --seed 42 --k 0,0 --k 1,0 --orders 0 --out target/report
```

`tethys report` generates each continent under `--out` (default
`target/report`) and prints one `PASS` or `FAIL` line per check, then the
plate-history event table:

- `coast_step`: the largest height step between neighbouring cells within 3
  cells of the coast stays under the coastal-step limit (no coastal cliffs).
- `enclosed_water`: every enclosed patch below sea level has a cause in
  `crust/low_cause` (rift, foreland basin or thin crust).
- `belts_traced`: every mountain belt traces back to a logged plate-history
  event. It also fails when the event log saturated (more than 255
  plate-history episodes), since an event id could then name the wrong
  episode.
- `criterion5`: with zero noise, height equals crust elevation; high ground
  stands on thickened crust; changing plate speed moves the cells at or above
  1000 m; changing fold wavelength moves the fast-uplift cells (`uplift_rate`
  at or above 200 m/Myr).
- `determinism`: the continent is generated in shuffled visit orders and the
  files compared. `--orders 0` skips it, which is much faster.

The command exits non-zero if any check fails, and ends with `checks failed: N`.
`--params` and `--set` take the same overrides as `generate`.

### Check determinism

```sh
tethys check-determinism --seed 42
```

Generates the 3×3 grid of continents around (0,0) in several shuffled orders
plus a fresh-process rerun, and reports any file whose hash differs.

To compare generated trees across machines, hash a directory yourself:

```sh
tethys manifest --dir out/   # prints "<blake3>  <path>" for every file, sorted
```

CI runs a fixed generation set (seeds 1-4 at 4096 and 8192 blocks, plus a
negative-cell continent) on six native runners (Linux, Windows and macOS, each
x86_64 and aarch64), writes one `tethys manifest` per runner and fails if any
manifest differs from the others. A second CI job builds the natives archive
in Docker and runs the native tests from the extracted library on all six
platforms.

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

The default viewer opens the finite world. Run `cargo run --release -p tethys-viewer -- --seed 42`,
zoom the map to a range or valley, then choose **3D relief**. Drag to orbit and scroll to zoom.
The vertical scale is adjustable. At 1×, horizontal and vertical distances use the same units.
Select **Map** to pick another area or **3D relief** again to refresh a snapshot as regions finish.

To compare generator outputs without starting world generation, open one or two saved height tiles:

```sh
cargo run --release -p tethys-viewer -- --terrain baseline.tmap --compare candidate.tmap
```

Both tiles use the same camera, elevation colours and physical scale. A separate Rust
generator can use `tethys_engine::mapfile::write` to export a single row-major
`f32` layer named `height` in metres. For comparison, match the seed, origin in blocks,
grid dimensions, tile coordinates and metres per cell. Engine and stage versions may differ.
The 2D elevation layers use green lowlands and orange to red mountains. In 3D,
blue seas give way to green lowlands, tan uplands, grey rock and snow-white peaks.
Each 3D snapshot samples up to
1,025 × 1,025 points for colour and hillshade and 385 × 385 for the terrain mesh.
Zoom into a region on the 2D map before opening 3D to inspect it at finer spacing.

To open the per-tile developer viewer, run from the repository root:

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
- Draw a cross-section: Shift+drag across the map, or tick the cross-section
  tool and drag. Right or middle drag pans while the tool is on. The section
  panel at the bottom plots `relief/height` along the line.
- Set "vertical m/block" (default 7, D-18) for the section's vertical
  exaggeration. It changes the display only, never the engine or the cache.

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
developed against the *F&F Terra* modpack. It adds a **world preset** (World
Type "Tethys") next to the default one; it does not replace
`minecraft:overworld`, so the default world type keeps working and a Tethys
world is an explicit choice.

- **Structure mods:** carvers, features, structures and lighting stay vanilla,
  so structure mods keep working.
- **Biome mods:** biomes come from a Tethys climate sampler fed into
  Minecraft's standard multi-noise biome source, with no per-biome table. In
  the phase-2 spike a pack with TerraBlender, Lithostitched and Regions
  Unexplored produced Regions Unexplored biomes this way (98 biomes against
  48 with no biome mods); the spike climate is a stand-in until phase 4 and
  mods that register their own TerraBlender regions were not tried
  ([DEC-P2-03](.planning/PROJECT.md)).
- **Servers:** the native engine is needed only where the world is generated.
  A dedicated server with `level-type=tethys\:tethys` generates the world
  from the extracted native and passes its headless probe. Clients joining
  are not meant to need a native library (the engine binds only on the
  generating side); the in-game join check is recorded in
  [DEC-P2-04](.planning/PROJECT.md).
- **Native packaging:** one jar carrying natives for {macOS, Linux, Windows} x
  {x86_64, aarch64}, extracted and loaded at startup, with Rust panics turned
  into Java exceptions. Built by a pinned Docker toolchain and self-tested on
  all six platforms in CI ([DEC-P2-02](.planning/PROJECT.md)).

## Repository layout

```text
tethys-engine/   Rust library: continent grid, stage pipeline, map files, determinism
tethys-render/   Shared render core: heat maps, legend tables, catalogue, cell reader, view URLs
tethys-cli/      `tethys` binary: generate, render, report, layers, serve (agent JSON twin), check-determinism
tethys-viewer/   `tethys-viewer` binary: native egui/eframe viewer
tethys-jni/      JNI cdylib: the engine handle behind one call per chunk, Rust panics as typed Java exceptions
tethys-mod/      NeoForge 1.21.1 mod (Gradle), the chunk generator and datapack, Docker natives build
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
