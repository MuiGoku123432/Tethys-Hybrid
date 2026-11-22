package dev.tethys.nativebridge;

import static org.junit.jupiter.api.Assertions.assertEquals;
import static org.junit.jupiter.api.Assertions.assertTrue;

import java.nio.file.Path;
import org.junit.jupiter.api.BeforeAll;
import org.junit.jupiter.api.Test;

/** COL-02 and PKG-02 end-to-end tests of the world engine handle against the real native. */
class TethysWorldTest {
    private static final String SMALL_WORLD = "{\"world\":{\"size_min_blocks\":4096,\"size_max_blocks\":4096}}";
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
}
