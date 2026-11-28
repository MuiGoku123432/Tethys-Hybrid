package dev.tethys;

import com.mojang.serialization.Codec;
import com.mojang.serialization.MapCodec;
import com.mojang.serialization.codecs.RecordCodecBuilder;
import dev.tethys.nativebridge.TethysWorld;
import dev.tethys.spike.SpikeClimate;
import java.util.concurrent.CompletableFuture;
import net.minecraft.Util;
import net.minecraft.core.Holder;
import net.minecraft.server.level.WorldGenRegion;
import net.minecraft.world.level.LevelHeightAccessor;
import net.minecraft.world.level.NoiseColumn;
import net.minecraft.world.level.StructureManager;
import net.minecraft.world.level.biome.BiomeManager;
import net.minecraft.world.level.biome.BiomeResolver;
import net.minecraft.world.level.biome.BiomeSource;
import net.minecraft.world.level.biome.Climate;
import net.minecraft.world.level.block.Blocks;
import net.minecraft.world.level.block.state.BlockState;
import net.minecraft.world.level.chunk.ChunkAccess;
import net.minecraft.world.level.chunk.ChunkGenerator;
import net.minecraft.world.level.chunk.LevelChunkSection;
import net.minecraft.world.level.levelgen.BelowZeroRetrogen;
import net.minecraft.world.level.levelgen.GenerationStep;
import net.minecraft.world.level.levelgen.Heightmap;
import net.minecraft.world.level.levelgen.NoiseBasedChunkGenerator;
import net.minecraft.world.level.levelgen.NoiseGeneratorSettings;
import net.minecraft.world.level.levelgen.NoiseSettings;
import net.minecraft.world.level.levelgen.RandomState;
import net.minecraft.world.level.levelgen.blending.Blender;

/**
 * Chunk generator whose blocks come from the Rust column function through one {@link TethysWorld}
 * call per chunk. It extends {@link NoiseBasedChunkGenerator} so TerraBlender and {@code ChunkMap}
 * treat it like a vanilla noise generator, and bypasses the noise fill, surface rules and carvers.
 */
public final class TethysChunkGenerator extends NoiseBasedChunkGenerator {
    /** Metres of terrain per block of height unless the world says otherwise. */
    public static final double DEFAULT_VERTICAL_M_PER_BLOCK = 5.0;

    /** Written to level.dat: the four fields are the per-world chunk-time settings (D-08). */
    public static final MapCodec<TethysChunkGenerator> CODEC = RecordCodecBuilder.mapCodec(instance -> instance
            .group(
                    BiomeSource.CODEC.fieldOf("biome_source").forGetter(TethysChunkGenerator::getBiomeSource),
                    NoiseGeneratorSettings.CODEC.fieldOf("settings").forGetter(TethysChunkGenerator::generatorSettings),
                    Codec.doubleRange(1.0, 100.0)
                            .optionalFieldOf("vertical_m_per_block", DEFAULT_VERTICAL_M_PER_BLOCK)
                            .forGetter(TethysChunkGenerator::verticalMPerBlock),
                    Codec.STRING.optionalFieldOf("overrides", "{}").forGetter(TethysChunkGenerator::overridesJson))
            .apply(instance, instance.stable(TethysChunkGenerator::new)));

    /** Block states, resolved on first use so loading this class never touches the block registry. */
    private static final class States {
        static final BlockState BEDROCK = Blocks.BEDROCK.defaultBlockState();
        static final BlockState STONE = Blocks.STONE.defaultBlockState();
        static final BlockState GRASS = Blocks.GRASS_BLOCK.defaultBlockState();
        static final BlockState DIRT = Blocks.DIRT.defaultBlockState();
        static final BlockState SAND = Blocks.SAND.defaultBlockState();
        static final BlockState GRAVEL = Blocks.GRAVEL.defaultBlockState();
        static final BlockState WATER = Blocks.WATER.defaultBlockState();
        static final BlockState AIR = Blocks.AIR.defaultBlockState();
    }

    /** Blocks in the soil, sand or gravel cap, the top block included. */
    private static final int CAP_DEPTH = 4;

    private final double verticalMPerBlock;
    private final String overridesJson;
    private volatile TethysWorld world;
    private volatile long seed;

