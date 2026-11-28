# Distant terrain

How far terrain gets from the finite world to the screen, with Distant Horizons (DH) and with Voxy.

The rule behind both routes: **a distant-terrain read never waits for a region build.** The finite world builds its detail regions in the background, nearest the players first. Real chunk generation (`fillChunk`, `columnAt`, `createBiomes`) waits for the regions a chunk reads, so a chunk is the same whenever it is generated. Distant terrain cannot afford that wait, so its reads take the built region where there is one and the broad pass (the coarse, whole-world heights) where there is not. The broad pass is what the region refines, so the terrain is right in outline and rougher in detail until the region exists.

The non-waiting entry points are `TethysWorld.fillChunkLod`, `TethysWorld.fillLodTile` and `TethysWorld.columnNow`. They never demand a region either, so a flood of distant requests cannot push the builder away from the players.

## Distant Horizons

The `tethys-dh` add-on mod feeds DH far terrain straight from the finite world, with no chunk generation behind it.

Build it against a local DH jar (compile-only, never committed):

```bash
cd tethys-mod
./gradlew dhModJar -Ptethys.dhJar=/path/to/DistantHorizons-3.3.3-1.21.1-fabric-neoforge.jar
```

This writes `build/libs/tethys-dh-<version>.jar`. Install it beside the Tethys jar and DH.

`-Dtethys.dh.mode` picks what it does:

| Mode | Behaviour |
|------|-----------|
| `hybrid` (default) | Terrain from the finite world first, then DH's own features pass (trees and other features, no structures) over it. |
| `terrain` | Terrain from the finite world only. |
| `off` | DH generates Tethys levels on its normal path. |

Tiles come from `fillChunkLod` and never wait. A tile whose region was not built when it was filled is partly broad-pass terrain. When DH's internals are present (`DhInternals.unavailableReason()` is null) such a tile is marked with `regenerateLeaf`, so DH asks for it again, nearest the player first and once DH is idle, and the repeat fill reads the built region. The log line `tiles asked for again after a broad-pass fill` counts them. On a DH build without those internals the tile stays on broad-pass terrain until DH regenerates it for another reason, and the mod logs a warning at startup.

The hybrid features pass runs real chunk generation, which does wait for regions. It runs only after DH has been quiet for a few seconds, so it does not take DH's workers while tiles are still being asked for.

## Voxy

Voxy has no generator API. On its own it shows only chunks that were generated and loaded, or imported (`/voxy import world`, `/voxy import distant_horizons`). Importing Tethys LODs through the DH import has not been tried; the research notes call it unverified (RESEARCH A9).

With the TethysVoxy add-on, Voxy can show terrain before any chunk exists. The add-on is a separate project at `~/repos/mine/JavaApps/TethysVoxy`, built for the F&F Voxy `local.6` fork, single player only. It samples the world through two entry points of this repository:

- `TethysWorld.fillLodTile` for the terrain of a Voxy tile, batched in one native call per tile. It never waits, so where a region is not built yet the tile holds broad-pass terrain. The add-on keeps that tile until its tile cache evicts it or real chunk data replaces it cell by cell.
- `TethysChunkGenerator.spikeSampler()` for biome tints. It reads `columnNow`, so it never waits either.

The add-on's fallback, used when `fillLodTile` is not found, calls `TethysWorld.columnAt` for every sample. That path is exact and may wait for a region.

## The API the add-on depends on

The add-on compiles and links against these. `TethysWorldTest` pins them, so changing one fails a test before it breaks the add-on's jar.

- `TethysChunkGenerator` is public, with a public `world()` that returns `TethysWorld`.
- `TethysWorld.columnAt(int x, int z)` returns `TethysWorld.Column(surfaceY, waterY, material)`, three `int` values.
- `public void TethysWorld.fillLodTile(int originX, int originZ, int lod, int[] planes)`, found with `MethodHandles.publicLookup().findVirtual(...)`. `planes` has 3,072 entries: three planes of 1,024 (32 x 32, row-major by z) holding surface y, water y and the material code. Sample (`i`, `j`) is the column at block (`originX + i * 2^lod + 2^lod / 2`, `originZ + j * 2^lod + 2^lod / 2`). `lod` is 0 to 4. A wrong array length or an `lod` outside 0 to 4 throws `TethysEngineException`.

## Rebuilding the add-on

This is a manual step in the add-on's own repository. Nothing in this repository builds or changes it.

1. The patch `patches/tethys-native-lod.patch` is no longer needed. `fillLodTile` is part of this repository's Tethys jar, so the add-on needs no patched Tethys.
2. In `~/repos/mine/JavaApps/TethysVoxy`, build against this repository's jar and the Voxy `local.6` jar:

   ```bash
   ./gradlew assemble \
     -PtethysJar=/path/to/this/repo/tethys-mod/build/libs/tethys-mod-<version>.jar \
     -PvoxyJar=/path/to/voxy-local.6.jar
   ```

3. Install the standard Tethys jar from this repository in the game instance, not `tethys-mod-0.1.0-lod-macos-arm64.jar`, and `build/libs/tethys-voxy-*.jar` beside it.
4. In `logs/latest.log` the add-on should report `batched JNI`. `stock JNI` means it did not find `fillLodTile` and is sampling one column at a time.

The add-on's README still describes the per-continent Tethys (it says a first visit to a new continent can run the simulation). That no longer applies: the world is finite and its regions build in the background.
