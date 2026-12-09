package dev.tethys.srspike;

import dev.streamsreflowing.core.terrain.TerrainSampler;
import java.util.Set;
import java.util.concurrent.ConcurrentHashMap;
import java.util.concurrent.atomic.AtomicLong;

/**
 * Analytic Y-junction terrain for the Streams Reflowing interface spike (Phase 02.8 plan 01). Heights are
 * world block y (SR's in-game sampler reports block y; its default sea level is 63). Tethys-written; it only
 * implements SR's public {@link TerrainSampler} interface.
 *
 * <p>Layout (north is -z, south is +z): ground falls 2 % toward a sea edge at z = {@link #SEA_EDGE_Z}; south of
 * it the sea floor drops to 40 blocks below sea level. A trunk valley runs along x = 0 from the junction
 * (0, 2,000) to the sea edge. Two tributary valleys run from z = -2,000 to the junction at plus and minus 30
 * degrees from the trunk's axis. Cross sections are V-shaped, 60 blocks wide; the trunk and the west tributary
 * are 20 blocks deep, the east tributary 8 deep, so its floor stands 12 blocks above the trunk's at the
 * junction (a hanging tributary). Where valleys overlap the deeper one wins.
 */
public final class YFixtureSampler implements TerrainSampler {
    public static final int SEA_LEVEL = 63;
    /**
     * Sea edge (block z). 6,000 by default; -Dtethys.srspike.seaEdge moves it (the "near" variant uses 3,000, so the
     * junction lies within about one SR watershed of the coast).
     */
    public static final double SEA_EDGE_Z = Double.parseDouble(System.getProperty("tethys.srspike.seaEdge", "6000"));
    /** With -Dtethys.srspike.taper=true valley cuts stop 2 blocks above sea level, so no valley floor is below the sea. */
    public static final boolean TAPER = Boolean.getBoolean("tethys.srspike.taper");
    public static final double SLOPE = 0.02;
    public static final double JUNCTION_X = 0.0;
    public static final double JUNCTION_Z = 2000.0;
    public static final double HEAD_Z = -2000.0;
    public static final double HALF_WIDTH = 30.0;
    public static final double DEPTH = 20.0;
    public static final double HANGING_STEP = 12.0;
    public static final double ARM_ANGLE_DEG = 30.0;

    /** Tributary head x offsets (west negative, east positive). */
    public static final double ARM_DX = Math.tan(Math.toRadians(ARM_ANGLE_DEG)) * (JUNCTION_Z - HEAD_Z);

    /**
     * How the fixture answers SR's land / river / ocean classification (the public interface's default
     * {@code int allRightsReserved1(int, int)} and {@code int seeAiNotice1(int, int, int)}: 0 land, 1 river, 2 ocean,
     * mirroring what SR's in-game sampler derives from biome tags). PLAIN keeps the interface defaults (all land);
     * OCEAN marks columns south of the sea edge as ocean; RIVER also marks the trunk valley (within 30 blocks of its
     * axis) as river, as a Tethys river carved in a biome tagged is_river would look to SR.
     */
    public enum Mode { PLAIN, OCEAN, RIVER }

    private final boolean batch;
    private final Mode mode;
    public final AtomicLong singleCalls = new AtomicLong();
    public final AtomicLong batchCalls = new AtomicLong();
    public final AtomicLong batchColumns = new AtomicLong();
    public final AtomicLong groundBatchCalls = new AtomicLong();
    public final AtomicLong reentries = new AtomicLong();
    public final AtomicLong maxConcurrent = new AtomicLong();
    private final AtomicLong active = new AtomicLong();
    public final Set<String> threads = ConcurrentHashMap.newKeySet();
    private final ThreadLocal<int[]> depth = ThreadLocal.withInitial(() -> new int[1]);

    public YFixtureSampler(boolean batch) {
        this(batch, Mode.valueOf(System.getProperty("tethys.srspike.mode", "PLAIN")));
    }

    public YFixtureSampler(boolean batch, Mode mode) {
        this.batch = batch;
        this.mode = mode;
    }

    public Mode mode() {
        return mode;
    }

    /** 0 land, 1 river, 2 ocean, by {@link Mode}. */
    public int classify(int x, int z) {
        if (mode == Mode.PLAIN) {
            return 0;
        }
        if (z + 0.5 > SEA_EDGE_Z) {
            return 2;
        }
        if (mode == Mode.RIVER
                && distanceToSegment(x + 0.5, z + 0.5, JUNCTION_X, JUNCTION_Z, 0.0, SEA_EDGE_Z) <= HALF_WIDTH) {
            return 1;
        }
        return 0;
    }

    public final AtomicLong classifyCalls = new AtomicLong();

    @Override
    public int allRightsReserved1(int x, int z) {
        classifyCalls.incrementAndGet();
        return classify(x, z);
    }

    @Override
    public int seeAiNotice1(int x, int y, int z) {
        classifyCalls.incrementAndGet();
        return classify(x, z);
    }

    /** The interface's outlet-biome predicate (default: every column); here only river and ocean columns. */
    @Override
    public boolean niceJohn1(int x, int y, int z) {
        classifyCalls.incrementAndGet();
        return mode == Mode.PLAIN || classify(x, z) != 0;
    }

