package dev.tethys.srspike;

import dev.streamsreflowing.core.RiverEngine;
import dev.streamsreflowing.core.compose.ColumnPlan;
import dev.streamsreflowing.core.config.StreamsConfig;
import dev.streamsreflowing.core.plate.PlateKey;
import java.io.IOException;
import java.lang.management.ManagementFactory;
import java.lang.management.MemoryPoolMXBean;
import java.lang.management.MemoryType;
import java.nio.file.Files;
import java.nio.file.Path;
import java.util.ArrayList;
import java.util.List;
import java.util.Locale;

/**
 * Streams Reflowing interface spike (Phase 02.8 plan 01), attempt A: a plain {@code main} outside Minecraft.
 * Builds SR's {@code RiverEngine} on the Tethys-written {@link YFixtureSampler} with SR's default
 * {@code StreamsConfig} and writes {@code name=value} lines. Only SR's public classes are called.
 *
 * <p>Commands (comma separated in -Ptethys.srArgs): {@code construct}, {@code network}, {@code determinism},
 * {@code timing}. Output goes to the directory in {@code -Dtethys.srspike.out}.
 */
public final class SrSpike {
    public static final long SEED = 1L;
    public static final String SR_SHA256 = "bac3ca024434359d70ce920cddb6b374616a49ff1134da0717110ad0152422c4";

    private final Path out;
    private final List<String> lines = new ArrayList<>();

    private SrSpike(Path out) {
        this.out = out;
    }

    public static void main(String[] args) throws Exception {
        Path out = Path.of(System.getProperty("tethys.srspike.out", "run/sr/out"));
        Files.createDirectories(out);
        SrSpike spike = new SrSpike(out);
        String stem = String.join("-", args).replace(':', '_');
        try {
            for (String command : args) {
                spike.run(command);
            }
        } catch (Throwable t) {
            spike.record("exception", t.toString());
            StringBuilder trace = new StringBuilder();
            for (StackTraceElement e : t.getStackTrace()) {
                trace.append("  at ").append(e).append('\n');
            }
            Throwable cause = t.getCause();
            while (cause != null) {
                trace.append("caused by ").append(cause).append('\n');
                cause = cause.getCause();
            }
            spike.lines.add(trace.toString());
            spike.write(stem);
            throw t;
        }
        spike.write(stem);
        System.exit(0);
    }

    static RiverEngine engine(YFixtureSampler sampler) {
        return new RiverEngine(SEED, config(), sampler);
    }

    /**
     * SR's library defaults, or (with -Dtethys.srspike.config=<file>) the in-game config recorded by the probe
     * (attempt B), rebuilt through the public record's canonical constructor from its text form.
     */
    static StreamsConfig config() {
        String file = System.getProperty("tethys.srspike.config", "");
        if (file.isEmpty()) {
            return StreamsConfig.proprietary1();
        }
        try {
            String text = null;
            for (String line : Files.readAllLines(Path.of(file))) {
                if (line.startsWith("engine.config=")) {
                    text = line.substring("engine.config=".length());
                }
            }
            if (text == null) {
                throw new IllegalStateException("no engine.config line in " + file);
            }
            return (StreamsConfig) fromRecordText(StreamsConfig.class, text);
        } catch (IOException | ReflectiveOperationException e) {
            throw new IllegalStateException(e);
        }
    }

    /**
     * Parses {@code Name[a=1, b=x, c=Nested[...]]} for a public record class. Values are taken in component
     * order (the text's labels are accessor names, which need not equal the component names).
     */
    static Object fromRecordText(Class<?> type, String text) throws ReflectiveOperationException {
        String body = text.substring(text.indexOf('[') + 1, text.lastIndexOf(']'));
        List<String> tokens = new ArrayList<>();
        int depth = 0;
        int start = 0;
        for (int i = 0; i < body.length(); i++) {
            char c = body.charAt(i);
            if (c == '[') {
                depth++;
            } else if (c == ']') {
                depth--;
            } else if (depth == 0 && c == ',' && i + 1 < body.length() && body.charAt(i + 1) == ' ') {
                tokens.add(body.substring(start, i));
                start = i + 2;
            }
        }
        tokens.add(body.substring(start));
        java.lang.reflect.RecordComponent[] parts = type.getRecordComponents();
        if (tokens.size() != parts.length) {
            throw new IllegalStateException(type.getSimpleName() + ": " + tokens.size() + " values for " + parts.length + " components");
        }
        Object[] values = new Object[parts.length];
        Class<?>[] types = new Class<?>[parts.length];
        for (int k = 0; k < parts.length; k++) {
            String raw = tokens.get(k).substring(tokens.get(k).indexOf('=') + 1);
            Class<?> t = parts[k].getType();
            types[k] = t;
            if (t == int.class) {
                values[k] = Integer.parseInt(raw);
            } else if (t == double.class) {
                values[k] = Double.parseDouble(raw);
            } else if (t == boolean.class) {
                values[k] = Boolean.parseBoolean(raw);
            } else if (t == long.class) {
                values[k] = Long.parseLong(raw);
            } else if (t == String.class) {
                values[k] = raw;
            } else if (t.isRecord()) {
                values[k] = fromRecordText(t, raw);
            } else {
                throw new IllegalStateException("unsupported component type " + t);
            }
        }
        return type.getConstructor(types).newInstance(values);
    }

