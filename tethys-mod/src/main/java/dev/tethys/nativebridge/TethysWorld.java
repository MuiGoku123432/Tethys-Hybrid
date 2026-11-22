package dev.tethys.nativebridge;

import java.nio.file.Path;

/**
 * One native world engine. Construction only stores values; the native library loads and the
 * engine opens on the first call that needs it, so this class is safe to build on any thread.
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

    private final Path gameDir;
    private final long seed;
    private final Path cacheDir;
    private final String overridesJson;
    private final Settings settings;

    private volatile long handle;
    private boolean closed;

    public TethysWorld(Path gameDir, long seed, Path cacheDir, String overridesJson, Settings settings) {
        this.gameDir = gameDir;
        this.seed = seed;
        this.cacheDir = cacheDir;
        this.overridesJson = overridesJson;
        this.settings = settings;
    }

    /**
     * Fills the three 256-entry arrays with the columns of chunk ({@code cx}, {@code cz}), indexed
     * {@code (z & 15) * 16 + (x & 15)}.
     */
    public void fillChunk(int cx, int cz, int[] surfaceY, int[] waterY, byte[] material) {
        TethysNative.fillChunk(handle(), cx, cz, surfaceY, waterY, material);
    }

    /** The column at block ({@code x}, {@code z}), from the same data {@link #fillChunk} uses. */
    public Column columnAt(int x, int z) {
        int[] out = new int[3];
        TethysNative.columnAt(handle(), x, z, out);
        return new Column(out[0], out[1], out[2]);
    }

    /** The world spawn: a dry soil column on continent (0, 0). */
    public Spawn findSpawn() {
        int[] out = new int[3];
        TethysNative.findSpawn(handle(), out);
        return new Spawn(out[0], out[1], out[2]);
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
            if (handle == 0) {
                NativeLibrary.ensureLoaded(gameDir);
                handle = TethysNative.create(seed, cacheDir.toString(), overridesJson,
                        settings.verticalMPerBlock(), settings.seaLevelY(), settings.minY(), settings.maxY());
            }
            return handle;
        }
    }
}
