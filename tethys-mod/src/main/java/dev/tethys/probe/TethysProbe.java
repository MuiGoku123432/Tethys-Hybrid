package dev.tethys.probe;

import dev.tethys.TethysChunkGenerator;
import dev.tethys.nativebridge.TethysWorld;
import java.io.IOException;
import java.nio.charset.StandardCharsets;
import java.nio.file.Files;
import java.nio.file.Path;
import java.util.ArrayList;
import java.util.List;
import java.util.Map;
import java.util.TreeMap;
import java.util.TreeSet;
import net.minecraft.core.BlockPos;
import net.minecraft.core.Holder;
import net.minecraft.core.registries.BuiltInRegistries;
import net.minecraft.core.registries.Registries;
import net.minecraft.server.MinecraftServer;
import net.minecraft.server.level.ServerLevel;
import net.minecraft.tags.BiomeTags;
import net.minecraft.world.level.ChunkPos;
import net.minecraft.world.level.biome.Biome;
import net.minecraft.world.level.biome.Climate;
import net.minecraft.world.level.block.Blocks;
import net.minecraft.world.level.chunk.LevelChunk;
import net.minecraft.world.level.chunk.ProtoChunk;
import net.minecraft.world.level.chunk.UpgradeData;
import net.minecraft.world.level.levelgen.blending.Blender;
import net.minecraft.world.level.levelgen.Heightmap;
import net.neoforged.neoforge.common.NeoForge;
import net.neoforged.neoforge.event.server.ServerStartedEvent;
import org.slf4j.Logger;
import org.slf4j.LoggerFactory;

/**
 * Dev-only headless check, enabled by {@code -Dtethys.probe.out=<file>}: on server start it samples
 * the generated overworld, writes {@code name=value} lines with {@code name.ok} flags and a final
 * {@code verdict=}, and halts the server when {@code tethys.probe.exit} is {@code true}.
 */
public final class TethysProbe {
    private static final Logger LOGGER = LoggerFactory.getLogger(TethysProbe.class);

    /** Grid of 129 x 129 columns at this spacing, in blocks. */
    private static final int GRID_SPACING = 64;
    private static final int GRID_HALF = 64;
    /** Block y of the highest water block over open ocean. */
    private static final int SEA_SURFACE_Y = 63;

    /** BIO-01 biome grid: columns per side and stride in quarts (4 quarts = 16 blocks), widenable by property. */
    private static final int BIOME_GRID = 256;
    private static final int BIOME_STRIDE_QUARTS = Integer.getInteger("tethys.probe.biomeStrideQuarts", 4);
    private static final String REGIONS_UNEXPLORED = "regions_unexplored";

    private final List<String> lines = new ArrayList<>();
    private final List<String> failures = new ArrayList<>();

    private TethysProbe() {}

    /** Hooks the probe into the server lifecycle. */
    public static void register() {
        NeoForge.EVENT_BUS.addListener((ServerStartedEvent event) -> new TethysProbe().run(event.getServer()));
    }

    private void run(MinecraftServer server) {
        try {
            check(server.overworld());
        } catch (RuntimeException | Error e) {
            LOGGER.error("Tethys probe crashed", e);
            record("probe.exception", e.toString(), false);
        }
        write();
        if (Boolean.getBoolean("tethys.probe.exit")) {
            server.halt(false);
        }
    }

