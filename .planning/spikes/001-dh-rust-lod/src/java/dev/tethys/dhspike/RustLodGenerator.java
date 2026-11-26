package dev.tethys.dhspike;

import com.seibel.distanthorizons.api.DhApi;
import com.seibel.distanthorizons.api.enums.worldGeneration.EDhApiDistantGeneratorMode;
import com.seibel.distanthorizons.api.enums.worldGeneration.EDhApiWorldGenerationStep;
import com.seibel.distanthorizons.api.enums.worldGeneration.EDhApiWorldGeneratorReturnType;
import com.seibel.distanthorizons.api.interfaces.block.IDhApiBiomeWrapper;
import com.seibel.distanthorizons.api.interfaces.block.IDhApiBlockStateWrapper;
import com.seibel.distanthorizons.api.interfaces.override.worldGenerator.IDhApiWorldGenerator;
import com.seibel.distanthorizons.api.interfaces.world.IDhApiLevelWrapper;
import com.seibel.distanthorizons.api.objects.data.DhApiTerrainDataPoint;
import com.seibel.distanthorizons.api.objects.data.IDhApiFullDataSource;
import com.seibel.distanthorizons.core.api.internal.SharedApi;
import com.seibel.distanthorizons.core.dataObjects.fullData.sources.FullDataSourceV2;
import com.seibel.distanthorizons.core.generation.DhWorldGenerator;
import com.seibel.distanthorizons.core.level.IDhServerLevel;
import com.seibel.distanthorizons.core.wrapperInterfaces.world.ILevelWrapper;
import dev.tethys.TethysChunkGenerator;
import dev.tethys.nativebridge.TethysWorld;
import java.util.ArrayList;
import java.util.List;
import java.util.Map;
import java.util.Set;
import java.util.concurrent.CompletableFuture;
import java.util.concurrent.ConcurrentHashMap;
import java.util.concurrent.ExecutorService;
import java.util.concurrent.atomic.AtomicLong;
import java.util.function.Consumer;
import net.minecraft.core.Holder;
import net.minecraft.server.level.ServerLevel;
import net.minecraft.world.level.biome.Biome;
import net.minecraft.world.level.biome.Climate;
import net.minecraft.world.level.block.Blocks;
import net.minecraft.world.level.block.state.BlockState;

/**
 * Fills DH data sources from {@link TethysWorld}: {@code fillChunk} at block detail, {@code columnAt}
 * at coarser detail (one sample per data column, at its min corner).
 */
final class RustLodGenerator implements IDhApiWorldGenerator {
    /** note: same cap depth and layering as TethysChunkGenerator.blockAt, which is private; a spike copy. */
    private static final int CAP_DEPTH = 4;

    private static final int FULL_SKY = 15;
    private static final long LOG_EVERY_NANOS = 5_000_000_000L;

    private final IDhApiLevelWrapper wrapper;
    private final TethysChunkGenerator generator;
    private final int minY;
    private final int maxYExclusive;
    private final byte largestDetail = Byte.parseByte(System.getProperty("tethys.dhspike.maxDetail", "0"));

    /**
     * Finding (run 1): DH 3.3.3 stores the Y of data-source points as given, in an unsigned field, so
     * world Y -63 rendered as 4033 ("Negative y size"). Points must be relative to the level's min Y.
     */
    private final boolean yRelative = Boolean.parseBoolean(System.getProperty("tethys.dhspike.yRelative", "true"));

    private final IDhApiBlockStateWrapper bedrock;
    private final IDhApiBlockStateWrapper stone;
    private final IDhApiBlockStateWrapper grass;
    private final IDhApiBlockStateWrapper dirt;
    private final IDhApiBlockStateWrapper sand;
    private final IDhApiBlockStateWrapper gravel;
    private final IDhApiBlockStateWrapper water;
    private final IDhApiBlockStateWrapper air;
    private final Map<Holder<Biome>, IDhApiBiomeWrapper> biomes = new ConcurrentHashMap<>();
    private volatile Climate.Sampler sampler;

