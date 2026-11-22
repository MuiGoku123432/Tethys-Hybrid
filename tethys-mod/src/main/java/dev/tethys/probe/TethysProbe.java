package dev.tethys.probe;

import dev.tethys.TethysChunkGenerator;
import dev.tethys.nativebridge.TethysWorld;
import java.io.IOException;
import java.nio.charset.StandardCharsets;
import java.nio.file.Files;
import java.nio.file.Path;
import java.util.ArrayList;
import java.util.List;
import net.minecraft.core.BlockPos;
import net.minecraft.core.registries.BuiltInRegistries;
import net.minecraft.core.registries.Registries;
import net.minecraft.server.MinecraftServer;
import net.minecraft.server.level.ServerLevel;
import net.minecraft.world.level.ChunkPos;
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
    private static final int RANGE_ABOVE_VANILLA = 400;
    private static final int BUILD_TOP = 1024;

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

        // Chunk (0, 0) lies outside every continent: open ocean.
        LevelChunk origin = level.getChunk(0, 0);
        expect("ocean_y63", idAt(origin, 8, 63, 8), "minecraft:water");
        expect("ocean_y64", idAt(origin, 8, 64, 8), "minecraft:air");
        expect("ocean_y-63", idAt(origin, 8, -63, 8), "minecraft:gravel");
        expect("ocean_y-64", idAt(origin, 8, -64, 8), "minecraft:bedrock");

        TethysWorld.Spawn spawn = tethys.world().findSpawn();
        record("spawn_found", spawn.x() + "," + spawn.y() + "," + spawn.z(), true);
        LevelChunk land = level.getChunk(spawn.x() >> 4, spawn.z() >> 4);
        expect("land_surface", idAt(land, spawn.x(), spawn.y() - 1, spawn.z()), "minecraft:grass_block");
        // Vanilla features may lay a snow layer on a high peak; the player still walks through it.
        BlockPos above = new BlockPos(spawn.x(), spawn.y(), spawn.z());
        record("land_above", idAt(land, above.getX(), above.getY(), above.getZ()),
                land.getBlockState(above).getCollisionShape(level, above).isEmpty());

        checkSpawnAndHeights(level, tethys);

        int max = 0;
        var randomState = level.getChunkSource().randomState();
        for (int gx = -GRID_HALF; gx <= GRID_HALF; gx++) {
            for (int gz = -GRID_HALF; gz <= GRID_HALF; gz++) {
                int height = tethys.getBaseHeight(spawn.x() + gx * GRID_SPACING, spawn.z() + gz * GRID_SPACING,
                        Heightmap.Types.WORLD_SURFACE_WG, level, randomState);
                max = Math.max(max, height);
            }
        }
        record("max_surface_y", Integer.toString(max), max > RANGE_ABOVE_VANILLA && max <= BUILD_TOP);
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
