package dev.tethys.srspike;

import dev.streamsreflowing.core.RiverEngine;
import dev.streamsreflowing.core.compose.ColumnPlan;
import java.awt.image.BufferedImage;
import java.io.IOException;
import java.nio.ByteBuffer;
import java.nio.ByteOrder;
import java.nio.charset.StandardCharsets;
import java.nio.file.Files;
import java.nio.file.Path;
import java.security.MessageDigest;
import java.security.NoSuchAlgorithmException;
import java.util.HexFormat;
import javax.imageio.ImageIO;

/**
 * Test 7: one window of SR's per-column plan, written as raw little-endian grids with a JSON header and a PNG.
 * Layers are SR's six named {@code ColumnPlan} accessors plus the fixture's ground height (Tethys data). Row
 * major, z outer, x inner. Tethys-written; it only calls SR's public classes.
 */
public final class PlanDump {
    public final int x0;
    public final int z0;
    public final int width;
    public final int height;
    /** Blocks between sampled columns (1 = every column). */
    public final int step;
    public final byte[] inChannel;
    public final byte[] inCorridor;
    public final int[] bedY;
    public final int[] waterSurfaceY;
    public final double[] flowDirX;
    public final double[] flowDirZ;
    public final double[] ground;
    /** SHA-256 over every record component of every column (the record's text form), in row-major order. */
    public final String allComponentsSha256;
    public final long planNanos;

    private PlanDump(int x0, int z0, int width, int height, int step) {
        this.x0 = x0;
        this.z0 = z0;
        this.width = width;
        this.height = height;
        this.step = step;
        int n = width * height;
        inChannel = new byte[n];
        inCorridor = new byte[n];
        bedY = new int[n];
        waterSurfaceY = new int[n];
        flowDirX = new double[n];
        flowDirZ = new double[n];
        ground = new double[n];
        allComponentsSha256 = null;
        planNanos = 0;
    }

    private PlanDump(PlanDump grids, String sha, long nanos) {
        x0 = grids.x0;
        z0 = grids.z0;
        width = grids.width;
        height = grids.height;
        step = grids.step;
        inChannel = grids.inChannel;
        inCorridor = grids.inCorridor;
        bedY = grids.bedY;
        waterSurfaceY = grids.waterSurfaceY;
        flowDirX = grids.flowDirX;
        flowDirZ = grids.flowDirZ;
        ground = grids.ground;
        allComponentsSha256 = sha;
        planNanos = nanos;
    }

    /** Plans every column of the window; {@code reverse} queries in the opposite order (same storage order). */
    public static PlanDump capture(RiverEngine engine, int x0, int z0, int width, int height, boolean reverse) {
        return capture(engine, x0, z0, width, height, 1, reverse);
    }

    /** As above, one column every {@code step} blocks. */
    public static PlanDump capture(RiverEngine engine, int x0, int z0, int width, int height, int step, boolean reverse) {
        PlanDump grids = new PlanDump(x0, z0, width, height, step);
        String[] text = new String[width * height];
        long start = System.nanoTime();
        int n = width * height;
        for (int k = 0; k < n; k++) {
            int i = reverse ? n - 1 - k : k;
            int x = x0 + (i % width) * step;
            int z = z0 + (i / width) * step;
            ColumnPlan plan = engine.plan(x, z);
            grids.inChannel[i] = (byte) (plan.inChannel() ? 1 : 0);
            grids.inCorridor[i] = (byte) (plan.inCorridor() ? 1 : 0);
            grids.bedY[i] = plan.bedY();
            grids.waterSurfaceY[i] = plan.waterSurfaceY();
            grids.flowDirX[i] = plan.flowDirX();
            grids.flowDirZ[i] = plan.flowDirZ();
            grids.ground[i] = YFixtureSampler.fixtureHeight(x + 0.5, z + 0.5);
            text[i] = plan.toString();
        }
        long nanos = System.nanoTime() - start;
        MessageDigest digest = sha256();
        for (String line : text) {
            digest.update(line.getBytes(StandardCharsets.UTF_8));
            digest.update((byte) '\n');
        }
        return new PlanDump(grids, HexFormat.of().formatHex(digest.digest()), nanos);
    }

    static MessageDigest sha256() {
        try {
            return MessageDigest.getInstance("SHA-256");
        } catch (NoSuchAlgorithmException e) {
            throw new IllegalStateException(e);
        }
    }