    /**
     * Hybrid mode (spike 002): the first request for a tile is answered from Rust and marked SURFACE,
     * so DH asks again where it wants FEATURES; that second request goes to DH's own generator.
     * Finding (run 7): the SURFACE mark alone is only re-checked when DH next loads the tile, so the
     * tile also gets DH's "regenerate leaf" flag, which DH's idle-time regeneration picks up nearest
     * first. The DH classes used for this are internal, not API.
     */
    private final boolean hybrid = "hybrid".equals(System.getProperty("tethys.dhspike.mode"));
    private final Set<Long> rustServed = ConcurrentHashMap.newKeySet();
    private volatile DhWorldGenerator dhGenerator;
    private final AtomicLong featureCalls = new AtomicLong();
    private final AtomicLong featureNanos = new AtomicLong();
    private final Set<Long> featureServed = ConcurrentHashMap.newKeySet();
    private final AtomicLong repeatFeatureCalls = new AtomicLong();

    /**
     * Finding (run 8): feature jobs take about 860 ms against 2 ms for a Rust tile, and started at once
     * they crowd the Rust pass out of DH's worker slots. So a repeat request is answered from Rust again
     * (the tile stays flagged) until no new tile has been asked for in this long.
     */
    private static final long QUIET_NANOS = 3_000_000_000L;
    private final AtomicLong lastNewTileNanos = new AtomicLong(System.nanoTime());
    private final AtomicLong deferredFeatureCalls = new AtomicLong();

    private final AtomicLong calls = new AtomicLong();
    private final AtomicLong columns = new AtomicLong();
    private final AtomicLong fillNanos = new AtomicLong();
    private final AtomicLong failures = new AtomicLong();
    private final AtomicLong lastLog = new AtomicLong(System.nanoTime());
    private final long startNanos = System.nanoTime();

    RustLodGenerator(IDhApiLevelWrapper wrapper, ServerLevel level, TethysChunkGenerator generator) {
        this.wrapper = wrapper;
        this.generator = generator;
        this.minY = level.getMinBuildHeight();
        this.maxYExclusive = level.getMaxBuildHeight();
        this.bedrock = block(Blocks.BEDROCK.defaultBlockState());
        this.stone = block(Blocks.STONE.defaultBlockState());
        this.grass = block(Blocks.GRASS_BLOCK.defaultBlockState());
        this.dirt = block(Blocks.DIRT.defaultBlockState());
        this.sand = block(Blocks.SAND.defaultBlockState());
        this.gravel = block(Blocks.GRAVEL.defaultBlockState());
        this.water = block(Blocks.WATER.defaultBlockState());
        this.air = DhApi.Delayed.wrapperFactory.getAirBlockStateWrapper();
    }

    private IDhApiBlockStateWrapper block(BlockState state) {
        return DhApi.Delayed.wrapperFactory.getBlockStateWrapper(new Object[] {state}, wrapper);
    }

    @Override
    public EDhApiWorldGeneratorReturnType getReturnType() {
        return EDhApiWorldGeneratorReturnType.API_DATA_SOURCES;
    }

    @Override
    public byte getLargestDataDetailLevel() {
        return largestDetail;
    }

    @Override
    public boolean runApiValidation() {
        return true;
    }

    @Override
    public void preGeneratorTaskStart() {
        DhWorldGenerator dh = dhGenerator;
        if (dh != null) {
            dh.preGeneratorTaskStart();
        }
    }

    @Override
    public void close() {
        logStats("close");
        DhWorldGenerator dh = dhGenerator;
        if (dh != null) {
            dh.close();
        }
    }

    private DhWorldGenerator dhGenerator() {
        DhWorldGenerator dh = dhGenerator;
        if (dh == null) {
            synchronized (this) {
                if (dhGenerator == null) {
                    IDhServerLevel level =
                            (IDhServerLevel) SharedApi.tryGetDhServerWorld().getLevel((ILevelWrapper) wrapper);
                    dhGenerator = new DhWorldGenerator(level);
                }
                dh = dhGenerator;
            }
        }
        return dh;
    }

    private void logEvery5s() {
        long now = System.nanoTime();
        long last = lastLog.get();
        if (now - last > LOG_EVERY_NANOS && lastLog.compareAndSet(last, now)) {
            logStats("running");
        }
    }