    public TethysChunkGenerator(
            BiomeSource biomeSource,
            Holder<NoiseGeneratorSettings> settings,
            double verticalMPerBlock,
            String overridesJson) {
        super(biomeSource, settings);
        this.verticalMPerBlock = verticalMPerBlock;
        this.overridesJson = overridesJson;
    }

    public double verticalMPerBlock() {
        return verticalMPerBlock;
    }

    public String overridesJson() {
        return overridesJson;
    }

    /**
     * Sea level and heights come from the referenced noise settings, so the datapack and the native
     * column function read one value (Pitfall 7).
     */
    public TethysWorld.Settings columnSettings() {
        NoiseGeneratorSettings noise = generatorSettings().value();
        NoiseSettings limits = noise.noiseSettings();
        return new TethysWorld.Settings(
                verticalMPerBlock, noise.seaLevel(), limits.minY(), limits.minY() + limits.height() - 1);
    }

    /** Attaches the engine and the world seed for this server; closes one bound earlier. */
    public void bind(TethysWorld newWorld, long worldSeed) {
        TethysWorld previous = world;
        seed = worldSeed;
        world = newWorld;
        if (previous != null && previous != newWorld) {
            previous.close();
        }
    }

    /** Closes and detaches the engine. */
    public void unbind() {
        TethysWorld previous = world;
        world = null;
        if (previous != null) {
            previous.close();
        }
    }

    /** The bound engine; fails loudly where no server has bound one (a physical client). */
    public TethysWorld world() {
        TethysWorld current = world;
        if (current == null) {
            throw new IllegalStateException("Tethys generator used before server bind");
        }
        return current;
    }

    @Override
    protected MapCodec<? extends ChunkGenerator> codec() {
        return CODEC;
    }

    /**
     * BIO-01 spike (D-16): chunk biomes come from the standard multi-noise source fed a climate sampler
     * over the real column heights, so TerraBlender's hook on that source sees it. Structure and
     * {@code /locate biome} checks still read the noise router (Phase 4 moves the climate there).
     */
    @Override
    public CompletableFuture<ChunkAccess> createBiomes(
            RandomState randomState, Blender blender, StructureManager structures, ChunkAccess chunk) {
        return CompletableFuture.supplyAsync(Util.wrapThreadWithTaskName("tethys_biomes", () -> {
            int[] surfaceY = new int[TethysWorld.CHUNK_COLUMNS];
            int minX = chunk.getPos().getMinBlockX();
            int minZ = chunk.getPos().getMinBlockZ();
            world().fillChunk(chunk.getPos().x, chunk.getPos().z, surfaceY,
                    new int[TethysWorld.CHUNK_COLUMNS], new byte[TethysWorld.CHUNK_COLUMNS]);
            SpikeClimate.ColumnSource source = (x, z) -> {
                int dx = x - minX;
                int dz = z - minZ;
                if (dx >= 0 && dx < 16 && dz >= 0 && dz < 16) {
                    return surfaceY[dz * 16 + dx];
                }
                return world().columnAt(x, z).surfaceY();
            };
            BiomeResolver resolver =
                    BelowZeroRetrogen.getBiomeResolver(blender.getBiomeResolver(getBiomeSource()), chunk);
            chunk.fillBiomesFromNoise(resolver, SpikeClimate.sampler(source, seed, columnSettings().seaLevelY()));
            return chunk;
        }), Util.backgroundExecutor());
    }

    /**
     * The spike sampler over {@code columnNow}: biome sampling for distant terrain (Distant Horizons
     * tiles, the TethysVoxy add-on's tints) and the probe's biome grid. It never waits for a region
     * build, so over an unbuilt region it reads the broad pass. {@link #createBiomes} keeps its own
     * exact sampler: real chunks still wait.
     */
    public Climate.Sampler spikeSampler() {
        TethysWorld current = world();
        return SpikeClimate.sampler((x, z) -> current.columnNow(x, z).surfaceY(), seed, columnSettings().seaLevelY());
    }

    @Override
    public CompletableFuture<ChunkAccess> fillFromNoise(
            Blender blender, RandomState randomState, StructureManager structures, ChunkAccess chunk) {
        return CompletableFuture.supplyAsync(Util.wrapThreadWithTaskName("tethys_fill", () -> fill(chunk)),
                Util.backgroundExecutor());
    }

