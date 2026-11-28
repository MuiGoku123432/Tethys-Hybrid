package dev.tethys.nativebridge;

import static org.junit.jupiter.api.Assertions.assertArrayEquals;
import static org.junit.jupiter.api.Assertions.assertEquals;
import static org.junit.jupiter.api.Assertions.assertSame;
import static org.junit.jupiter.api.Assertions.assertThrows;
import static org.junit.jupiter.api.Assertions.assertTrue;
import static org.junit.jupiter.api.Assumptions.assumeTrue;

import java.io.IOException;
import java.nio.file.Files;
import java.nio.file.Path;
import org.junit.jupiter.api.AfterAll;
import org.junit.jupiter.api.BeforeAll;
import org.junit.jupiter.api.Test;
import org.junit.jupiter.api.io.TempDir;

/**
 * COL-02, PKG-02 and FWG-01/03/04 tests of the world handle against the real native. Tests that need
 * no world always run. Tests on the finite world create one (minutes, several GB) and run only with
 * {@code -Ptethys.testWorld=true}, which sets the {@code tethys.test.world} system property.
 */
class TethysWorldTest {
    /** The default 196,608-block world cut to 98,304 playable blocks, so creation stays near two minutes. */
    private static final String FINITE_WORLD = "{\"world_map\":{\"world_width_blocks\":100000}}";
    private static final TethysWorld.Settings SETTINGS = new TethysWorld.Settings(5.0, 64, -512, 2031);
    private static final Path GAME_DIR = Path.of("build/test-gamedir");

    @TempDir
    static Path worldDir;

    private static TethysWorld finite;

    @BeforeAll
    static void loadNative() {
        NativeLibrary.ensureLoaded(GAME_DIR);
    }

    @AfterAll
    static void closeFiniteWorld() {
        if (finite != null) {
            finite.close();
        }
    }

    /** The class's one finite world, created by the first test that needs it. */
    private static synchronized TethysWorld finiteWorld() {
        assumeTrue(Boolean.getBoolean("tethys.test.world"), "finite-world tests need -Ptethys.testWorld=true");
        if (finite == null) {
            finite = new TethysWorld(GAME_DIR, 1, worldDir.resolve("tethys"), FINITE_WORLD, SETTINGS);
        }
        return finite;
    }

    private record Chunk(int[] surface, int[] water, byte[] material) {
        static Chunk fill(TethysWorld world, int cx, int cz) {
            Chunk chunk = new Chunk(new int[TethysWorld.CHUNK_COLUMNS], new int[TethysWorld.CHUNK_COLUMNS],
                    new byte[TethysWorld.CHUNK_COLUMNS]);
            world.fillChunk(cx, cz, chunk.surface, chunk.water, chunk.material);
            return chunk;
        }

        void assertSameAs(Chunk other) {
            assertArrayEquals(surface, other.surface);
            assertArrayEquals(water, other.water);
            assertArrayEquals(material, other.material);
        }
    }

    // ---- no world needed ----

    @Test
    void wrongArrayLengthsAreRejectedBeforeTheHandleIsLookedUp() {
        int[] ok = new int[256];
        byte[] okBytes = new byte[256];
        for (int[][] arrays : new int[][][] {{new int[255], ok}, {ok, new int[257]}}) {
            TethysEngineException e = assertThrows(TethysEngineException.class,
                    () -> TethysNative.fillChunk(0, 0, 0, arrays[0], arrays[1], okBytes));
            assertTrue(e.getMessage().contains("expected 256"), e.getMessage());
        }
        TethysEngineException e = assertThrows(TethysEngineException.class,
                () -> TethysNative.fillChunk(0, 0, 0, ok, ok, new byte[255]));
        assertTrue(e.getMessage().contains("material has length 255, expected 256"), e.getMessage());
        assertThrows(TethysEngineException.class, () -> TethysNative.columnAt(0, 0, 0, new int[2]));
        assertThrows(TethysEngineException.class, () -> TethysNative.findSpawn(0, new int[4]));
    }

    @Test
    void nullArgumentsAreRejected() {
        TethysEngineException noDir = assertThrows(TethysEngineException.class,
                () -> TethysNative.create(1, null, "{}", 5.0, 64, -512, 2031));
        assertTrue(noDir.getMessage().contains("dir is null"), noDir.getMessage());

        TethysWorld noOverrides = new TethysWorld(GAME_DIR, 1, worldDir.resolve("null-overrides"), null, SETTINGS);
        TethysEngineException e = assertThrows(TethysEngineException.class, noOverrides::findSpawn);
        assertTrue(e.getMessage().contains("overridesJson is null"), e.getMessage());

        assertThrows(TethysEngineException.class,
                () -> TethysNative.fillChunk(0, 0, 0, null, new int[256], new byte[256]));
        assertThrows(TethysEngineException.class, () -> TethysNative.columnAt(0, 0, 0, null));
    }

