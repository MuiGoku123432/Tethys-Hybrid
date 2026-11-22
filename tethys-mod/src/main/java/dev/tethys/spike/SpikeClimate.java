package dev.tethys.spike;

import com.mojang.serialization.MapCodec;
import java.util.List;
import net.minecraft.util.KeyDispatchDataCodec;
import net.minecraft.world.level.biome.Climate;
import net.minecraft.world.level.levelgen.DensityFunction;

/**
 * BIO-01 spike stub (D-16). Not a pipeline stage; replaced by engine climate in Phase 4.
 *
 * <p>Builds a {@link Climate.Sampler} for the vanilla multi-noise biome source from the real column
 * height: continentalness, erosion and depth follow the terrain, temperature, humidity and weirdness
 * are seeded hash noise. It exists to find out whether TerraBlender and Regions Unexplored hook the
 * standard route, so it lives only in this package and never reaches the engine.
 */
public final class SpikeClimate {
    /** Terrain height source: the world surface y of the column at block (x, z). */
    @FunctionalInterface
    public interface ColumnSource {
        int surfaceY(int x, int z);
    }

    private static final int SLOPE_STEP = 8;
    private static final int TEMPERATURE_CELL = 512;
    private static final int HUMIDITY_CELL = 512;
    private static final int WEIRDNESS_CELL = 256;
    private static final long SALT_TEMPERATURE = 0x7E3779B97F4A7C15L;
    private static final long SALT_HUMIDITY = 0x3C6EF372FE94F82AL;
    private static final long SALT_WEIRDNESS = 0x1715609D32DEF59FL;
    private static final int CACHE_SIZE = 1024;

    private SpikeClimate() {}

    /** Sampler over {@code columns}; {@code seaLevelY} is the noise settings sea level (water tops at y - 1). */
    public static Climate.Sampler sampler(ColumnSource columns, long seed, int seaLevelY) {
        Heights heights = new Heights(columns);
        return new Climate.Sampler(
                new ValueNoise(seed, SALT_TEMPERATURE, TEMPERATURE_CELL),
                new ValueNoise(seed, SALT_HUMIDITY, HUMIDITY_CELL),
                new Continentalness(heights, seaLevelY),
                new Erosion(heights),
                new Depth(heights),
                new ValueNoise(seed, SALT_WEIRDNESS, WEIRDNESS_CELL),
                List.of());
    }

    private static double bounded(double value, double min, double max) {
        return Math.max(min, Math.min(max, value));
    }

    /** Column heights with a small direct-mapped cache per thread, so a sampling burst fetches each column once. */
    private static final class Heights {
        private static final class Cache {
            final long[] keys = new long[CACHE_SIZE];
            final int[] values = new int[CACHE_SIZE];
            final boolean[] used = new boolean[CACHE_SIZE];
        }

        private final ColumnSource columns;
        private final ThreadLocal<Cache> cache = ThreadLocal.withInitial(Cache::new);

        Heights(ColumnSource columns) {
            this.columns = columns;
        }

        int surfaceY(int x, int z) {
            long key = ((long) x << 32) ^ (z & 0xFFFFFFFFL);
            int slot = (int) ((key * 0x9E3779B97F4A7C15L) >>> 54) & (CACHE_SIZE - 1);
            Cache c = cache.get();
            if (c.used[slot] && c.keys[slot] == key) {
                return c.values[slot];
            }
            int value = columns.surfaceY(x, z);
            c.keys[slot] = key;
            c.values[slot] = value;
            c.used[slot] = true;
            return value;
        }
    }

    /** Shared plumbing: a function that is never serialised and has no arrays to fill specially. */
    private abstract static class Stub implements DensityFunction.SimpleFunction {
        private final double min;
        private final double max;

        Stub(double min, double max) {
            this.min = min;
            this.max = max;
        }

        @Override
        public double minValue() {
            return min;
        }

        @Override
        public double maxValue() {
            return max;
        }

