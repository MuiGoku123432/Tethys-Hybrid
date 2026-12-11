# Tethys roadmap

<p align="center">
  <img src="assets/roadmap.svg" alt="Tethys roadmap: phase 1 built, phase 1.1 next, phases 1.2 and 2 to 6 planned" width="100%">
</p>

This page is the public summary. The working plan, with requirement IDs and
per-phase plans, lives in [`.planning/ROADMAP.md`](../.planning/ROADMAP.md).

## Milestone v1.0: the POC

The POC is **the first real slice of Tethys, not a throwaway prototype.** The
map-file format, the stage contract, determinism, the continent grid, native
packaging and the rock-column structure are built for real from day one. What
may stay simple and be replaced later: the algorithm inside a stage, parameter
values, viewer polish and chunk-time surface detail.

**The POC is done when:**

- One continent of about 8k blocks is simulated whole.
- A **glaciated fjord coast** (Scene A) and a **river basin ending in a delta or
  estuary** (Scene C) appear on seeds found by survey. No code knows either
  scene by name, and no seed is cherry-picked.
- Both scenes can be inspected stage by stage: per-cell values, downhill trace,
  heat maps and the blocky 3D view.
- These counted checks pass:
  - 0 leaking rivers.
  - Every river ends at the sea or a lake, including terminal lakes in closed
    basins.
  - Files are byte-identical in any generation order on a 3×3 grid.
  - Time and peak memory are recorded at 4k, 8k and 16k blocks, with no pass
    threshold.
- A small NeoForge 1.21.1 world builds those scenes: terrain to y 1024, water,
  rock layers, and vanilla biomes chosen from simulated climate.

---

## Phase 1: Deterministic engine and first look (built)

**Goal:** generate a bounded, deterministic continent for any seed and grid
cell, and look at it stage by stage.

**Delivered:**

- `tethys generate` places a continent on a jittered grid and runs the stage
  pipeline: `crust` (shaped footprint with a fractal coast, plates, boundaries),
  `uplift` (seamless mountain belts) and `relief` (height in metres).
- Every stage writes its own versioned map file. Reruns restart from the cache,
  and only changed stages recompute.
- `tethys check-determinism` proves byte-identical output across shuffled
  orders on a 3×3 grid, plus a fresh-process rerun.
- `tethys render` writes a heat-map PNG with legend, scale and hillshade, plus a
  JSON sidecar. `tethys layers` documents every layer in `layers.json`.
- `tethys serve` is a local viewer with stage stepping, pan and zoom, heat-map
  controls, a cell inspector, and a JSON twin for every URL.
- Clippy bans non-deterministic APIs in the engine crate.

**Status:** all 9 plans executed; the end-of-phase look check is in progress.
The look check accepted the reshaped continent as a working base but found the
tectonics too simple to carry forward, so that work moves to Phase 1.2.

## Phase 1.1: Native desktop viewer (next)

**Goal:** a good-looking native Rust desktop application for people to inspect
continents in, built on the same render core and engine as the CLI.

**Will deliver:** stage and layer stepping, smooth pan and zoom, heat-map
controls with a legible legend, a cell inspector, and parameter overrides. The
HTTP server stays as the machine interface for agents.

## Phase 1.2: Tectonic continent base

**Goal:** a continental base that reads as a plausible continent before Phase 3
erodes it. Today's plates are random cells unrelated to the continent, mountain
belts are straight tubes of constant width with round ends, and stray ocean
pockets sit inside the land.

**Will deliver:** research into how plates and continents form and how
procedural generators model them, then a rebuilt `crust` and `uplift` stage.
The outline, plates and crust types relate to one another. Mountain belts curve,
taper and branch along margins and collision zones. Interior water is explained
(a rift basin or inland sea) or absent. Determinism, per-stage map files and
"ranges follow the uplift parameters" still hold. Fjords, bays and deltas still
come later, from glaciers, sea level and sediment in Phase 4.