    private ChunkAccess fill(ChunkAccess chunk) {
        int[] surfaceY = new int[TethysWorld.CHUNK_COLUMNS];
        int[] waterY = new int[TethysWorld.CHUNK_COLUMNS];
        byte[] material = new byte[TethysWorld.CHUNK_COLUMNS];
        int cx = chunk.getPos().x;
        int cz = chunk.getPos().z;
        world().fillChunk(cx, cz, surfaceY, waterY, material);

        int minY = chunk.getMinBuildHeight();
        LevelChunkSection[] sections = chunk.getSections();
        for (LevelChunkSection section : sections) {
            section.acquire();
        }
        try {
            Heightmap oceanFloor = chunk.getOrCreateHeightmapUnprimed(Heightmap.Types.OCEAN_FLOOR_WG);
            Heightmap worldSurface = chunk.getOrCreateHeightmapUnprimed(Heightmap.Types.WORLD_SURFACE_WG);
            for (int z = 0; z < 16; z++) {
                for (int x = 0; x < 16; x++) {
                    int index = z * 16 + x;
                    int surface = surfaceY[index];
                    int water = waterY[index];
                    int code = material[index];
                    int top = Math.max(surface, water);
                    for (int y = minY; y <= top; y++) {
                        BlockState state = blockAt(y, minY, surface, water, code);
                        sections[chunk.getSectionIndex(y)].setBlockState(x, y & 15, z, state, false);
                    }
                    oceanFloor.update(x, surface, z, blockAt(surface, minY, surface, water, code));
                    worldSurface.update(x, top, z, blockAt(top, minY, surface, water, code));
                }
            }
        } finally {
            for (LevelChunkSection section : sections) {
                section.release();
            }
        }
        return chunk;
    }

    /**
     * The block at {@code y} in a column: bedrock at {@code minY}, stone, the material cap, then water
     * up to {@code waterY}, then air. Both the chunk fill and {@link #getBaseColumn} use this.
     */
    private static BlockState blockAt(int y, int minY, int surfaceY, int waterY, int material) {
        if (y == minY) {
            return States.BEDROCK;
        }
        if (y > surfaceY) {
            return y <= waterY ? States.WATER : States.AIR;
        }
        int capBottom = Math.max(surfaceY - (CAP_DEPTH - 1), minY + 1);
        if (y < capBottom) {
            return States.STONE;
        }
        return switch (material) {
            case TethysWorld.SOIL -> y == surfaceY ? States.GRASS : States.DIRT;
            case TethysWorld.SAND -> States.SAND;
            case TethysWorld.GRAVEL -> States.GRAVEL;
            default -> throw new IllegalStateException("unknown Tethys material code " + material);
        };
    }

    @Override
    public int getBaseHeight(
            int x, int z, Heightmap.Types type, LevelHeightAccessor level, RandomState randomState) {
        TethysWorld.Column column = world().columnAt(x, z);
        return switch (type) {
            case OCEAN_FLOOR_WG, OCEAN_FLOOR -> column.surfaceY() + 1;
            default -> Math.max(column.surfaceY(), column.waterY()) + 1;
        };
    }

    @Override
    public NoiseColumn getBaseColumn(int x, int z, LevelHeightAccessor level, RandomState randomState) {
        TethysWorld.Column column = world().columnAt(x, z);
        int minY = level.getMinBuildHeight();
        BlockState[] states = new BlockState[level.getHeight()];
        for (int i = 0; i < states.length; i++) {
            states[i] = blockAt(minY + i, minY, column.surfaceY(), column.waterY(), column.material());
        }
        return new NoiseColumn(minY, states);
    }

    @Override
    public void buildSurface(
            WorldGenRegion region, StructureManager structures, RandomState randomState, ChunkAccess chunk) {
        // D-10: no surface rules; the column function already placed every block.
    }

    @Override
    public void applyCarvers(
            WorldGenRegion region,
            long seed,
            RandomState randomState,
            BiomeManager biomeManager,
            StructureManager structures,
            ChunkAccess chunk,
            GenerationStep.Carving step) {
        // D-10: carvers are off.
    }
}