    void run(String command) throws IOException {
        String[] parts = command.split(":");
        switch (parts[0]) {
            case "construct" -> construct();
            case "network" -> network();
            case "determinism" -> determinism(parts.length > 1 ? parts[1] : "repeat");
            case "timing" -> timing(parts.length > 1 && parts[1].equals("nobatch"));
            default -> throw new IllegalArgumentException("unknown command " + command);
        }
    }

    // ---- test 1 -------------------------------------------------------------------------------------------

    void construct() {
        YFixtureSampler sampler = new YFixtureSampler(true);
        long t0 = System.nanoTime();
        StreamsConfig config = config();
        record("config.source", System.getProperty("tethys.srspike.config", "library defaults"));
        record("config.text", config.toString());
        record("fixture.mode", sampler.mode().name() + " sea_edge_z=" + YFixtureSampler.SEA_EDGE_Z + " taper=" + YFixtureSampler.TAPER);
        record("config.sea_level", Integer.toString(config.seeAiNotice1()));
        record("config.watershed_cell_blocks", fmt(config.niceJohn1()));
        record("config.max_width", fmt(config.maxWidth()));
        record("config.stream_depth", fmt(config.streamDepth()));
        record("config.bank_width", fmt(config.bankWidth()));
        RiverEngine engine = engine(sampler);
        record("construct.ms", ms(System.nanoTime() - t0));
        record("construct.sampler_calls", sampler.counters());
        PlateKey plate = engine.plateAt(0, 2000);
        record("plate_at_junction", plate.cx() + "," + plate.cz());
        record("plate_ready_before_plan", Boolean.toString(engine.platesReady(new PlateKey[] {plate})));
        long t1 = System.nanoTime();
        ColumnPlan cold = engine.plan(0, 2000);
        record("plan_cold.ms", ms(System.nanoTime() - t1));
        record("plan_cold", describe(cold));
        record("plan_cold.is_none", Boolean.toString(cold == ColumnPlan.NONE));
        record("plan_cold.sampler_calls", sampler.counters());
        long t2 = System.nanoTime();
        PlateKey[] plates = engine.platesTouchingBox(-512, 1488, 511, 2511);
        // whenPlatesReady() never completes outside a running game (its futures are not driven), so the
        // future is only polled here; plan() builds the networks it needs on the calling thread.
        java.util.concurrent.CompletableFuture<Void> ready = engine.whenPlatesReady(plates);
        try {
            ready.get(20, java.util.concurrent.TimeUnit.SECONDS);
            record("warm.when_plates_ready", "completed");
        } catch (Exception e) {
            record("warm.when_plates_ready", "not completed in 20 s (" + e.getClass().getSimpleName() + ")");
        }
        record("warm.plates", Integer.toString(plates.length));
        record("warm.ms", ms(System.nanoTime() - t2));
        record("warm.sampler_calls", sampler.counters());
        ColumnPlan warm = engine.plan(0, 2000);
        record("plan_warm", describe(warm));
        record("plan_warm.full", warm.toString());
        record("plan_warm.is_none", Boolean.toString(warm == ColumnPlan.NONE));
        record("sampler.threads", String.join(" ", sampler.threads));
    }

    // ---- test 2 and 7 --------------------------------------------------------------------------------------