    @Test
    void unknownHandleIsRejected() {
        TethysEngineException e = assertThrows(TethysEngineException.class,
                () -> TethysNative.fillChunk(0, 0, 0, new int[256], new int[256], new byte[256]));
        assertTrue(e.getMessage().contains("unknown engine handle"), e.getMessage());
    }

    @Test
    void thePeakResidentMemoryOfTheProcessIsKnown() {
        assertTrue(TethysWorld.peakResidentBytes() > 0, "peak resident memory");
    }

    @Test
    void warmRejectsABadRadiusAndAnUnknownHandle() {
        TethysEngineException unknown = assertThrows(TethysEngineException.class,
                () -> TethysNative.warm(0, 100, 100, 512));
        assertTrue(unknown.getMessage().contains("unknown engine handle"), unknown.getMessage());
        TethysWorld unopened = new TethysWorld(GAME_DIR, 1, worldDir.resolve("never-warmed"), null, SETTINGS);
        assertTrue(!unopened.isOpen());
        assertThrows(TethysEngineException.class, () -> unopened.warm(0, 0, 512));
    }

    @Test
    void closedWorldIsRejected() {
        TethysWorld world = new TethysWorld(GAME_DIR, 1, worldDir.resolve("never-opened"), "{}", SETTINGS);
        world.close();
        world.close(); // idempotent
        assertThrows(IllegalStateException.class, () -> world.columnAt(0, 0));
        assertThrows(IllegalStateException.class, world::findSpawn);
    }

    @Test
    void aSaveMadeByThePerContinentVersionIsRefusedAsAnOldSave() throws IOException {
        Path cache = worldDir.resolve("old-pin");
        Files.createDirectories(cache);
        Path pin = cache.resolve("world.pin");
        String text = "tethys world pin v1\nengine 0.1.0\n";
        Files.writeString(pin, text);
        TethysWorld world = new TethysWorld(GAME_DIR, 1, cache, "{}", SETTINGS);
        TethysOldSaveException e = assertThrows(TethysOldSaveException.class, () -> world.columnAt(0, 0));
        assertTrue(e.getMessage().contains("world.pin"), e.getMessage());
        assertEquals(text, Files.readString(pin), "the old save's pin was touched");
        try (var files = Files.list(cache)) {
            assertEquals(1, files.count(), "the refusal wrote into the old save");
        }
    }

    @Test
    void aPinOfAnotherWorldIsAnEngineErrorNotAnOldSave() throws IOException {
        Path cache = worldDir.resolve("other-world-pin");
        Files.createDirectories(cache);
        String text = "tethys world pin v2\nengine 0.1.0\nschema 1\nseed 1\nworld_key " + "0".repeat(64) + "\n";
        Files.writeString(cache.resolve("world.pin"), text);
        TethysWorld world = new TethysWorld(GAME_DIR, 1, cache, "{}", SETTINGS);
        TethysEngineException e = assertThrows(TethysEngineException.class, () -> world.columnAt(0, 0));
        assertTrue(!(e instanceof TethysOldSaveException), "a v2 pin of another world is not an old save");
        assertTrue(e.getMessage().contains("world.pin"), e.getMessage());
        assertEquals(text, Files.readString(cache.resolve("world.pin")));
    }

    @Test
    void aFailedOpenIsRememberedAndNotRetried() throws IOException {
        Path cache = worldDir.resolve("failed-open");
        Files.createDirectories(cache);
        Files.writeString(cache.resolve("world.pin"), "tethys world pin v1\nengine 0.1.0\n");
        TethysWorld world = new TethysWorld(GAME_DIR, 1, cache, "{}", SETTINGS);
        assertTrue(!world.isOpen());
        TethysEngineException first = assertThrows(TethysEngineException.class, world::open);
        // Repair the pin: a retry would now succeed, so a rethrow proves native create is not called again.
        Files.delete(cache.resolve("world.pin"));
        assertSame(first, assertThrows(TethysEngineException.class, world::open));
        assertSame(first, assertThrows(TethysEngineException.class, () -> world.columnAt(0, 0)));
        assertSame(first, assertThrows(TethysEngineException.class, world::builderState));
        assertTrue(!world.isOpen());
        assertTrue(!Files.exists(cache.resolve("world.pin")), "the failed world was created anyway");
    }