    private void check(ServerLevel level) {
        var generator = level.getChunkSource().getGenerator();
        record("generator", generator.getClass().getName(), generator instanceof TethysChunkGenerator);
        if (!(generator instanceof TethysChunkGenerator tethys)) {
            return;
        }

        // The finite world starts at block (0, 0), the playable square's north-west corner, which lies
        // inside the border band. Chunk (-1, -1) is outside the square: open ocean, no simulation.
        LevelChunk origin = level.getChunk(-1, -1);
        expect("ocean_y63", idAt(origin, -8, 63, -8), "minecraft:water");
        expect("ocean_y64", idAt(origin, -8, 64, -8), "minecraft:air");
        expect("ocean_y-511", idAt(origin, -8, -511, -8), "minecraft:gravel");
        expect("ocean_y-512", idAt(origin, -8, -512, -8), "minecraft:bedrock");

        TethysWorld.Spawn spawn = tethys.world().findSpawn();
        record("spawn_found", spawn.x() + "," + spawn.y() + "," + spawn.z(), true);
        LevelChunk land = level.getChunk(spawn.x() >> 4, spawn.z() >> 4);
        expect("land_surface", idAt(land, spawn.x(), spawn.y() - 1, spawn.z()), "minecraft:grass_block");
        // Vanilla features may lay a snow layer on a high peak; the player still walks through it.
        BlockPos above = new BlockPos(spawn.x(), spawn.y(), spawn.z());
        record("land_above", idAt(land, above.getX(), above.getY(), above.getZ()),
                land.getBlockState(above).getCollisionShape(level, above).isEmpty());

        checkSpawnAndHeights(level, tethys);
        checkBiomes(level, tethys, spawn);

        int max = Integer.MIN_VALUE;
        var randomState = level.getChunkSource().randomState();
        for (int gx = -GRID_HALF; gx <= GRID_HALF; gx++) {
            for (int gz = -GRID_HALF; gz <= GRID_HALF; gz++) {
                int height = tethys.getBaseHeight(spawn.x() + gx * GRID_SPACING, spawn.z() + gz * GRID_SPACING,
                        Heightmap.Types.WORLD_SURFACE_WG, level, randomState);
                max = Math.max(max, height);
            }
        }
        // The level's own build height bounds the surface. Spawn sits on lowland of a 25 m/block world, so
        // the 100 km grid around it need not reach 1.7 km of relief: land above the sea surface is the check.
        int buildTop = level.getMaxBuildHeight() - 1;
        record("max_surface_y", Integer.toString(max), max > SEA_SURFACE_Y && max <= buildTop);
    }

    /**
     * BIO-01: the generated biome outside the playable square (block -8, -8) and at spawn, and the biomes the standard multi-noise
     * source picks from the spike sampler on a grid centred on spawn, counted per namespace.
     */
    private void checkBiomes(ServerLevel level, TethysChunkGenerator tethys, TethysWorld.Spawn spawn) {
        Holder<Biome> outside = level.getBiome(new BlockPos(-8, 63, -8));
        record("biome_ocean_outside", biomeId(outside), outside.is(BiomeTags.IS_OCEAN));
        Holder<Biome> atSpawn = level.getBiome(new BlockPos(spawn.x(), spawn.y(), spawn.z()));
        record("biome_spawn_land", biomeId(atSpawn), !atSpawn.is(BiomeTags.IS_OCEAN));

        // Which mod wrapped the biome source and whether the dimension type carries the TerraBlender tag.
        record("biome_source", tethys.getBiomeSource().getClass().getName(), true);
        record("dimension_type_tags",
                level.dimensionTypeRegistration().tags().map(tag -> tag.location().toString()).sorted().toList().toString(),
                true);

        Climate.Sampler sampler = tethys.spikeSampler();
        var source = tethys.getBiomeSource();
        int centreX = spawn.x() >> 2;
        int centreZ = spawn.z() >> 2;
        Map<String, Integer> namespaces = new TreeMap<>();
        TreeSet<String> ids = new TreeSet<>();
        int regionsUnexplored = 0;
        for (int gx = -BIOME_GRID / 2; gx < BIOME_GRID / 2; gx++) {
            for (int gz = -BIOME_GRID / 2; gz < BIOME_GRID / 2; gz++) {
                int qx = centreX + gx * BIOME_STRIDE_QUARTS;
                int qz = centreZ + gz * BIOME_STRIDE_QUARTS;
                int surface = tethys.world().columnAt(qx << 2, qz << 2).surfaceY();
                String id = biomeId(source.getNoiseBiome(qx, surface >> 2, qz, sampler));
                ids.add(id);
                String namespace = id.substring(0, id.indexOf(':'));
                namespaces.merge(namespace, 1, Integer::sum);
                if (namespace.equals(REGIONS_UNEXPLORED)) {
                    regionsUnexplored++;
                }
            }
        }
        record("biome_grid", BIOME_GRID + "x" + BIOME_GRID + " stride " + BIOME_STRIDE_QUARTS * 4 + " blocks", true);
        record("biome_count", Integer.toString(ids.size()), !ids.isEmpty());
        record("biome_namespaces", namespaces.toString().replaceAll("[{} ]", ""), !namespaces.isEmpty());
        record("regions_unexplored_count", Integer.toString(regionsUnexplored), true);
        record("biomes", String.join(",", ids), true);
    }

