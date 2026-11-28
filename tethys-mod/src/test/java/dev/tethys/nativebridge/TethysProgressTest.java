package dev.tethys.nativebridge;

import static org.junit.jupiter.api.Assertions.assertEquals;
import static org.junit.jupiter.api.Assertions.assertFalse;
import static org.junit.jupiter.api.Assertions.assertNotNull;
import static org.junit.jupiter.api.Assertions.assertTrue;

import com.google.gson.JsonObject;
import com.google.gson.JsonParser;
import dev.tethys.nativebridge.TethysProgress.Snapshot;
import java.io.IOException;
import java.io.InputStream;
import java.io.InputStreamReader;
import java.nio.charset.StandardCharsets;
import org.junit.jupiter.api.Test;

/** The display rules of the loading-screen progress, with no native library. */
class TethysProgressTest {
    private static final Snapshot IDLE = new Snapshot(0, 0, false);

    private static long[] raw(long stage, long percent) {
        return new long[] {stage, percent, 1};
    }

    @Test
    void stageKeysNameTheCreationStages() {
        assertEquals("tethys.loading.stage.reading", TethysProgress.stageKey(1));
        assertEquals("tethys.loading.stage.tectonics", TethysProgress.stageKey(2));
        assertEquals("tethys.loading.stage.cut", TethysProgress.stageKey(3));
        assertEquals("tethys.loading.stage.broad", TethysProgress.stageKey(4));
        assertEquals("tethys.loading.stage.broad_files", TethysProgress.stageKey(5));
        assertEquals("tethys.loading.stage.history_files", TethysProgress.stageKey(6));
    }

    @Test
    void theSpawnStageHasItsOwnKey() {
        assertEquals("tethys.loading.spawn", TethysProgress.stageKey(7));
    }

    @Test
    void anUnknownStageShowsTheGenericLine() {
        assertEquals("tethys.loading.stage.unknown", TethysProgress.stageKey(0));
        assertEquals("tethys.loading.stage.unknown", TethysProgress.stageKey(99));
    }

    @Test
    void thePercentIsClampedToZeroAndOneHundred() {
        assertEquals(100, TethysProgress.next(IDLE, raw(2, 150)).percent());
        assertEquals(0, TethysProgress.next(IDLE, raw(2, -5)).percent());
    }

    @Test
    void thePercentDoesNotFallWithinAPhase() {
        Snapshot at60 = TethysProgress.next(IDLE, raw(2, 60));
        assertEquals(60, at60.percent());
        assertEquals(60, TethysProgress.next(at60, raw(2, 40)).percent());
        assertEquals(60, TethysProgress.next(at60, raw(4, 40)).percent());
        assertEquals(70, TethysProgress.next(at60, raw(4, 70)).percent());
    }

    @Test
    void aNewPhaseStartsFromItsOwnValue() {
        Snapshot done = TethysProgress.next(IDLE, raw(6, 100));
        Snapshot spawn = TethysProgress.next(done, raw(7, 0));
        assertEquals(0, spawn.percent());
        assertEquals(7, spawn.stage());
        assertTrue(spawn.active());
    }

    @Test
    void anOpenThatHasNotReportedShowsStageZeroAtZeroPercent() {
        Snapshot first = TethysProgress.next(IDLE, raw(0, 0));
        assertEquals(new Snapshot(0, 0, true), first);
    }

    @Test
    void anInactiveReadingIsInactive() {
        Snapshot done = TethysProgress.next(IDLE, raw(6, 100));
        assertEquals(IDLE, TethysProgress.next(done, new long[] {6, 100, 0}));
    }

    @Test
    void noOpenInProgressGivesAnInactiveSnapshotWithoutNativeCode() {
        // The native library is not loaded in this test: snapshot() must not call it.
        assertFalse(TethysProgress.snapshot().active());
    }

    @Test
    void theFirstRunHintShowsForTheCreationStagesOnly() {
        assertFalse(TethysProgress.firstRun(0));
        assertFalse(TethysProgress.firstRun(1));
        for (int stage = 2; stage <= 6; stage++) {
            assertTrue(TethysProgress.firstRun(stage), "stage " + stage);
        }
        assertFalse(TethysProgress.firstRun(7));
    }

    @Test
    void everyLoadingKeyHasEnglishText() throws IOException {
        JsonObject lang;
        try (InputStream in = TethysProgressTest.class.getResourceAsStream("/assets/tethys/lang/en_us.json")) {
            assertNotNull(in, "missing en_us.json");
            lang = JsonParser.parseReader(new InputStreamReader(in, StandardCharsets.UTF_8)).getAsJsonObject();
        }
        for (int stage = 0; stage <= 7; stage++) {
            String key = TethysProgress.stageKey(stage);
            assertTrue(lang.has(key) && !lang.get(key).getAsString().isBlank(), "no text for " + key);
        }
        for (String key : new String[] {"tethys.loading.percent", "tethys.loading.first_run"}) {
            assertTrue(lang.has(key) && !lang.get(key).getAsString().isBlank(), "no text for " + key);
        }
    }
}
