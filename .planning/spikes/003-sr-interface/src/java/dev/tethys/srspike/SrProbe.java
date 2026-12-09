package dev.tethys.srspike;

import dev.streamsreflowing.core.RiverEngine;
import dev.streamsreflowing.core.compose.ColumnPlan;
import dev.streamsreflowing.worldgen.StreamsWorldgen;
import java.io.IOException;
import java.nio.file.Files;
import java.nio.file.Path;
import java.util.ArrayList;
import java.util.List;
import java.util.Locale;
import net.minecraft.core.BlockPos;
import net.minecraft.core.Holder;
import net.minecraft.core.QuartPos;
import net.minecraft.tags.BiomeTags;
import net.minecraft.world.level.biome.Biome;
import net.minecraft.world.level.biome.BiomeSource;
import net.minecraft.world.level.biome.Climate;
import net.minecraft.core.registries.BuiltInRegistries;
import net.minecraft.server.MinecraftServer;
import net.minecraft.server.level.ServerLevel;
import net.minecraft.tags.FluidTags;
import net.minecraft.world.level.chunk.LevelChunk;
import net.minecraft.world.level.levelgen.Heightmap;
import net.neoforged.fml.common.Mod;
import net.neoforged.neoforge.common.NeoForge;
import net.neoforged.neoforge.event.server.ServerStartedEvent;

/**
 * Attempt B and test 6a of the SR interface spike: a throwaway mod in a headless dev server on a vanilla
 * world with SR loaded. On server start it reads SR's in-game engine through {@code StreamsWorldgen.engine},
 * records its config, finds a planned channel near spawn, generates the chunks over it and compares
 * {@code plan()} with the water SR placed. Writes {@code name=value} lines and halts. Only SR's public
 * classes are called.
 */
@Mod("tethys_sr_spike")
public final class SrProbe {
    private final List<String> lines = new ArrayList<>();

    public SrProbe() {
        if (System.getProperty("tethys.srspike.out") != null) {
            NeoForge.EVENT_BUS.addListener((ServerStartedEvent event) -> run(event.getServer()));
        }
    }

    private void run(MinecraftServer server) {
        try {
            check(server.overworld());
        } catch (Throwable t) {
            record("exception", t.toString());
            for (StackTraceElement e : t.getStackTrace()) {
                lines.add("  at " + e);
            }
        }
        try {
            Path out = Path.of(System.getProperty("tethys.srspike.out"));
            Files.createDirectories(out);
            Files.write(out.resolve("result-probe.txt"), lines);
        } catch (IOException e) {
            throw new IllegalStateException(e);
        }
        if (Boolean.getBoolean("tethys.srspike.exit")) {
            server.halt(false);
        }
    }