        @Override
        public KeyDispatchDataCodec<? extends DensityFunction> codec() {
            return KeyDispatchDataCodec.of(MapCodec.unit(this));
        }
    }

    private static final class Continentalness extends Stub {
        private final Heights heights;
        private final int seaLevelY;

        Continentalness(Heights heights, int seaLevelY) {
            super(-1.0, 1.0);
            this.heights = heights;
            this.seaLevelY = seaLevelY;
        }

        @Override
        public double compute(FunctionContext context) {
            int surfaceY = heights.surfaceY(context.blockX(), context.blockZ());
            int waterTop = seaLevelY - 1;
            if (surfaceY < waterTop) {
                int depth = waterTop - surfaceY;
                return bounded(-0.19 - 0.9 * Math.min(depth, 128) / 128.0, -1.0, 1.0);
            }
            int height = surfaceY - waterTop;
            return bounded(-0.11 + Math.min(height, 200) / 200.0, -1.0, 1.0);
        }
    }

    private static final class Erosion extends Stub {
        private final Heights heights;

        Erosion(Heights heights) {
            super(-1.0, 1.0);
            this.heights = heights;
        }

        @Override
        public double compute(FunctionContext context) {
            int x = context.blockX();
            int z = context.blockZ();
            int here = heights.surfaceY(x, z);
            int slope = Math.max(
                    Math.max(Math.abs(here - heights.surfaceY(x + SLOPE_STEP, z)),
                            Math.abs(here - heights.surfaceY(x - SLOPE_STEP, z))),
                    Math.max(Math.abs(here - heights.surfaceY(x, z + SLOPE_STEP)),
                            Math.abs(here - heights.surfaceY(x, z - SLOPE_STEP))));
            return bounded(0.8 - slope / 16.0, -1.0, 1.0);
        }
    }

    private static final class Depth extends Stub {
        private final Heights heights;

        Depth(Heights heights) {
            super(-1.0, 2.0);
            this.heights = heights;
        }

        @Override
        public double compute(FunctionContext context) {
            int surfaceY = heights.surfaceY(context.blockX(), context.blockZ());
            return bounded((surfaceY + 1 - context.blockY()) / 128.0, -1.0, 2.0);
        }
    }

    /** Bilinear value noise in [-1, 1] over a lattice of {@code cell} blocks, hashed from the seed. */
    private static final class ValueNoise extends Stub {
        private final long seed;
        private final long salt;
        private final int cell;

        ValueNoise(long seed, long salt, int cell) {
            super(-1.0, 1.0);
            this.seed = seed;
            this.salt = salt;
            this.cell = cell;
        }

        @Override
        public double compute(FunctionContext context) {
            int lx = Math.floorDiv(context.blockX(), cell);
            int lz = Math.floorDiv(context.blockZ(), cell);
            double tx = (context.blockX() - (long) lx * cell) / (double) cell;
            double tz = (context.blockZ() - (long) lz * cell) / (double) cell;
            double north = lerp(lattice(lx, lz), lattice(lx + 1, lz), tx);
            double south = lerp(lattice(lx, lz + 1), lattice(lx + 1, lz + 1), tx);
            return lerp(north, south, tz);
        }

        private double lattice(int lx, int lz) {
            long h = splitmix64(seed ^ salt);
            h = splitmix64(h ^ (lx * 0xC2B2AE3D27D4EB4FL));
            h = splitmix64(h ^ (lz * 0x165667B19E3779F9L));
            return (h >>> 11) * 0x1.0p-53 * 2.0 - 1.0;
        }

        private static double lerp(double a, double b, double t) {
            return a + (b - a) * t;
        }
    }

    private static long splitmix64(long state) {
        long z = state + 0x9E3779B97F4A7C15L;
        z = (z ^ (z >>> 30)) * 0xBF58476D1CE4E5B9L;
        z = (z ^ (z >>> 27)) * 0x94D049BB133111EBL;
        return z ^ (z >>> 31);
    }
}