    @Override
    public CompletableFuture<Void> generateLod(
            int chunkPosMinX,
            int chunkPosMinZ,
            int lodPosX,
            int lodPosZ,
            byte detailLevel,
            IDhApiFullDataSource source,
            EDhApiDistantGeneratorMode generatorMode,
            ExecutorService pool,
            Consumer<IDhApiFullDataSource> resultConsumer) {
        long key = ((long) chunkPosMinX << 32) | (chunkPosMinZ & 0xFFFFFFFFL);
        boolean repeat = hybrid && detailLevel == 0 && !rustServed.add(key);
        if (!repeat) {
            lastNewTileNanos.set(System.nanoTime());
        } else if (System.nanoTime() - lastNewTileNanos.get() < QUIET_NANOS) {
            deferredFeatureCalls.incrementAndGet();
            repeat = false;
        }
        if (repeat) {
            long f = featureCalls.incrementAndGet();
            if (!featureServed.add(key)) {
                repeatFeatureCalls.incrementAndGet();
            }
            if (f <= 3) {
                DhSpike.LOGGER.info("[dhspike] second request #{} chunkMin=({}, {}) -> DH generator, mode={}",
                        f, chunkPosMinX, chunkPosMinZ, generatorMode);
            }
            long start = System.nanoTime();
            @SuppressWarnings("unchecked")
            CompletableFuture<Void> future = dhGenerator().generateLod(chunkPosMinX, chunkPosMinZ, lodPosX, lodPosZ,
                    detailLevel, source, generatorMode, pool, resultConsumer);
            return future.whenComplete((ok, error) -> {
                featureNanos.addAndGet(System.nanoTime() - start);
                if (error != null && failures.incrementAndGet() <= 3) {
                    DhSpike.LOGGER.error("[dhspike] DH generator failed", error);
                }
                logEvery5s();
            });
        }
        long n = calls.incrementAndGet();
        if (n <= 8) {
            DhSpike.LOGGER.info("[dhspike] generateLod #{} chunkMin=({}, {}) lodPos=({}, {}) detail={} width={} mode={}",
                    n, chunkPosMinX, chunkPosMinZ, lodPosX, lodPosZ, detailLevel,
                    source.getWidthInDataColumns(), generatorMode);
        }
        return CompletableFuture.runAsync(() -> {
            long start = System.nanoTime();
            try {
                fill(chunkPosMinX * 16, chunkPosMinZ * 16, detailLevel, source);
            } catch (RuntimeException e) {
                if (failures.incrementAndGet() <= 3) {
                    DhSpike.LOGGER.error("[dhspike] fill failed", e);
                }
                throw e;
            }
            fillNanos.addAndGet(System.nanoTime() - start);
            resultConsumer.accept(source);
            logEvery5s();
        }, pool);
    }

    private void fill(int originX, int originZ, byte detail, IDhApiFullDataSource source) {
        int width = source.getWidthInDataColumns();
        int step = 1 << detail;
        TethysWorld world = generator.world();
        int[] surface = new int[width * width];
        int[] waterTop = new int[width * width];
        byte[] material = new byte[width * width];
        if (detail == 0 && width % 16 == 0) {
            int[] s = new int[TethysWorld.CHUNK_COLUMNS];
            int[] w = new int[TethysWorld.CHUNK_COLUMNS];
            byte[] m = new byte[TethysWorld.CHUNK_COLUMNS];
            for (int cz = 0; cz < width / 16; cz++) {
                for (int cx = 0; cx < width / 16; cx++) {
                    world.fillChunk((originX >> 4) + cx, (originZ >> 4) + cz, s, w, m);
                    for (int z = 0; z < 16; z++) {
                        int to = (cz * 16 + z) * width + cx * 16;
                        System.arraycopy(s, z * 16, surface, to, 16);
                        System.arraycopy(w, z * 16, waterTop, to, 16);
                        System.arraycopy(m, z * 16, material, to, 16);
                    }
                }
            }
        } else {
            for (int z = 0; z < width; z++) {
                for (int x = 0; x < width; x++) {
                    TethysWorld.Column column = world.columnAt(originX + x * step, originZ + z * step);
                    surface[z * width + x] = column.surfaceY();
                    waterTop[z * width + x] = column.waterY();
                    material[z * width + x] = (byte) column.material();
                }
            }
        }

        // One biome lookup per 4x4 blocks (a biome quart), or per column once columns are that large.
        int perBiome = Math.max(1, 4 / step);
        int biomeWidth = (width + perBiome - 1) / perBiome;
        IDhApiBiomeWrapper[] biomeGrid = new IDhApiBiomeWrapper[biomeWidth * biomeWidth];
        for (int z = 0; z < width; z++) {
            for (int x = 0; x < width; x++) {
                int i = z * width + x;
                int b = (z / perBiome) * biomeWidth + x / perBiome;
                if (biomeGrid[b] == null) {
                    biomeGrid[b] = biome(originX + x * step, surface[i], originZ + z * step);
                }
                List<DhApiTerrainDataPoint> points = column(detail, surface[i], waterTop[i], material[i], biomeGrid[b]);
                if (hybrid) {
                    source.setApiDataPointColumn(x, z, EDhApiWorldGenerationStep.SURFACE, points);
                } else {
                    source.setApiDataPointColumn(x, z, points);
                }
            }
        }
        if (hybrid && detail == 0 && source instanceof FullDataSourceV2 internal) {
            internal.regenerateLeaf = true;
        }
        columns.addAndGet((long) width * width);
    }

