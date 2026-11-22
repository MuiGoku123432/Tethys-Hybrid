package dev.tethys.nativebridge;

/**
 * Native method declarations bound to the {@code tethys-jni} library. Call
 * {@link NativeLibrary#ensureLoaded} before the first native call.
 */
public final class TethysNative {
    private TethysNative() {}

    /**
     * Boundary self-test. Mode 0 returns 42, mode 1 makes Rust panic, mode 2 makes the engine
     * return an error, any other mode is an argument error.
     *
     * @throws TethysPanicException for mode 1
     * @throws TethysEngineException for mode 2 and unknown modes
     */
    static native long selfTest(int mode);
}