    @Test
    void builderCallsRejectBadArgumentsAndUnknownHandles() {
        TethysEngineException nullFoci = assertThrows(TethysEngineException.class,
                () -> TethysNative.setFoci(0, null));
        assertTrue(nullFoci.getMessage().contains("xz"), nullFoci.getMessage());
        assertThrows(TethysEngineException.class, () -> TethysNative.setFoci(0, new int[3]));
        assertThrows(TethysEngineException.class, () -> TethysNative.setFoci(0, new int[2050]));
        assertThrows(TethysEngineException.class, () -> TethysNative.builderState(0, null));
        assertThrows(TethysEngineException.class, () -> TethysNative.builderState(0, new long[4]));
        TethysEngineException unknown = assertThrows(TethysEngineException.class,
                () -> TethysNative.builderState(0, new long[5]));
        assertTrue(unknown.getMessage().contains("unknown engine handle"), unknown.getMessage());
        TethysEngineException unknownFoci = assertThrows(TethysEngineException.class,
                () -> TethysNative.setFoci(0, new int[] {1, 2}));
        assertTrue(unknownFoci.getMessage().contains("unknown engine handle"), unknownFoci.getMessage());
    }

    // ---- the finite world ----

    @Test
    void theBuilderFollowsFociAndReportsItsState() {
        TethysWorld world = finiteWorld();
        // The spawn waits for the builder, so its regions are built and the builder's states exist.
        world.findSpawn();
        TethysWorld.BuilderState state = world.builderState();
        assertTrue(state.total() > 0, state.toString());
        assertTrue(state.done() >= 1, state.toString());
        assertEquals(state.total(), state.done() + state.failed() + state.queued(), state.toString());
        assertEquals(0, state.failed(), state.toString());
        world.setFoci(new int[] {1_000, 1_000, 90_000, 90_000, -5, 400_000});
        world.setFoci(new int[0]);
        assertThrows(TethysEngineException.class, () -> world.setFoci(new int[3]));
        TethysWorld.BuilderState later = world.builderState();
        assertEquals(state.total(), later.total());
        assertTrue(later.done() >= state.done(), later.toString());
    }

    @Test
    void chunkOutsideThePlayableSquareIsOpenOcean() {
        TethysWorld world = finiteWorld();
        Chunk chunk = Chunk.fill(world, -1, -1);
        for (int i = 0; i < TethysWorld.CHUNK_COLUMNS; i++) {
            assertEquals(-511, chunk.surface[i], "surfaceY " + i);
            assertEquals(63, chunk.water[i], "waterY " + i);
            assertEquals(TethysWorld.GRAVEL, chunk.material[i], "material " + i);
        }
    }

    @Test
    void spawnIsADrySoilColumn() {
        TethysWorld world = finiteWorld();
        TethysWorld.Spawn spawn = world.findSpawn();
        TethysWorld.Column column = world.columnAt(spawn.x(), spawn.z());
        assertEquals(column.surfaceY(), column.waterY());
        assertEquals(TethysWorld.SOIL, column.material());
        assertEquals(column.surfaceY() + 1, spawn.y());
    }

    @Test
    void warmBuildsTheSpawnRegionsAndRefusesARadiusOutsideTheWorld() {
        TethysWorld world = finiteWorld();
        TethysWorld.Spawn spawn = world.findSpawn();
        world.warm(spawn.x(), spawn.z(), 512);
        TethysWorld.BuilderState state = world.builderState();
        assertTrue(state.done() >= 1, state.toString());
        assertEquals(0, state.failed(), state.toString());
        TethysEngineException below = assertThrows(TethysEngineException.class,
                () -> world.warm(spawn.x(), spawn.z(), -1));
        assertTrue(below.getMessage().contains("radius"), below.getMessage());
        assertThrows(TethysEngineException.class, () -> world.warm(spawn.x(), spawn.z(), 98_305));
        assertTrue(!TethysProgress.snapshot().active(), "the spawn wait stayed on after warm");
    }

    @Test
    void columnAtMatchesFillChunkAroundSpawn() {
        TethysWorld world = finiteWorld();
        TethysWorld.Spawn spawn = world.findSpawn();
        int cx = spawn.x() >> 4;
        int cz = spawn.z() >> 4;
        for (int chunkX : new int[] {cx - 1, cx, cx + 1}) {
            Chunk chunk = Chunk.fill(world, chunkX, cz);
            for (int lz = 0; lz < 16; lz++) {
                for (int lx = 0; lx < 16; lx++) {
                    TethysWorld.Column column = world.columnAt(chunkX * 16 + lx, cz * 16 + lz);
                    int i = lz * 16 + lx;
                    assertEquals(new TethysWorld.Column(chunk.surface[i], chunk.water[i], chunk.material[i]), column,
                            "chunk " + chunkX + " column " + i);
                }
            }
        }
    }

    @Test
    void fillOrderDoesNotChangeResults() {
        TethysWorld world = finiteWorld();
        TethysWorld.Spawn spawn = world.findSpawn();
        int cx = spawn.x() >> 4;
        int cz = spawn.z() >> 4;
        Chunk firstA = Chunk.fill(world, cx, cz);
        Chunk firstB = Chunk.fill(world, cx + 1, cz);
        Chunk secondB = Chunk.fill(world, cx + 1, cz);
        Chunk secondA = Chunk.fill(world, cx, cz);
        firstA.assertSameAs(secondA);
        firstB.assertSameAs(secondB);
    }
}