    private static String biomeId(Holder<Biome> biome) {
        return biome.unwrapKey().map(key -> key.location().toString()).orElse("unregistered:biome");
    }

    /** The shared spawn, the base column and the primed heightmaps all agree with {@code columnAt}. */
    private void checkSpawnAndHeights(ServerLevel level, TethysChunkGenerator tethys) {
        BlockPos spawn = level.getSharedSpawnPos();
        int x = spawn.getX();
        int z = spawn.getZ();
        TethysWorld.Column column = tethys.world().columnAt(x, z);
        LevelChunk chunk = level.getChunk(x >> 4, z >> 4);
        String below = idAt(chunk, x, spawn.getY() - 1, z);
        boolean free = chunk.getBlockState(spawn).getCollisionShape(level, spawn).isEmpty();
        record("spawn", x + "," + spawn.getY() + "," + z + " on " + below,
                below.equals("minecraft:grass_block") && free && spawn.getY() == column.surfaceY() + 1);

        var randomState = level.getChunkSource().randomState();
        var base = tethys.getBaseColumn(x, z, level, randomState);
        int oceanFloor = tethys.getBaseHeight(x, z, Heightmap.Types.OCEAN_FLOOR_WG, level, randomState);
        record("base_column",
                base.getBlock(column.surfaceY()).getBlock() + " then " + base.getBlock(column.surfaceY() + 1).getBlock()
                        + ", floor " + oceanFloor,
                base.getBlock(column.surfaceY()).is(Blocks.GRASS_BLOCK)
                        && base.getBlock(column.surfaceY() + 1).isAir()
                        && oceanFloor == column.surfaceY() + 1);

        // A fresh proto chunk shows the heightmaps the fill itself primes, before any priming from blocks.
        ProtoChunk proto = new ProtoChunk(new ChunkPos(x >> 4, z >> 4), UpgradeData.EMPTY, level,
                level.registryAccess().registryOrThrow(Registries.BIOME), null);
        tethys.fillFromNoise(Blender.empty(), randomState, level.structureManager(), proto).join();
        int surface = proto.getHeight(Heightmap.Types.WORLD_SURFACE_WG, x, z) + 1;
        int floor = proto.getHeight(Heightmap.Types.OCEAN_FLOOR_WG, x, z) + 1;
        record("heightmap", "surface " + surface + ", floor " + floor,
                surface == column.surfaceY() + 1 && floor == column.surfaceY() + 1);
    }

    private static String idAt(LevelChunk chunk, int x, int y, int z) {
        var state = chunk.getBlockState(new BlockPos(x, y, z));
        return BuiltInRegistries.BLOCK.getKey(state.getBlock()).toString();
    }

    private void expect(String name, String actual, String expected) {
        record(name, actual, actual.equals(expected));
    }

    private void record(String name, String value, boolean ok) {
        lines.add(name + "=" + value);
        lines.add(name + ".ok=" + ok);
        if (!ok) {
            failures.add(name);
        }
    }

    private void write() {
        List<String> out = new ArrayList<>(lines);
        if (failures.isEmpty()) {
            out.add("verdict=PASS");
        } else {
            out.add("verdict=FAIL");
            out.add("failures=" + String.join(",", failures));
        }
        Path file = Path.of(System.getProperty("tethys.probe.out"));
        try {
            Files.createDirectories(file.toAbsolutePath().getParent());
            Files.write(file, out, StandardCharsets.UTF_8);
        } catch (IOException e) {
            LOGGER.error("Tethys probe could not write {}", file, e);
        }
    }
}
