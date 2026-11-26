package dev.tethys.nativebridge;

import static org.junit.jupiter.api.Assertions.assertArrayEquals;
import static org.junit.jupiter.api.Assertions.assertEquals;
import static org.junit.jupiter.api.Assertions.assertFalse;
import static org.junit.jupiter.api.Assertions.assertThrows;
import static org.junit.jupiter.api.Assertions.assertTrue;

import java.io.IOException;
import java.io.UncheckedIOException;
import java.nio.file.Files;
import java.nio.file.Path;
import java.util.Comparator;
import java.util.stream.Stream;
import org.junit.jupiter.api.BeforeAll;
import org.junit.jupiter.api.Test;

/** COL-02 and PKG-02 end-to-end tests of the world engine handle against the real native. */
class TethysWorldTest {
    private static final String SMALL_WORLD = "{\"world\":{\"size_min_blocks\":8192,\"size_max_blocks\":8192}}";
    private static final TethysWorld.Settings SETTINGS = new TethysWorld.Settings(7.0, 64, -64, 1023);
    private static final Path GAME_DIR = Path.of("build/test-gamedir");

    @BeforeAll
    static void loadNative() {
        NativeLibrary.ensureLoaded(GAME_DIR);
    }

    /** Warm across runs: the continent simulates once and later runs read the map-file cache. */
    private static TethysWorld sharedWorld() {
        return new TethysWorld(GAME_DIR, 1, Path.of("build/test-cache/shared"), SMALL_WORLD, SETTINGS);
    }

    @Test
    void oceanChunkOutsideEveryContinent() {
        try (TethysWorld world = sharedWorld()) {
            int[] surface = new int[TethysWorld.CHUNK_COLUMNS];
            int[] water = new int[TethysWorld.CHUNK_COLUMNS];
            byte[] material = new byte[TethysWorld.CHUNK_COLUMNS];
            world.fillChunk(0, 0, surface, water, material);
            for (int i = 0; i < TethysWorld.CHUNK_COLUMNS; i++) {
                assertEquals(-63, surface[i], "surfaceY " + i);
                assertEquals(63, water[i], "waterY " + i);
                assertEquals(TethysWorld.GRAVEL, material[i], "material " + i);
            }
        }
    }

    @Test
    void spawnChunkIsLand() {
        try (TethysWorld world = sharedWorld()) {
            TethysWorld.Spawn spawn = world.findSpawn();
            int[] surface = new int[TethysWorld.CHUNK_COLUMNS];
            int[] water = new int[TethysWorld.CHUNK_COLUMNS];
            byte[] material = new byte[TethysWorld.CHUNK_COLUMNS];
            world.fillChunk(spawn.x() >> 4, spawn.z() >> 4, surface, water, material);

            int index = (spawn.z() & 15) * 16 + (spawn.x() & 15);
            assertEquals(spawn.y() - 1, surface[index]);
            assertEquals(surface[index], water[index]);
            assertEquals(TethysWorld.SOIL, material[index]);
            for (int i = 0; i < TethysWorld.CHUNK_COLUMNS; i++) {
                assertTrue(surface[i] >= -63 && surface[i] <= 1023, "surfaceY " + i + " = " + surface[i]);
            }
        }
    }

    /** A world over an empty cache directory, so the test sees a cold start. */
    private static TethysWorld coldWorld(String name, long seed) throws IOException {
        Path cache = Path.of("build/test-cache", name);
        if (Files.exists(cache)) {
            try (Stream<Path> paths = Files.walk(cache)) {
                paths.sorted(Comparator.reverseOrder()).forEach(path -> {
                    try {
                        Files.delete(path);
                    } catch (IOException e) {
                        throw new UncheckedIOException(e);
                    }
                });
            }
        }
        return new TethysWorld(GAME_DIR, seed, cache, SMALL_WORLD, SETTINGS);
    }

    private record Chunk(int[] surface, int[] water, byte[] material) {
        static Chunk fill(TethysWorld world, int cx, int cz) {
            Chunk chunk = new Chunk(new int[TethysWorld.CHUNK_COLUMNS], new int[TethysWorld.CHUNK_COLUMNS],
                    new byte[TethysWorld.CHUNK_COLUMNS]);
            world.fillChunk(cx, cz, chunk.surface, chunk.water, chunk.material);
            return chunk;
        }
    }

    @Test
    void columnAtMatchesFillChunk() {
        try (TethysWorld world = sharedWorld()) {
            TethysWorld.Spawn spawn = world.findSpawn();
            int cx = spawn.x() >> 4;
            int cz = spawn.z() >> 4;
            Chunk chunk = Chunk.fill(world, cx, cz);
            for (int lz = 0; lz < 16; lz++) {
                for (int lx = 0; lx < 16; lx++) {
                    TethysWorld.Column column = world.columnAt(cx * 16 + lx, cz * 16 + lz);
                    int i = lz * 16 + lx;
                    assertEquals(new TethysWorld.Column(chunk.surface[i], chunk.water[i], chunk.material[i]), column,
                            "column " + i);
                }
            }
        }
    }