    private void check(ServerLevel level) throws IOException {
        record("generator", level.getChunkSource().getGenerator().getClass().getName());
        RiverEngine engine = StreamsWorldgen.engine(level);
        record("engine.present", Boolean.toString(engine != null));
        if (engine == null) {
            return;
        }
        record("engine.config", engine.config().toString());
        record("engine.sampler_class", engine.sampler().getClass().getName());
        record("engine.sampler_batch_capable", Boolean.toString(engine.sampler().batchCapable()));
        BlockPos spawn = level.getSharedSpawnPos();
        record("spawn", spawn.getX() + "," + spawn.getZ());

        // SR classifies land, river and ocean through the biome source and the level's RandomState climate
        // sampler (the noise router). The Tethys noise settings' router is all zeros, so this is the biome a
        // Tethys world's router climate gives everywhere, asked of the same overworld multi-noise source.
        BiomeSource source = level.getChunkSource().getGenerator().getBiomeSource();
        Holder<Biome> zero = source.getNoiseBiome(QuartPos.fromBlock(0), QuartPos.fromBlock(63), QuartPos.fromBlock(0), Climate.empty());
        record("zero_climate_biome", zero.unwrapKey().map(k -> k.location().toString()).orElse("?"));
        record("zero_climate_biome.is_river", Boolean.toString(zero.is(BiomeTags.IS_RIVER)));
        record("zero_climate_biome.is_ocean", Boolean.toString(zero.is(BiomeTags.IS_OCEAN)));
        record("biome_source", source.getClass().getName());
        Climate.Sampler climate = level.getChunkSource().randomState().sampler();
        riverMouth(level, engine, source, climate, spawn);

        // Find the planned channel column nearest spawn on a 16-block lattice, out to 1,536 blocks.
        long t0 = System.nanoTime();
        int foundX = Integer.MIN_VALUE;
        int foundZ = 0;
        search:
        for (int r = 0; r <= 96; r++) {
            for (int dz = -r; dz <= r; dz++) {
                for (int dx = -r; dx <= r; dx++) {
                    if (Math.max(Math.abs(dx), Math.abs(dz)) != r) {
                        continue;
                    }
                    int x = spawn.getX() + dx * 16;
                    int z = spawn.getZ() + dz * 16;
                    if (engine.plan(x, z).inChannel()) {
                        foundX = x;
                        foundZ = z;
                        break search;
                    }
                }
            }
        }
        record("search.ms", String.format(Locale.ROOT, "%.0f", (System.nanoTime() - t0) / 1e6));
        if (foundX == Integer.MIN_VALUE) {
            record("search.channel_found", "false");
            return;
        }
        record("search.channel_found", foundX + "," + foundZ);

        // 6a: a 128 x 128 window (8 x 8 chunks) aligned to chunks around the found column.
        int cx0 = (foundX >> 4) - 4;
        int cz0 = (foundZ >> 4) - 4;
        int x0 = cx0 << 4;
        int z0 = cz0 << 4;
        int size = 128;
        ColumnPlan[] plans = new ColumnPlan[size * size];
        for (int i = 0; i < size * size; i++) {
            plans[i] = engine.plan(x0 + i % size, z0 + i / size);
        }
        long t1 = System.nanoTime();
        LevelChunk[] chunks = new LevelChunk[64];
        for (int c = 0; c < 64; c++) {
            chunks[c] = level.getChunk(cx0 + c % 8, cz0 + c / 8);
        }
        record("chunks.generate_ms", String.format(Locale.ROOT, "%.0f", (System.nanoTime() - t1) / 1e6));
        int planChannel = 0;
        int placedWet = 0;
        int agreeChannel = 0;
        int bothChannel = 0;
        int waterWithin1 = 0;
        int[] offsetHist = new int[11];
        List<String> rows = new ArrayList<>();
        rows.add("x\tz\tplan_in_channel\tplan_in_corridor\tplan_bed_y\tplan_water_y\ttop_block\ttop_y\ttop_water_y\tsurface_wg\tbiome");
        for (int i = 0; i < size * size; i++) {
            int x = x0 + i % size;
            int z = z0 + i / size;
            LevelChunk chunk = chunks[((z >> 4) - cz0) * 8 + ((x >> 4) - cx0)];
            int top = chunk.getHeight(Heightmap.Types.WORLD_SURFACE, x & 15, z & 15);
            BlockPos topPos = new BlockPos(x, top, z);
            String topBlock = BuiltInRegistries.BLOCK.getKey(chunk.getBlockState(topPos).getBlock()).toString();
            int topWater = Integer.MIN_VALUE;
            for (int y = top; y >= top - 24; y--) {
                if (chunk.getFluidState(new BlockPos(x, y, z)).is(FluidTags.WATER)) {
                    topWater = y;
                    break;
                }
            }
            boolean wet = topWater != Integer.MIN_VALUE && topWater >= top - 1;
            ColumnPlan p = plans[i];
            if (p.inChannel()) {
                planChannel++;
            }
            if (wet) {
                placedWet++;
            }
            if (p.inChannel() == wet) {
                agreeChannel++;
            }
            if (p.inChannel() && wet) {
                bothChannel++;
                int d = topWater - p.waterSurfaceY();
                offsetHist[Math.max(-5, Math.min(5, d)) + 5]++;
                if (Math.abs(d) <= 1) {
                    waterWithin1++;
                }
            }
            rows.add(x + "\t" + z + "\t" + p.inChannel() + "\t" + p.inCorridor() + "\t" + p.bedY() + "\t"
                    + p.waterSurfaceY() + "\t" + topBlock + "\t" + top + "\t"
                    + (topWater == Integer.MIN_VALUE ? "" : Integer.toString(topWater)) + "\t"
                    + chunk.getHeight(Heightmap.Types.OCEAN_FLOOR_WG, x & 15, z & 15) + "\t"
                    + chunk.getNoiseBiome(QuartPos.fromBlock(x), QuartPos.fromBlock(top), QuartPos.fromBlock(z))
                            .unwrapKey().map(k -> k.location().getPath()).orElse("?"));
        }
        Path out = Path.of(System.getProperty("tethys.srspike.out"));
        Files.write(out.resolve("test6a-columns.tsv"), rows);
        record("6a.window", x0 + "," + z0 + " size " + size);
        record("6a.plan_channel_columns", Integer.toString(planChannel));
        record("6a.placed_wet_columns", Integer.toString(placedWet));
        record("6a.agree_in_channel", String.format(Locale.ROOT, "%.2f%%", 100.0 * agreeChannel / (size * size)));
        record("6a.both_channel", Integer.toString(bothChannel));
        record("6a.water_within_1_of_plan", bothChannel == 0 ? "n/a"
                : String.format(Locale.ROOT, "%.2f%% (%d of %d)", 100.0 * waterWithin1 / bothChannel, waterWithin1, bothChannel));
        StringBuilder hist = new StringBuilder();
        for (int k = 0; k < offsetHist.length; k++) {
            hist.append(k - 5).append(':').append(offsetHist[k]).append(' ');
        }
        record("6a.placed_minus_plan_water_hist", hist.toString().trim());
    }