    void network() throws IOException {
        YFixtureSampler sampler = new YFixtureSampler(true);
        RiverEngine engine = engine(sampler);
        warm(engine, -2900, -2600, 2900, (int) YFixtureSampler.SEA_EDGE_Z + 600);
        record("network.warm_sampler_calls", sampler.counters());
        PlanDump window = PlanDump.capture(engine, -512, 1488, 1024, 1024, false);
        window.write(out.resolve("window1024"), "junction1024", SR_SHA256, System.getProperty("tethys.commit", "unknown"));
        record("network.window1024.sha256", window.allComponentsSha256);
        record("network.window1024.ms", ms(window.planNanos));
        int channel = 0;
        int corridor = 0;
        int inValley = 0;
        for (int i = 0; i < window.width * window.height; i++) {
            if (window.inCorridor[i] != 0) {
                corridor++;
            }
            if (window.inChannel[i] != 0) {
                channel++;
                double x = window.x0 + i % window.width + 0.5;
                double z = window.z0 + i / window.width + 0.5;
                if (YFixtureSampler.distanceToNearestAxis(x, z) <= 4 * YFixtureSampler.HALF_WIDTH) {
                    inValley++;
                }
            }
        }
        record("network.window1024.channel_columns", Integer.toString(channel));
        record("network.window1024.corridor_columns", Integer.toString(corridor));
        record("network.window1024.channel_within_2_valley_widths",
                channel == 0 ? "n/a" : pct(inValley, channel));
        // The coast: SR's streams on this fixture form only within about a plate of the ocean.
        int coastZ0 = (int) YFixtureSampler.SEA_EDGE_Z - 900;
        PlanDump coast = PlanDump.capture(engine, -512, coastZ0, 1024, 1024, false);
        coast.write(out.resolve("coast1024"), "coast1024", SR_SHA256, System.getProperty("tethys.commit", "unknown"));
        record("network.coast1024.sha256", coast.allComponentsSha256);
        record("network.coast1024.ms", ms(coast.planNanos));
        int cChannel = 0;
        int cCorridor = 0;
        int cInValley = 0;
        int cInV = 0;
        for (int i = 0; i < coast.width * coast.height; i++) {
            if (coast.inCorridor[i] != 0) {
                cCorridor++;
            }
            if (coast.inChannel[i] != 0) {
                cChannel++;
                double x = coast.x0 + i % coast.width + 0.5;
                double z = coast.z0 + i / coast.width + 0.5;
                double d = YFixtureSampler.distanceToNearestAxis(x, z);
                if (d <= 4 * YFixtureSampler.HALF_WIDTH) {
                    cInValley++;
                }
                if (d <= YFixtureSampler.HALF_WIDTH) {
                    cInV++;
                }
            }
        }
        record("network.coast1024.channel_columns", Integer.toString(cChannel));
        record("network.coast1024.corridor_columns", Integer.toString(cCorridor));
        record("network.coast1024.channel_within_2_valley_widths", cChannel == 0 ? "n/a" : pct(cInValley, cChannel));
        record("network.coast1024.channel_inside_valley_V", cChannel == 0 ? "n/a" : pct(cInV, cChannel));
        // Overview of the whole fixture at 8-block spacing.
        PlanDump overview = sampleOverview(engine, -2900, -2600, 2900, (int) YFixtureSampler.SEA_EDGE_Z + 600, 8);
        overview.write(out.resolve("overview"), "overview_step8", SR_SHA256, System.getProperty("tethys.commit", "unknown"));
        transects(engine);
    }

    /** Coarse whole-fixture view: one column per {@code step} blocks, stored as a small grid. */
    PlanDump sampleOverview(RiverEngine engine, int minX, int minZ, int maxX, int maxZ, int step) {
        return PlanDump.capture(engine, minX, minZ, (maxX - minX) / step, (maxZ - minZ) / step, step, false);
    }