    @Test
    void fillOrderDoesNotChangeResults() {
        Chunk firstA;
        Chunk firstB;
        int cx;
        int cz;
        try (TethysWorld world = sharedWorld()) {
            TethysWorld.Spawn spawn = world.findSpawn();
            cx = spawn.x() >> 4;
            cz = spawn.z() >> 4;
            firstA = Chunk.fill(world, cx, cz);
            firstB = Chunk.fill(world, cx + 1, cz);
        }
        try (TethysWorld fresh = sharedWorld()) {
            Chunk secondB = Chunk.fill(fresh, cx + 1, cz);
            Chunk secondA = Chunk.fill(fresh, cx, cz);
            assertArrayEquals(firstA.surface, secondA.surface);
            assertArrayEquals(firstA.water, secondA.water);
            assertArrayEquals(firstA.material, secondA.material);
            assertArrayEquals(firstB.surface, secondB.surface);
            assertArrayEquals(firstB.water, secondB.water);
            assertArrayEquals(firstB.material, secondB.material);
        }
    }

    @Test
    void oceanChunkDoesNotSimulate() throws IOException {
        try (TethysWorld world = coldWorld("ocean-cold", 1)) {
            Chunk.fill(world, 0, 0);
        }
        Path cache = Path.of("build/test-cache/ocean-cold");
        assertTrue(Files.isRegularFile(cache.resolve("world.pin")));
        assertFalse(Files.exists(cache.resolve("1")), "no continent was simulated");
    }

    @Test
    void wrongArrayLengthsAreRejected() {
        try (TethysWorld world = sharedWorld()) {
            world.columnAt(0, 0); // opens the engine
            long handle = world.handleForTest();
            int[] ok = new int[256];
            byte[] okBytes = new byte[256];
            for (int[][] arrays : new int[][][] {{new int[255], ok}, {ok, new int[257]}}) {
                TethysEngineException e = assertThrows(TethysEngineException.class,
                        () -> TethysNative.fillChunk(handle, 0, 0, arrays[0], arrays[1], okBytes));
                assertTrue(e.getMessage().contains("expected 256"), e.getMessage());
            }
            TethysEngineException e = assertThrows(TethysEngineException.class,
                    () -> TethysNative.fillChunk(handle, 0, 0, ok, ok, new byte[255]));
            assertTrue(e.getMessage().contains("material has length 255, expected 256"), e.getMessage());
            assertThrows(TethysEngineException.class, () -> TethysNative.columnAt(handle, 0, 0, new int[2]));
            assertThrows(TethysEngineException.class, () -> TethysNative.findSpawn(handle, new int[4]));
        }
    }

    @Test
    void nullArgumentsAreRejected() {
        TethysEngineException noDir = assertThrows(TethysEngineException.class,
                () -> TethysNative.create(1, null, "{}", 7.0, 64, -64, 1023));
        assertTrue(noDir.getMessage().contains("dir is null"), noDir.getMessage());

        TethysWorld noOverrides = new TethysWorld(GAME_DIR, 1, Path.of("build/test-cache/shared"), null, SETTINGS);
        TethysEngineException e = assertThrows(TethysEngineException.class, noOverrides::findSpawn);
        assertTrue(e.getMessage().contains("overridesJson is null"), e.getMessage());

        try (TethysWorld world = sharedWorld()) {
            world.columnAt(0, 0);
            long handle = world.handleForTest();
            assertThrows(TethysEngineException.class,
                    () -> TethysNative.fillChunk(handle, 0, 0, null, new int[256], new byte[256]));
            assertThrows(TethysEngineException.class, () -> TethysNative.columnAt(handle, 0, 0, null));
        }
        assertThrows(TethysEngineException.class,
                () -> TethysNative.fillChunk(0, 0, 0, new int[256], new int[256], new byte[256]));
    }

    @Test
    void negativeSeedIsCastToUnsignedOnce() throws IOException {
        try (TethysWorld world = coldWorld("negative-seed", -1)) {
            world.findSpawn();
        }
        assertTrue(Files.isDirectory(Path.of("build/test-cache/negative-seed/18446744073709551615/k0_0")));
    }

    @Test
    void closedWorldAndDestroyedHandleAreRejected() {
        TethysWorld world = sharedWorld();
        world.columnAt(0, 0);
        long handle = world.handleForTest();
        world.close();
        world.close(); // idempotent
        assertThrows(IllegalStateException.class, () -> world.columnAt(0, 0));
        assertThrows(IllegalStateException.class, world::findSpawn);
        TethysEngineException e = assertThrows(TethysEngineException.class,
                () -> TethysNative.fillChunk(handle, 0, 0, new int[256], new int[256], new byte[256]));
        assertTrue(e.getMessage().contains("unknown engine handle"), e.getMessage());
    }
}