## Phase 2: Native bridge and first chunks

**Goal:** a NeoForge 1.21.1 world generates Tethys terrain.

**Done when:**

- One mod jar carries natives for {macOS, Linux, Windows} × {x86_64, aarch64},
  built from a pinned Docker toolchain. Clients joining a dedicated server need
  no native library.
- The player walks over terrain built from the Rust column function through one
  batched JNI call per chunk. Ranges rise toward y 1024, and chunks outside
  every continent are ocean.
- A Rust panic becomes a Java exception, not a JVM crash.
- Map-file hashes match across all six targets in CI.
- The **TerraBlender spike** settles whether Regions Unexplored biomes come along
  with no per-biome mapping. The result is recorded either way.

## Phase 3: Rivers drain the continent

**Goal:** every river reaches the sea or a lake, lakes keep their outlets, and
rock hardness shapes erosion.

**Done when:**

- Lakes have a recorded level and outlet. Rivers branch from headwaters to the
  sea or a lake. Closed basins end in terminal lakes.
- `tethys report` shows 0 leaking rivers and a river and lake inventory, with
  any failure marked on the map.
- Hard rock bands stand as ridges and headlands.
- Click any cell to see its downhill trace. Change a parameter, rerun from that
  stage, and compare with a swipe and a difference map. `tethys diff` gives the
  same comparison to agents.
- Time and peak memory at 4k, 8k and 16k are recorded, and the speed target is
  set from those numbers.

## Phase 4: Climate and coasts; the scenes emerge

**Goal:** climate, glaciation, sea-level change and sediment turn drainage into
complete landscapes.

**Done when:**

- Wet windward coasts and dry rain shadows appear, with green river corridors
  across dry land.
- Cold, wet, mountainous coasts show U-valleys, hanging valleys, then fjords and
  skerries as the sea rises. Humid lowlands build deltas or estuaries from
  sediment.
- A seed survey renders many seeds side by side, and Scenes A and C are picked
  from it.
- Minecraft's six climate parameters exist as layers, and in game the biomes
  come from them, with river biomes along the simulated rivers.

## Phase 5: Block-scale world

**Goal:** what the engine simulated holds at block resolution in game.

**Done when:**

- Rivers are cut into the land, lakes sit at their own levels, and the sea is
  at sea level, with no vanilla aquifer water. A block-level check counts 0
  leaking river blocks.
- Narrow fjords, estuary channels and islets read correctly at 1:1.
- Cliffs and headlands show layered rock that follows the simulated strata.
- Vanilla-style caves still generate, but none sit within a set distance under
  any sea, lake or river bed.

## Phase 6: Blocky 3D view and POC sign-off

**Goal:** fly over exactly what Minecraft will build, and prove the POC end to
end.

**Done when:**

- A blocky 3D view works at continent, region and 1:1 block zoom, and its block
  zoom matches what the game builds.
- Agents can capture named 3D camera views headlessly.
- Chunky pregen is timed against vanilla and FreeTerraForged.
- Scenes A and C pass every counted check, the game builds them, and the
  developer judges whether they look like what was meant.

---

## Beyond the POC

These are directions, not commitments. Each one becomes scope only through an
explicit decision and a new milestone.

1. **Playable and compatible.** The full F&F Terra pack and structure mods,
   Distant Horizons and Voxy, background simulation near the player, build
   height above 1024.
2. **More landforms as new stages.** Plateaus and canyons, arid basin-and-range,
   tropical karst, dunes, volcanoes and volcanic archipelagos, reefs,
   periglacial landforms, open-ocean islands, geology-aware caves.
3. **Richer geography.** Fuller tectonic history, seasons, groundwater and
   wetlands, coastal shelves, and validation against real-world statistics such
   as hypsometry, Hack's law and coastline fractal dimension.
4. **Reach.** Far-terrain rendering, a compatibility API for other mods, an MCP
   server, Fabric, and Java's newer native interface (FFM) on newer stacks.