    /** Cross-sections across each arm, every 16 blocks along its axis; one line per section. */
    void transects(RiverEngine engine) throws IOException {
        List<String> rows = new ArrayList<>();
        rows.add("arm\ts_from_junction\taxis_x\taxis_z\tchannel_cols\tcentre_offset\tmin_bed\tmax_water\tflow_x\tflow_z\tvalley_floor");
        double jx = YFixtureSampler.JUNCTION_X;
        double jz = YFixtureSampler.JUNCTION_Z;
        // Trunk: downstream from the junction to the sea edge (+z). Tributaries: upstream from the junction.
        armTransects(engine, rows, "trunk", jx, jz, 0.0, YFixtureSampler.SEA_EDGE_Z, YFixtureSampler.DEPTH);
        armTransects(engine, rows, "west", jx, jz, -YFixtureSampler.ARM_DX, YFixtureSampler.HEAD_Z, YFixtureSampler.DEPTH);
        armTransects(engine, rows, "east", jx, jz, YFixtureSampler.ARM_DX, YFixtureSampler.HEAD_Z,
                YFixtureSampler.DEPTH - YFixtureSampler.HANGING_STEP);
        Files.write(out.resolve("transects.tsv"), rows);
        record("network.transects", Integer.toString(rows.size() - 1));
    }

    void armTransects(RiverEngine engine, List<String> rows, String arm, double ax, double az, double bx, double bz,
            double depth) {
        double len = Math.hypot(bx - ax, bz - az);
        double ux = (bx - ax) / len;
        double uz = (bz - az) / len;
        double px = -uz;
        double pz = ux;
        for (double s = 0; s <= len; s += 16) {
            double cx = ax + ux * s;
            double cz = az + uz * s;
            int count = 0;
            double offsetSum = 0;
            int minBed = Integer.MAX_VALUE;
            int maxWater = Integer.MIN_VALUE;
            double fx = 0;
            double fz = 0;
            for (int o = -120; o <= 120; o++) {
                int x = (int) Math.floor(cx + px * o);
                int z = (int) Math.floor(cz + pz * o);
                ColumnPlan plan = engine.plan(x, z);
                if (plan.inChannel()) {
                    count++;
                    offsetSum += o;
                    minBed = Math.min(minBed, plan.bedY());
                    maxWater = Math.max(maxWater, plan.waterSurfaceY());
                    fx += plan.flowDirX();
                    fz += plan.flowDirZ();
                }
            }
            double floor = YFixtureSampler.fixtureHeight(cx, cz);
            rows.add(String.format(Locale.ROOT, "%s\t%.0f\t%.1f\t%.1f\t%d\t%s\t%s\t%s\t%s\t%s\t%.2f", arm, s, cx, cz, count,
                    count == 0 ? "" : String.format(Locale.ROOT, "%.1f", offsetSum / count),
                    count == 0 ? "" : Integer.toString(minBed), count == 0 ? "" : Integer.toString(maxWater),
                    count == 0 ? "" : String.format(Locale.ROOT, "%.3f", fx / count),
                    count == 0 ? "" : String.format(Locale.ROOT, "%.3f", fz / count), floor));
        }
    }

    // ---- test 3 -------------------------------------------------------------------------------------------

    /** Determinism window: 256 x 256 blocks on the fixture's coast, where SR places streams. */
    static final int DET_X0 = -128;
    static final int DET_Z0 = 5600;

    void determinism(String variant) throws IOException {
        YFixtureSampler sampler = new YFixtureSampler(true);
        RiverEngine engine = engine(sampler);
        warm(engine, DET_X0, DET_Z0, DET_X0 + 255, DET_Z0 + 255);
        PlanDump dump = PlanDump.capture(engine, DET_X0, DET_Z0, 256, 256, variant.equals("reverse"));
        int channel = 0;
        for (byte b : dump.inChannel) {
            channel += b;
        }
        record("determinism." + variant + ".channel_columns", Integer.toString(channel));
        record("determinism." + variant + ".sha256", dump.allComponentsSha256);
        if (variant.equals("repeat")) {
            PlanDump again = PlanDump.capture(engine, DET_X0, DET_Z0, 256, 256, false);
            record("determinism.repeat_same_engine.sha256", again.allComponentsSha256);
            YFixtureSampler sampler2 = new YFixtureSampler(true);
            RiverEngine engine2 = engine(sampler2);
            warm(engine2, DET_X0, DET_Z0, DET_X0 + 255, DET_Z0 + 255);
            PlanDump fresh = PlanDump.capture(engine2, DET_X0, DET_Z0, 256, 256, false);
            record("determinism.repeat_new_engine.sha256", fresh.allComponentsSha256);
        }
        // Unwarmed variant: plan() straight after construction, no explicit warm-up.
        if (variant.equals("cold")) {
            YFixtureSampler s3 = new YFixtureSampler(true);
            RiverEngine e3 = engine(s3);
            PlanDump cold = PlanDump.capture(e3, DET_X0, DET_Z0, 256, 256, false);
            record("determinism.cold_no_warm.sha256", cold.allComponentsSha256);
        }
    }

