package dev.tethys.dh;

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
 * Fills Distant Horizons 64x64-column tiles from {@link TethysWorld#fillChunkLod}, with no chunk generation.
 *
 * <p>A tile never waits for a region build: where a region is built its columns are exact, elsewhere they
 * come from the broad pass. A tile filled partly from the broad pass is marked so DH asks for it again
 * (when DH's internals allow it), and the repeat fill reads the region once it is built.
 *
 * <p>With the features pass on, the first request for a tile is answered from Rust and the tile is
 * marked for a second pass; DH's repeat request then goes to DH's own generator, which runs the normal
 * chunk pipeline (trees and other features, no structures) and replaces the bare tile. That pass is real
 * chunk generation, which does wait for regions.
 */
final class RustLodGenerator implements IDhApiWorldGenerator {
    /** note: same cap depth and layering as TethysChunkGenerator.blockAt, which is private; a copy. */
    private static final int CAP_DEPTH = 4;

    private static final int FULL_SKY = 15;
    private static final int BIOME_STEP = 4;
    private static final long LOG_EVERY_NANOS = 60_000_000_000L;

    /**
     * A feature tile costs several hundred ms against about 2 ms for a Rust tile, and started at once
     * the feature jobs take DH's worker slots. So a repeat request is answered from Rust again (the tile
     * stays marked) until no new tile has been asked for in this long.
     */
    private static final long QUIET_NANOS = 3_000_000_000L;

    private final IDhApiLevelWrapper wrapper;
    private final TethysChunkGenerator generator;
    private final boolean featuresPass;
    private final boolean reRequest;
    private final int minY;
    private final int maxYExclusive;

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

    /** Tiles already answered from Rust in this session; held in memory only. */
    private final Set<Long> rustServed = ConcurrentHashMap.newKeySet();
    private final AtomicLong lastNewTileNanos = new AtomicLong(System.nanoTime());
    private volatile IDhApiWorldGenerator dhGenerator;

    private final AtomicLong rustTiles = new AtomicLong();
    private final AtomicLong featureTiles = new AtomicLong();
    private final AtomicLong coarseTiles = new AtomicLong();
    private final AtomicLong failures = new AtomicLong();
    private final AtomicLong lastLog = new AtomicLong(System.nanoTime());

    /**
     * @param reRequest whether DH's internals can mark a tile for a repeat request, which a tile filled
     *     partly from the broad pass needs to be filled again from its built region
     */
    RustLodGenerator(IDhApiLevelWrapper wrapper, ServerLevel level, TethysChunkGenerator generator,
            boolean featuresPass, boolean reRequest) {
        this.wrapper = wrapper;
        this.generator = generator;
        this.featuresPass = featuresPass;
        this.reRequest = reRequest;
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

    /** Block detail only: DH builds the coarser levels by down-sampling these tiles. */
    @Override
    public byte getLargestDataDetailLevel() {
        return 0;
    }

    @Override
    public boolean runApiValidation() {
        return false;
    }

    @Override
    public void preGeneratorTaskStart() {
        IDhApiWorldGenerator dh = dhGenerator;
        if (dh != null) {
            dh.preGeneratorTaskStart();
        }
    }

    @Override
    public void close() {
        logStats();
        IDhApiWorldGenerator dh = dhGenerator;
        if (dh != null) {
            dh.close();
        }
    }

    private IDhApiWorldGenerator dhGenerator() {
        IDhApiWorldGenerator dh = dhGenerator;
        if (dh == null) {
            synchronized (this) {
                if (dhGenerator == null) {
                    dhGenerator = DhInternals.dhGenerator(wrapper);
                }
                dh = dhGenerator;
            }
        }
        return dh;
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
        if (detailLevel != 0 || source.getWidthInDataColumns() % 16 != 0) {
            throw new IllegalArgumentException("Tethys fills block-detail tiles of whole chunks only, got detail "
                    + detailLevel + " width " + source.getWidthInDataColumns());
        }
        if (featuresPass && secondPassDue(chunkPosMinX, chunkPosMinZ)) {
            featureTiles.incrementAndGet();
            return dhGenerator()
                    .generateLod(chunkPosMinX, chunkPosMinZ, lodPosX, lodPosZ, detailLevel, source, generatorMode,
                            pool, resultConsumer)
                    .whenComplete((ok, error) -> {
                        if (error != null && failures.incrementAndGet() <= 3) {
                            TethysDh.LOGGER.error("[tethys-dh] DH features pass failed", error);
                        }
                        logEveryMinute();
                    });
        }
        return CompletableFuture.runAsync(() -> {
            try {
                fill(chunkPosMinX, chunkPosMinZ, source);
            } catch (RuntimeException e) {
                if (failures.incrementAndGet() <= 3) {
                    TethysDh.LOGGER.error("[tethys-dh] terrain fill failed", e);
                }
                throw e;
            }
            rustTiles.incrementAndGet();
            resultConsumer.accept(source);
            logEveryMinute();
        }, pool);
    }

    /** True when this tile has had its Rust pass and no new tile has been asked for lately. */
    private boolean secondPassDue(int chunkPosMinX, int chunkPosMinZ) {
        long key = ((long) chunkPosMinX << 32) | (chunkPosMinZ & 0xFFFFFFFFL);
        long now = System.nanoTime();
        if (rustServed.add(key)) {
            lastNewTileNanos.set(now);
            return false;
        }
        return now - lastNewTileNanos.get() >= QUIET_NANOS;
    }

    private void fill(int chunkMinX, int chunkMinZ, IDhApiFullDataSource source) {
        int width = source.getWidthInDataColumns();
        TethysWorld world = generator.world();
        int[] surface = new int[width * width];
        int[] waterTop = new int[width * width];
        byte[] material = new byte[width * width];
        int[] s = new int[TethysWorld.CHUNK_COLUMNS];
        int[] w = new int[TethysWorld.CHUNK_COLUMNS];
        byte[] m = new byte[TethysWorld.CHUNK_COLUMNS];
        boolean exact = true;
        for (int cz = 0; cz < width / 16; cz++) {
            for (int cx = 0; cx < width / 16; cx++) {
                exact &= world.fillChunkLod(chunkMinX + cx, chunkMinZ + cz, s, w, m);
                for (int z = 0; z < 16; z++) {
                    int to = (cz * 16 + z) * width + cx * 16;
                    System.arraycopy(s, z * 16, surface, to, 16);
                    System.arraycopy(w, z * 16, waterTop, to, 16);
                    System.arraycopy(m, z * 16, material, to, 16);
                }
            }
        }

        // One biome lookup per 4x4 blocks (a biome quart).
        int originX = chunkMinX * 16;
        int originZ = chunkMinZ * 16;
        int biomeWidth = (width + BIOME_STEP - 1) / BIOME_STEP;
        IDhApiBiomeWrapper[] biomeGrid = new IDhApiBiomeWrapper[biomeWidth * biomeWidth];
        for (int z = 0; z < width; z++) {
            for (int x = 0; x < width; x++) {
                int i = z * width + x;
                int b = (z / BIOME_STEP) * biomeWidth + x / BIOME_STEP;
                if (biomeGrid[b] == null) {
                    biomeGrid[b] = biome(originX + x, surface[i], originZ + z);
                }
                List<DhApiTerrainDataPoint> points = column(surface[i], waterTop[i], material[i], biomeGrid[b]);
                if (featuresPass) {
                    source.setApiDataPointColumn(x, z, EDhApiWorldGenerationStep.SURFACE, points);
                } else {
                    source.setApiDataPointColumn(x, z, points);
                }
            }
        }
        if (featuresPass) {
            DhInternals.requestSecondPass(source);
        } else if (!exact && reRequest) {
            coarseTiles.incrementAndGet();
            DhInternals.requestSecondPass(source);
        }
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
    private List<DhApiTerrainDataPoint> column(int surfaceY, int waterY, int material, IDhApiBiomeWrapper biome) {
        List<DhApiTerrainDataPoint> points = new ArrayList<>(6);
        int capBottom = Math.max(surfaceY - (CAP_DEPTH - 1), minY + 1);
        boolean wet = waterY > surfaceY;
        int floorSky = wet ? 0 : FULL_SKY;
        points.add(point(0, minY, minY + 1, bedrock, biome));
        if (capBottom > minY + 1) {
            points.add(point(0, minY + 1, capBottom, stone, biome));
        }
        switch (material) {
            case TethysWorld.SOIL -> {
                if (surfaceY > capBottom) {
                    points.add(point(0, capBottom, surfaceY, dirt, biome));
                }
                points.add(point(floorSky, surfaceY, surfaceY + 1, grass, biome));
            }
            case TethysWorld.SAND -> points.add(point(floorSky, capBottom, surfaceY + 1, sand, biome));
            case TethysWorld.GRAVEL -> points.add(point(floorSky, capBottom, surfaceY + 1, gravel, biome));
            default -> throw new IllegalStateException("unknown Tethys material code " + material);
        }
        int top = surfaceY + 1;
        if (wet) {
            points.add(point(FULL_SKY, top, waterY + 1, water, biome));
            top = waterY + 1;
        }
        if (top < maxYExclusive) {
            points.add(point(FULL_SKY, top, maxYExclusive, air, biome));
        }
        return points;
    }

    /**
     * DH stores the Y of data-source points as given, in an unsigned field, so they must be relative to
     * the level's min build height: world Y -63 passed as is renders as 4033.
     */
    private DhApiTerrainDataPoint point(int sky, int bottom, int top, IDhApiBlockStateWrapper block, IDhApiBiomeWrapper biome) {
        return DhApiTerrainDataPoint.create((byte) 0, 0, sky, bottom - minY, top - minY, block, biome);
    }

    private void logEveryMinute() {
        long now = System.nanoTime();
        long last = lastLog.get();
        if (now - last > LOG_EVERY_NANOS && lastLog.compareAndSet(last, now)) {
            logStats();
        }
    }

    private void logStats() {
        TethysDh.LOGGER.info("[tethys-dh] tiles from Rust: {}, tiles redone with features: {},"
                + " tiles asked for again after a broad-pass fill: {}, failures: {}",
                rustTiles.get(), featureTiles.get(), coarseTiles.get(), failures.get());
    }
}