    private IDhApiBiomeWrapper biome(int x, int y, int z) {
        Climate.Sampler current = sampler;
        if (current == null) {
            current = generator.spikeSampler();
            sampler = current;
        }
        Holder<Biome> holder = generator.getBiomeSource().getNoiseBiome(x >> 2, y >> 2, z >> 2, current);
        return biomes.computeIfAbsent(
                holder, h -> DhApi.Delayed.wrapperFactory.getBiomeWrapper(new Object[] {h}, wrapper));
    }

    /** Spans bottom to top, each {@code [bottom, top)}: bedrock, stone, the cap, water, air. */
    private List<DhApiTerrainDataPoint> column(byte detail, int surfaceY, int waterY, int material, IDhApiBiomeWrapper biome) {
        List<DhApiTerrainDataPoint> points = new ArrayList<>(6);
        int capBottom = Math.max(surfaceY - (CAP_DEPTH - 1), minY + 1);
        boolean wet = waterY > surfaceY;
        int floorSky = wet ? 0 : FULL_SKY;
        points.add(point(detail, 0, minY, minY + 1, bedrock, biome));
        if (capBottom > minY + 1) {
            points.add(point(detail, 0, minY + 1, capBottom, stone, biome));
        }
        switch (material) {
            case TethysWorld.SOIL -> {
                if (surfaceY > capBottom) {
                    points.add(point(detail, 0, capBottom, surfaceY, dirt, biome));
                }
                points.add(point(detail, floorSky, surfaceY, surfaceY + 1, grass, biome));
            }
            case TethysWorld.SAND ->
                points.add(point(detail, floorSky, capBottom, surfaceY + 1, sand, biome));
            case TethysWorld.GRAVEL ->
                points.add(point(detail, floorSky, capBottom, surfaceY + 1, gravel, biome));
            default -> throw new IllegalStateException("unknown Tethys material code " + material);
        }
        int top = surfaceY + 1;
        if (wet) {
            points.add(point(detail, FULL_SKY, top, waterY + 1, water, biome));
            top = waterY + 1;
        }
        if (top < maxYExclusive) {
            points.add(point(detail, FULL_SKY, top, maxYExclusive, air, biome));
        }
        return points;
    }

    private DhApiTerrainDataPoint point(
            byte detail, int sky, int bottom, int top, IDhApiBlockStateWrapper block, IDhApiBiomeWrapper biome) {
        int base = yRelative ? minY : 0;
        return DhApiTerrainDataPoint.create(detail, 0, sky, bottom - base, top - base, block, biome);
    }

    private void logStats(String when) {
        long n = calls.get();
        long cols = columns.get();
        double fillMs = fillNanos.get() / 1e6;
        double wallS = (System.nanoTime() - startNanos) / 1e9;
        DhSpike.LOGGER.info(
                "[dhspike] stats {}: calls={} columns={} failures={} fillMs={} msPerCall={} wallS={} biomes={}"
                        + " featureCalls={} featureMsPerCall={} repeatFeatureCalls={} deferred={}",
                when, n, cols, failures.get(), Math.round(fillMs),
                n == 0 ? 0 : Math.round(fillMs / n * 100.0) / 100.0, Math.round(wallS), biomes.size(),
                featureCalls.get(),
                featureCalls.get() == 0 ? 0 : Math.round(featureNanos.get() / 1e6 / featureCalls.get()),
                repeatFeatureCalls.get(), deferredFeatureCalls.get());
    }
}