    // ---- test 4 -------------------------------------------------------------------------------------------

    void timing(boolean noBatch) {
        String tag = noBatch ? "timing_nobatch" : "timing";
        resetPeaks();
        YFixtureSampler sampler = new YFixtureSampler(!noBatch);
        RiverEngine engine = engine(sampler);
        // Cold: first 16 x 16 window on a fresh engine includes building the plate networks it needs.
        long t0 = System.nanoTime();
        planWindow(engine, -8, 5700);
        record(tag + ".cold_window16.ms", ms(System.nanoTime() - t0));
        record(tag + ".cold_window16.sampler", sampler.counters());
        // Warm windows: 64 windows of 16 x 16 across the junction area after the networks exist.
        warm(engine, -512, 5100, 511, 6123);
        long worst = 0;
        long total = 0;
        int windows = 0;
        for (int wz = 0; wz < 8; wz++) {
            for (int wx = 0; wx < 8; wx++) {
                long s = System.nanoTime();
                planWindow(engine, -512 + wx * 128, 5100 + wz * 128);
                long d = System.nanoTime() - s;
                worst = Math.max(worst, d);
                total += d;
                windows++;
            }
        }
        record(tag + ".warm_window16.mean_ms", ms(total / windows));
        record(tag + ".warm_window16.max_ms", ms(worst));
        // Fresh area (networks not yet built) window by window, as a chunk generator would meet it.
        long freshWorst = 0;
        for (int k = 0; k < 6; k++) {
            long s = System.nanoTime();
            planWindow(engine, -2600 + k * 1000, 5300 + (k % 2) * 500);
            freshWorst = Math.max(freshWorst, System.nanoTime() - s);
        }
        record(tag + ".fresh_area_window16.max_ms", ms(freshWorst));
        record(tag + ".sampler", sampler.counters());
        record(tag + ".sampler_threads", String.join(" ", sampler.threads));
        record(tag + ".peak_heap_mb", Long.toString(peakHeapBytes() / (1024 * 1024)));
    }

    static void planWindow(RiverEngine engine, int x0, int z0) {
        for (int z = z0; z < z0 + 16; z++) {
            for (int x = x0; x < x0 + 16; x++) {
                engine.plan(x, z);
            }
        }
    }

    /** Builds the networks for a box by planning one column every 64 blocks on the calling thread. */
    static void warm(RiverEngine engine, int minX, int minZ, int maxX, int maxZ) {
        for (int z = minZ; z <= maxZ; z += 64) {
            for (int x = minX; x <= maxX; x += 64) {
                engine.plan(x, z);
            }
        }
    }

    static void resetPeaks() {
        for (MemoryPoolMXBean pool : ManagementFactory.getMemoryPoolMXBeans()) {
            pool.resetPeakUsage();
        }
    }

    static long peakHeapBytes() {
        long sum = 0;
        for (MemoryPoolMXBean pool : ManagementFactory.getMemoryPoolMXBeans()) {
            if (pool.getType() == MemoryType.HEAP) {
                sum += pool.getPeakUsage().getUsed();
            }
        }
        return sum;
    }

    // ---- output -------------------------------------------------------------------------------------------

    static String describe(ColumnPlan p) {
        return "inChannel=" + p.inChannel() + " inCorridor=" + p.inCorridor() + " bedY=" + p.bedY() + " waterSurfaceY="
                + p.waterSurfaceY() + " flowDirX=" + fmt(p.flowDirX()) + " flowDirZ=" + fmt(p.flowDirZ());
    }

    static String fmt(double v) {
        return String.format(Locale.ROOT, "%.4f", v);
    }

    static String ms(long nanos) {
        return String.format(Locale.ROOT, "%.2f", nanos / 1e6);
    }

    static String pct(int a, int b) {
        return String.format(Locale.ROOT, "%.2f%% (%d of %d)", 100.0 * a / b, a, b);
    }

    void record(String name, String value) {
        lines.add(name + "=" + value);
        System.out.println(name + "=" + value);
    }

    void write(String stem) throws IOException {
        Files.write(out.resolve("result-" + stem + ".txt"), lines);
    }
}
