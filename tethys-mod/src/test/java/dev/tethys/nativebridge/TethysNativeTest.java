package dev.tethys.nativebridge;

import static org.junit.jupiter.api.Assertions.assertEquals;
import static org.junit.jupiter.api.Assertions.assertThrows;
import static org.junit.jupiter.api.Assertions.assertTrue;

import java.nio.file.Path;
import org.junit.jupiter.api.BeforeAll;
import org.junit.jupiter.api.Test;

/** PKG-02 boundary test against the real {@code tethys-jni} library. */
class TethysNativeTest {
    @BeforeAll
    static void loadNative() {
        NativeLibrary.ensureLoaded(Path.of("build/test-gamedir"));
    }

    @Test
    void selfTestReturns42() {
        assertEquals(42L, TethysNative.selfTest(0));
    }

    @Test
    void panicBecomesTethysPanicException() {
        TethysPanicException e =
                assertThrows(TethysPanicException.class, () -> TethysNative.selfTest(1));
        assertTrue(e.getMessage().contains("tethys self-test panic"), e.getMessage());
    }

    @Test
    void engineErrorBecomesTethysEngineException() {
        TethysEngineException e =
                assertThrows(TethysEngineException.class, () -> TethysNative.selfTest(2));
        assertTrue(e.getMessage().contains("injected engine error"), e.getMessage());
    }

    @Test
    void libraryStaysUsableAfterBothErrors() {
        assertThrows(TethysPanicException.class, () -> TethysNative.selfTest(1));
        assertThrows(TethysEngineException.class, () -> TethysNative.selfTest(2));
        assertEquals(42L, TethysNative.selfTest(0));
    }

    @Test
    void unknownModeIsAnEngineException() {
        TethysEngineException e =
                assertThrows(TethysEngineException.class, () -> TethysNative.selfTest(99));
        assertTrue(e.getMessage().contains("unknown self-test mode 99"), e.getMessage());
    }

    @Test
    void progressReportsNoOpenWhenNoneRuns() {
        long[] out = {-1, -1, -1};
        TethysNative.progress(out);
        assertEquals(0L, out[2], "no world is opening in this test");
    }

    @Test
    void progressRefusesANullOrWronglySizedArray() {
        assertThrows(TethysEngineException.class, () -> TethysNative.progress(null));
        assertThrows(TethysEngineException.class, () -> TethysNative.progress(new long[2]));
        assertThrows(TethysEngineException.class, () -> TethysNative.progress(new long[4]));
    }
}
