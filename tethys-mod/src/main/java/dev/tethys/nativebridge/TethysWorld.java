package dev.tethys.nativebridge;

import java.nio.file.Path;

/**
 * One native world engine. Construction only stores values; the native library loads and the
 * engine opens on the first call that needs it, so this class is safe to build on any thread.
 *
 * <p>Regions are built in the background once the world is open, nearest the players first. A column
 * or chunk in a region that is not built yet waits for it, with no time-out, and fails with an error
 * naming the region if its build failed or the world was closed meanwhile. A failed {@link #open} is
 * remembered: later calls throw the same failure instead of creating the world again.
 *
 * <p>Distant terrain reads ({@link #fillChunkLod}, {@link #fillLodTile}, {@link #columnNow}) never
 * wait: where a region is not built they answer from the broad pass.
 */
public final class TethysWorld implements AutoCloseable {
    /** Columns in one chunk. */
    public static final int CHUNK_COLUMNS = 256;

    /** Soil and grass cap on land. */
    public static final int SOIL = 1;

    /** Sea floor at or above the sand depth. */
    public static final int SAND = 2;

    /** Deeper sea floor. */
    public static final int GRAVEL = 3;

    /** Chunk-time mapping from metres to blocks. */
    public record Settings(double verticalMPerBlock, int seaLevelY, int minY, int maxY) {}

    /** One block column; water fills {@code surfaceY + 1 ..= waterY}. */
    public record Column(int surfaceY, int waterY, int material) {}

    /** A world spawn position; {@code y} is the first air block above the surface. */
    public record Spawn(int x, int y, int z) {}

    /**
     * How far the background region builder has got: regions done, in total (not counting those the
     * broad pass serves), failed and not built yet, and whether it waits for free disk space.
     */
    public record BuilderState(long done, long total, long failed, long queued, boolean paused) {}

    private final Path gameDir;
    private final long seed;
    private final Path cacheDir;
    private final String overridesJson;
    private final Settings settings;

    private volatile long handle;
    private boolean closed;
    private RuntimeException failure;

    public TethysWorld(Path gameDir, long seed, Path cacheDir, String overridesJson, Settings settings) {
        this.gameDir = gameDir;
        this.seed = seed;
        this.cacheDir = cacheDir;
        this.overridesJson = overridesJson;
        this.settings = settings;
    }

    /**
     * Creates or reopens the world now, blocking until it is open (minutes for a new world); does
     * nothing when it is open. A failure is remembered and thrown again, the same instance, by every
     * later call.
     */
    public void open() {
        handle();
    }

    /** Whether the world is open; never opens it and never throws. */
    public boolean isOpen() {
        return handle != 0;
    }

    /**
     * Steers the background builder to the players. {@code xz} holds block coordinates as (x, z)
     * pairs; an empty array keeps the last foci.
     */
    public void setFoci(int[] xz) {
        TethysNative.setFoci(handle(), xz);
    }

    /** How far the background builder has got. */
    public BuilderState builderState() {
        long[] out = new long[5];
        TethysNative.builderState(handle(), out);
        return new BuilderState(out[0], out[1], out[2], out[3], out[4] != 0);
    }

    /**
     * Fills the three 256-entry arrays with the columns of chunk ({@code cx}, {@code cz}), indexed
     * {@code (z & 15) * 16 + (x & 15)}. Waits for a region that is not built yet.
     */
    public void fillChunk(int cx, int cz, int[] surfaceY, int[] waterY, byte[] material) {
        TethysNative.fillChunk(handle(), cx, cz, surfaceY, waterY, material);
    }

    /**
     * As {@link #fillChunk}, but never waits for a region build: columns over a region that is not
     * built come from the broad pass.
     *
     * @return true when every column came from built regions, so the arrays equal what
     *     {@link #fillChunk} fills
     */
    public boolean fillChunkLod(int cx, int cz, int[] surfaceY, int[] waterY, byte[] material) {
        return TethysNative.fillChunkLod(handle(), cx, cz, surfaceY, waterY, material);
    }

    /**
     * Samples a 32 by 32 grid at the centers of voxels of side 2^lod, into three 1024-entry planes
     * (surface y, water y, material code). {@code lod} is 0 to 4 and the array has 3,072 entries.
     * Never waits for a region build; over a region that is not built the broad pass answers.
     *
     * <p>The TethysVoxy add-on looks this method up by name and signature: do not change them.
     */
    public void fillLodTile(int originX, int originZ, int lod, int[] planes) {
        TethysNative.fillLodTile(handle(), originX, originZ, lod, planes);
    }

    /**
     * The column at block ({@code x}, {@code z}), from the same data {@link #fillChunk} uses. Waits
     * for a region that is not built yet. The TethysVoxy add-on calls this method: do not change it.
     */
    public Column columnAt(int x, int z) {
        int[] out = new int[3];
        TethysNative.columnAt(handle(), x, z, out);
        return new Column(out[0], out[1], out[2]);
    }

    /**
     * The column at block ({@code x}, {@code z}) without waiting for a region build: over a region
     * that is not built the broad pass answers.
     */
    public Column columnNow(int x, int z) {
        int[] out = new int[3];
        TethysNative.columnNow(handle(), x, z, out);
        return new Column(out[0], out[1], out[2]);
    }

    /** The world spawn: a dry soil column on the continent nearest the world centre. */
    public Spawn findSpawn() {
        int[] out = new int[3];
        TethysNative.findSpawn(handle(), out);
        return new Spawn(out[0], out[1], out[2]);
    }

    /**
     * Builds every region the blocks within {@code radius} of block ({@code x}, {@code z}) read, and
     * returns when all are built. The loading screen shows the spawn stage while this waits.
     */
    public void warm(int x, int z, int radius) {
        long open = handle();
        TethysProgress.begin();
        try {
            TethysNative.warm(open, x, z, radius);
        } finally {
            TethysProgress.end();
        }
    }

    /**
     * This game process's peak resident memory so far in bytes, or -1 when unknown. Call once a world
     * is open: the native library is loaded then.
     */
    public static long peakResidentBytes() {
        return TethysNative.peakResidentBytes();
    }

    /** Releases the native engine. Idempotent; later calls on this world throw. */
    @Override
    public synchronized void close() {
        if (closed) {
            return;
        }
        closed = true;
        long open = handle;
        handle = 0;
        if (open != 0) {
            TethysNative.destroy(open);
        }
    }

    /** The current native handle, or 0 when none is open; never opens one. */
    long handleForTest() {
        return handle;
    }

    private long handle() {
        long current = handle;
        if (current != 0) {
            return current;
        }
        synchronized (this) {
            if (closed) {
                throw new IllegalStateException("Tethys world is closed");
            }
            if (failure != null) {
                throw failure;
            }
            if (handle == 0) {
                try {
                    NativeLibrary.ensureLoaded(gameDir);
                    TethysProgress.begin();
                    try {
                        handle = TethysNative.create(seed, cacheDir.toString(), overridesJson,
                                settings.verticalMPerBlock(), settings.seaLevelY(), settings.minY(),
                                settings.maxY());
                    } finally {
                        TethysProgress.end();
                    }
                } catch (RuntimeException e) {
                    failure = e;
                    throw e;
                }
            }
            return handle;
        }
    }
}