    /** Writes {@code <stem>.json}, {@code <stem>.<layer>.bin} and {@code <stem>.png} into {@code dir}. */
    public void write(Path dir, String stem, String srSha256, String tethysCommit) throws IOException {
        Files.createDirectories(dir);
        int n = width * height;
        writeBytes(dir.resolve(stem + ".in_channel.u8.bin"), inChannel);
        writeBytes(dir.resolve(stem + ".in_corridor.u8.bin"), inCorridor);
        ByteBuffer ints = ByteBuffer.allocate(n * 4).order(ByteOrder.LITTLE_ENDIAN);
        for (int v : bedY) {
            ints.putInt(v);
        }
        writeBytes(dir.resolve(stem + ".bed_y.i32.bin"), ints.array());
        ints = ByteBuffer.allocate(n * 4).order(ByteOrder.LITTLE_ENDIAN);
        for (int v : waterSurfaceY) {
            ints.putInt(v);
        }
        writeBytes(dir.resolve(stem + ".water_surface_y.i32.bin"), ints.array());
        writeDoubles(dir.resolve(stem + ".flow_dir_x.f64.bin"), flowDirX);
        writeDoubles(dir.resolve(stem + ".flow_dir_z.f64.bin"), flowDirZ);
        writeDoubles(dir.resolve(stem + ".ground_y.f64.bin"), ground);
        String json = "{\n"
                + "  \"format\": \"tethys-sr-spike-plan-dump-1\",\n"
                + "  \"origin_block\": [" + x0 + ", " + z0 + "],\n"
                + "  \"size_columns\": [" + width + ", " + height + "],\n"
                + "  \"step_blocks\": " + step + ",\n"
                + "  \"order\": \"row-major, z outer, x inner\",\n"
                + "  \"endianness\": \"little\",\n"
                + "  \"units\": {\"bed_y\": \"block y\", \"water_surface_y\": \"block y\", \"flow_dir\": \"unit vector, x east, z south\", \"ground_y\": \"block y (fixture)\"},\n"
                + "  \"layers\": {\"in_channel\": \"u8\", \"in_corridor\": \"u8\", \"bed_y\": \"i32\", \"water_surface_y\": \"i32\", \"flow_dir_x\": \"f64\", \"flow_dir_z\": \"f64\", \"ground_y\": \"f64\"},\n"
                + "  \"source\": {\"mod\": \"Streams Reflowing\", \"version\": \"2.17.5\", \"jar_sha256\": \"" + srSha256 + "\", \"config\": \"StreamsConfig defaults\", \"seed\": " + SrSpike.SEED + "},\n"
                + "  \"fixture\": \"YFixtureSampler (synthetic Y-junction)\",\n"
                + "  \"tethys_commit\": \"" + tethysCommit + "\",\n"
                + "  \"all_components_sha256\": \"" + allComponentsSha256 + "\"\n"
                + "}\n";
        Files.writeString(dir.resolve(stem + ".json"), json);
        ImageIO.write(image(), "png", dir.resolve(stem + ".png").toFile());
    }

    /** Grey hillshade-free height ramp; corridor light blue, channel blue, darker where the bed is deep. */
    public BufferedImage image() {
        BufferedImage img = new BufferedImage(width, height, BufferedImage.TYPE_INT_RGB);
        double lo = Double.MAX_VALUE;
        double hi = -Double.MAX_VALUE;
        for (double g : ground) {
            lo = Math.min(lo, g);
            hi = Math.max(hi, g);
        }
        double span = Math.max(1.0, hi - lo);
        for (int i = 0; i < width * height; i++) {
            int x = i % width;
            int z = i / width;
            int grey = (int) (60 + 170 * (ground[i] - lo) / span);
            int rgb = (grey << 16) | (grey << 8) | grey;
            if (ground[i] < YFixtureSampler.SEA_LEVEL) {
                rgb = 0x203a60;
            }
            if (inCorridor[i] != 0) {
                rgb = 0x9cc8e8;
            }
            if (inChannel[i] != 0) {
                int depth = Math.max(0, Math.min(10, waterSurfaceY[i] - bedY[i]));
                int b = 255 - depth * 12;
                rgb = (20 << 16) | (60 << 8) | b;
            }
            img.setRGB(x, z, rgb);
        }
        return img;
    }

    private static void writeBytes(Path path, byte[] data) throws IOException {
        Files.write(path, data);
    }

    private static void writeDoubles(Path path, double[] values) throws IOException {
        ByteBuffer buf = ByteBuffer.allocate(values.length * 8).order(ByteOrder.LITTLE_ENDIAN);
        for (double v : values) {
            buf.putDouble(v);
        }
        writeBytes(path, buf.array());
    }
}
