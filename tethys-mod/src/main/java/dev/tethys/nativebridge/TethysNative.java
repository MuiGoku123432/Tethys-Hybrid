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
     * Writes the progress of the world open that is running into {@code out}, which must have
     * exactly 3 entries: the engine's stage id (0 before its first report), the overall percent, and
     * 1 while an open runs, else 0. Takes no handle: the handle does not exist until {@link #create}
     * returns, and the call only reads process-wide atomics.
     *
     * @throws TethysEngineException for a null or wrongly sized array
     */
    static native void progress(long[] out);

    /**
     * Fills all 256 columns of chunk ({@code cx}, {@code cz}); the index of block (x, z) is
     * {@code (z & 15) * 16 + (x & 15)}. Every array must have exactly 256 entries. Waits for any
     * region the chunk reads that is not built yet.
     *
     * @throws TethysEngineException for a null or wrongly sized array or an unknown handle
     */
    static native void fillChunk(long handle, int cx, int cz, int[] surfaceY, int[] waterY, byte[] material);

    /**
     * Writes surface y, water y and the material code of block ({@code x}, {@code z}) into
     * {@code out}, which must have exactly 3 entries. Agrees with {@link #fillChunk} for every block,
     * and like it waits for a region that is not built yet.
     *
     * @throws TethysEngineException for a null or wrongly sized array or an unknown handle
     */
    static native void columnAt(long handle, int x, int z, int[] out);

    /**
     * As {@link #fillChunk}, without waiting for a region build: columns over a region that is not
     * built come from the broad pass. Returns true when every region the chunk reads was built, so
     * the columns are exactly those {@link #fillChunk} gives.
     *
     * @throws TethysEngineException for a null or wrongly sized array or an unknown handle
     */
    static native boolean fillChunkLod(long handle, int cx, int cz, int[] surfaceY, int[] waterY, byte[] material);

    /**
     * Samples a 32 by 32 grid at the centers of voxels of side {@code 2^lod}, with the grid's corner
     * at block ({@code originX}, {@code originZ}), into {@code planes}: surface y, water y and the
     * material code, 1,024 entries each in that order, row-major by z. {@code planes} must have
     * exactly 3,072 entries and {@code lod} must be 0 to 4. Never waits for a region build: over a
     * region that is not built the broad pass answers. The TethysVoxy add-on finds this method by
     * name through {@link TethysWorld#fillLodTile}.
     *
     * @throws TethysEngineException for a null or wrongly sized array, an invalid LOD or an unknown
     *     handle
     */
    static native void fillLodTile(long handle, int originX, int originZ, int lod, int[] planes);

    /**
     * As {@link #columnAt}, without waiting for a region build: over a region that is not built the
     * broad pass answers.
     *
     * @throws TethysEngineException for a null or wrongly sized array or an unknown handle
     */
    static native void columnNow(long handle, int x, int z, int[] out);

    /**
     * Writes the spawn column into {@code out} as x, y, z; {@code out} must have exactly 3 entries.
     * The spawn is a dry soil column on the continent nearest the world centre.
     *
     * @throws TethysEngineException for a bad array, an unknown handle, or a world without dry land
     */
    static native void findSpawn(long handle, int[] out);

    /**
     * Builds every region the blocks within {@code radius} of block ({@code x}, {@code z}) read and
     * returns when all are built. The progress statics report the spawn stage meanwhile.
     *
     * @throws TethysEngineException for a radius below 0 or above the playable width, an unknown
     *     handle, or a region that cannot be built
     */
    static native void warm(long handle, int x, int z, int radius);

    /**
     * This process's peak resident memory so far in bytes, or -1 where the platform cannot say.
     */
    static native long peakResidentBytes();

    /**
     * Steers the background region builder to the players: {@code xz} holds block coordinates as
     * (x, z) pairs, so its length is even and at most 2,048. Each pair is clamped into the playable
     * square; an empty array keeps the last foci.
     *
     * @throws TethysEngineException for a null, odd-length or oversized array or an unknown handle
     */
    static native void setFoci(long handle, int[] xz);

    /**
     * Writes the builder's state into {@code out}, which must have exactly 5 entries: regions done,
     * regions in total (those the broad pass does not serve), regions failed, regions not built yet,
     * and 1 while the builder waits for free disk space, else 0.
     *
     * @throws TethysEngineException for a null or wrongly sized array or an unknown handle
     */
    static native void builderState(long handle, long[] out);

    /**
     * Forgets a handle and stops the region builder, which finishes the regions it is building. Calls
     * already running on it finish; later calls throw.
     *
     * @throws TethysEngineException for an unknown handle
     */
    static native void destroy(long handle);
}