    /** Over ocean SR's in-game sampler reports sea level here and the ocean marker (-1000) from height(). */
    @Override
    public double proprietary1(int x, int z) {
        return mode != Mode.PLAIN && classify(x, z) == 2 ? SEA_LEVEL : height(x, z);
    }

    /** Height as SR reads it: the fixture's block y, or SR's ocean marker -1000 over ocean (not in PLAIN). */
    private double srHeight(int x, int z) {
        if (mode != Mode.PLAIN && classify(x, z) == 2) {
            return OCEAN_MARKER;
        }
        return fixtureHeight(x + 0.5, z + 0.5);
    }

    public static final double OCEAN_MARKER = -1000.0;

    /**
     * Experiment switch (-Dtethys.srspike.flags=true): answer true to the interface's three no-argument boolean
     * queries, which SR's in-game sampler answers true when it has a terrain-mod or biome-classification source.
     */
    private static final boolean FLAGS = Boolean.getBoolean("tethys.srspike.flags");

    @Override
    public boolean niceJohn1() {
        return FLAGS;
    }

    @Override
    public boolean seeAiNotice1() {
        return FLAGS;
    }

    @Override
    public boolean proprietary1() {
        return FLAGS;
    }

    /** The fixture's ground height at a block column, in block y. */
    public static double fixtureHeight(double x, double z) {
        if (z > SEA_EDGE_Z) {
            return SEA_LEVEL - Math.min(40.0, 0.05 * (z - SEA_EDGE_Z));
        }
        double ground = SEA_LEVEL + SLOPE * (SEA_EDGE_Z - z);
        double cut = 0.0;
        cut = Math.max(cut, vDepth(distanceToSegment(x, z, JUNCTION_X, JUNCTION_Z, 0.0, SEA_EDGE_Z), DEPTH));
        cut = Math.max(cut, vDepth(distanceToSegment(x, z, -ARM_DX, HEAD_Z, JUNCTION_X, JUNCTION_Z), DEPTH));
        cut = Math.max(cut, vDepth(distanceToSegment(x, z, ARM_DX, HEAD_Z, JUNCTION_X, JUNCTION_Z), DEPTH - HANGING_STEP));
        if (TAPER) {
            cut = Math.min(cut, Math.max(0.0, ground - (SEA_LEVEL + 2)));
        }
        return ground - cut;
    }

    private static double vDepth(double distance, double depth) {
        return depth * Math.max(0.0, 1.0 - distance / HALF_WIDTH);
    }

    /** Distance from (x, z) to the segment (ax, az)-(bx, bz). */
    public static double distanceToSegment(double x, double z, double ax, double az, double bx, double bz) {
        double dx = bx - ax;
        double dz = bz - az;
        double t = ((x - ax) * dx + (z - az) * dz) / (dx * dx + dz * dz);
        t = Math.max(0.0, Math.min(1.0, t));
        double px = ax + t * dx - x;
        double pz = az + t * dz - z;
        return Math.sqrt(px * px + pz * pz);
    }

    /** Distance to the nearest of the three valley axes. */
    public static double distanceToNearestAxis(double x, double z) {
        double trunk = distanceToSegment(x, z, JUNCTION_X, JUNCTION_Z, 0.0, SEA_EDGE_Z);
        double west = distanceToSegment(x, z, -ARM_DX, HEAD_Z, JUNCTION_X, JUNCTION_Z);
        double east = distanceToSegment(x, z, ARM_DX, HEAD_Z, JUNCTION_X, JUNCTION_Z);
        return Math.min(trunk, Math.min(west, east));
    }

    private void enter() {
        int[] d = depth.get();
        if (d[0] > 0) {
            reentries.incrementAndGet();
        }
        d[0]++;
        threads.add(Thread.currentThread().getName());
        long now = active.incrementAndGet();
        maxConcurrent.accumulateAndGet(now, Math::max);
    }

    private void exit() {
        depth.get()[0]--;
        active.decrementAndGet();
    }

    @Override
    public double height(int x, int z) {
        enter();
        try {
            singleCalls.incrementAndGet();
            return srHeight(x, z);
        } finally {
            exit();
        }
    }

    @Override
    public boolean batchCapable() {
        return batch;
    }

    @Override
    public void heightsBatch(int[] xs, int[] zs, double[] out, int count) {
        enter();
        try {
            batchCalls.incrementAndGet();
            batchColumns.addAndGet(count);
            for (int i = 0; i < count; i++) {
                out[i] = srHeight(xs[i], zs[i]);
            }
        } finally {
            exit();
        }
    }

    @Override
    public void groundHeightsBatch(int[] xs, int[] zs, double[] out, int count) {
        enter();
        try {
            groundBatchCalls.incrementAndGet();
            batchColumns.addAndGet(count);
            for (int i = 0; i < count; i++) {
                out[i] = srHeight(xs[i], zs[i]);
            }
        } finally {
            exit();
        }
    }

    public String counters() {
        return "single=" + singleCalls.get() + " batch=" + batchCalls.get() + " groundBatch=" + groundBatchCalls.get()
                + " batchColumns=" + batchColumns.get() + " classify=" + classifyCalls.get() + " reentries=" + reentries.get() + " maxConcurrent="
                + maxConcurrent.get() + " threads=" + threads.size();
    }
}
