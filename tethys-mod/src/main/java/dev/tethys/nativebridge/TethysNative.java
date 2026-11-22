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

    /**
     * Opens a world engine and returns its handle. The seed is reinterpreted as unsigned 64 bits.
     * {@code overridesJson} is a JSON object of parameter sections; {@code "{}"} keeps the defaults.
     *
     * @throws TethysEngineException for a null argument, invalid parameters, or a world whose
     *     {@code world.pin} differs from the resolved settings
     */
    static native long create(long seed, String dir, String overridesJson, double verticalMPerBlock,
            int seaLevelY, int minY, int maxY);

    /**
     * Fills all 256 columns of chunk ({@code cx}, {@code cz}); the index of block (x, z) is
     * {@code (z & 15) * 16 + (x & 15)}. Every array must have exactly 256 entries.
     *
     * @throws TethysEngineException for a null or wrongly sized array or an unknown handle
     */
    static native void fillChunk(long handle, int cx, int cz, int[] surfaceY, int[] waterY, byte[] material);

    /**
     * Writes surface y, water y and the material code of block ({@code x}, {@code z}) into
     * {@code out}, which must have exactly 3 entries. Agrees with {@link #fillChunk} for every block.
     *
     * @throws TethysEngineException for a null or wrongly sized array or an unknown handle
     */
    static native void columnAt(long handle, int x, int z, int[] out);

    /**
     * Writes the spawn column into {@code out} as x, y, z; {@code out} must have exactly 3 entries.
     *
     * @throws TethysEngineException for a bad array, an unknown handle, or a world without dry land
     */
    static native void findSpawn(long handle, int[] out);

    /**
     * Forgets a handle. Calls already running on it finish; later calls throw.
     *
     * @throws TethysEngineException for an unknown handle
     */
    static native void destroy(long handle);
}