    /**
     * Double-river check on vanilla terrain: the planned SR channel column nearest spawn that lies within 48
     * blocks of a vanilla river biome; over a 96 x 96 window around it, how SR's planned channel meets the
     * river-biome columns (where it ends, whether it continues inside the river biome).
     */
    private void riverMouth(ServerLevel level, RiverEngine engine, BiomeSource source, Climate.Sampler climate, BlockPos spawn)
            throws IOException {
        int qy = QuartPos.fromBlock(62);
        int fx = Integer.MIN_VALUE;
        int fz = 0;
        search:
        for (int r = 0; r <= 128; r++) {
            for (int dz = -r; dz <= r; dz++) {
                for (int dx = -r; dx <= r; dx++) {
                    if (Math.max(Math.abs(dx), Math.abs(dz)) != r) {
                        continue;
                    }
                    int x = spawn.getX() + dx * 16;
                    int z = spawn.getZ() + dz * 16;
                    if (!source.getNoiseBiome(QuartPos.fromBlock(x), qy, QuartPos.fromBlock(z), climate).is(BiomeTags.IS_RIVER)) {
                        continue;
                    }
                    for (int oz = -48; oz <= 48 && fx == Integer.MIN_VALUE; oz += 4) {
                        for (int ox = -48; ox <= 48; ox += 4) {
                            if (engine.plan(x + ox, z + oz).inChannel()) {
                                fx = x + ox;
                                fz = z + oz;
                                break;
                            }
                        }
                    }
                    if (fx != Integer.MIN_VALUE) {
                        break search;
                    }
                }
            }
        }
        if (fx == Integer.MIN_VALUE) {
            record("mouth.found", "false");
            return;
        }
        record("mouth.found", fx + "," + fz);
        int size = 96;
        int x0 = fx - size / 2;
        int z0 = fz - size / 2;
        int channel = 0;
        int channelInRiverBiome = 0;
        int riverBiome = 0;
        StringBuilder map = new StringBuilder();
        for (int j = 0; j < size; j += 2) {
            for (int i = 0; i < size; i += 2) {
                int x = x0 + i;
                int z = z0 + j;
                boolean river = source.getNoiseBiome(QuartPos.fromBlock(x), qy, QuartPos.fromBlock(z), climate).is(BiomeTags.IS_RIVER);
                boolean ocean = source.getNoiseBiome(QuartPos.fromBlock(x), qy, QuartPos.fromBlock(z), climate).is(BiomeTags.IS_OCEAN);
                ColumnPlan p = engine.plan(x, z);
                if (river) {
                    riverBiome++;
                }
                if (p.inChannel()) {
                    channel++;
                    if (river) {
                        channelInRiverBiome++;
                    }
                }
                map.append(p.inChannel() ? (river ? 'X' : 'S') : (river ? 'r' : (ocean ? 'o' : (p.inCorridor() ? ',' : '.'))));
            }
            map.append('\n');
        }
        Path out = Path.of(System.getProperty("tethys.srspike.out"));
        Files.writeString(out.resolve("mouth-map.txt"), "96 x 96 blocks at 2-block steps from " + x0 + "," + z0
                + "; S = SR channel, r = river biome, X = SR channel inside river biome, o = ocean biome, , = SR corridor\n" + map);
        record("mouth.window", x0 + "," + z0 + " size " + size + " step 2");
        record("mouth.sr_channel_samples", Integer.toString(channel));
        record("mouth.river_biome_samples", Integer.toString(riverBiome));
        record("mouth.sr_channel_inside_river_biome", Integer.toString(channelInRiverBiome));
    }

    private void record(String name, String value) {
        lines.add(name + "=" + value);
    }
}
