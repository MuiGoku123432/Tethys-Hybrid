package dev.tethys;

import com.mojang.serialization.MapCodec;
import dev.tethys.nativebridge.TethysEngineException;
import dev.tethys.nativebridge.TethysOldSaveException;
import dev.tethys.nativebridge.TethysPanicException;
import dev.tethys.nativebridge.TethysWorld;
import java.util.List;
import java.util.function.Supplier;
import net.minecraft.core.BlockPos;
import net.minecraft.core.registries.Registries;
import net.minecraft.network.chat.Component;
import net.minecraft.server.MinecraftServer;
import net.minecraft.server.level.ServerLevel;
import net.minecraft.server.level.ServerPlayer;
import net.minecraft.world.level.Level;
import net.minecraft.world.level.chunk.ChunkGenerator;
import net.minecraft.world.level.dimension.LevelStem;
import net.minecraft.world.level.storage.LevelResource;
import net.neoforged.bus.api.IEventBus;
import net.neoforged.fml.ModContainer;
import net.neoforged.fml.common.Mod;
import net.neoforged.fml.loading.FMLPaths;
import net.neoforged.neoforge.common.NeoForge;
import net.neoforged.neoforge.event.level.LevelEvent;
import net.neoforged.neoforge.event.server.ServerAboutToStartEvent;
import net.neoforged.neoforge.event.server.ServerStoppedEvent;
import net.neoforged.neoforge.event.tick.ServerTickEvent;
import net.neoforged.neoforge.registries.DeferredRegister;
import org.slf4j.Logger;
import org.slf4j.LoggerFactory;

/**
 * Mod entry. Registers the chunk generator codec and binds a native world to every Tethys generator
 * when a logical server starts. The world opens in {@code LevelEvent.Load} of the overworld, once the
 * loading screen is up; each second the server points the background region builder at every
 * overworld player and logs its state (D-10, D-15). Nothing here loads the native library before
 * that.
 */
@Mod(Tethys.MOD_ID)
public final class Tethys {
    public static final String MOD_ID = "tethys";

    private static final Logger LOGGER = LoggerFactory.getLogger(Tethys.class);

    /** Dev only: a JSON object that replaces the generator's {@code overrides}; see {@code onServerAboutToStart}. */
    private static final String OVERRIDES_PROPERTY = "tethys.overrides";

    /** Ticks between two samples of the players and the builder: one second. */
    private static final int SAMPLE_TICKS = 20;

    /**
     * Blocks around the spawn whose regions are built before the player joins (D-02): a 32-chunk view
     * distance is 512 blocks, and regions are 12,288 blocks wide, so this is one to four regions.
     */
    private static final int SPAWN_WARM_RADIUS_BLOCKS = 512;

    private static final double BYTES_PER_GIB = 1024.0 * 1024.0 * 1024.0;

    /** Logs the builder's state; made when a server starts, dropped when it stops. */
    private static volatile BuilderMonitor monitor;

    private static final DeferredRegister<MapCodec<? extends ChunkGenerator>> GENERATORS =
            DeferredRegister.create(Registries.CHUNK_GENERATOR, MOD_ID);

    static {
        GENERATORS.register("tethys", () -> TethysChunkGenerator.CODEC);
    }

    public Tethys(IEventBus modBus, ModContainer container) {
        GENERATORS.register(modBus);
        NeoForge.EVENT_BUS.addListener(Tethys::onServerAboutToStart);
        NeoForge.EVENT_BUS.addListener(Tethys::onLevelLoad);
        NeoForge.EVENT_BUS.addListener(Tethys::onServerTick);
        NeoForge.EVENT_BUS.addListener(Tethys::onServerStopped);
        NeoForge.EVENT_BUS.addListener(Tethys::onCreateSpawnPosition);
        if (System.getProperty("tethys.probe.out") != null) {
            dev.tethys.probe.TethysProbe.register();
        }
    }

    /**
     * Binds the engine the way TerraBlender initialises its levels: from the level-stem registry. Only
     * constructs the world; the client is in a busy-wait loop here, so nothing is opened (the world
     * opens in {@link #onLevelLoad}).
     *
     * <p>The system property {@code tethys.overrides} (dev runs only, e.g. the probe's smaller world;
     * %22 stands for the JSON double quote) replaces the generator's overrides. The world pin
     * refuses a save made with other overrides, so a dev override cannot silently change an existing
     * world.
     */
    private static void onServerAboutToStart(ServerAboutToStartEvent event) {
        var server = event.getServer();
        long seed = server.getWorldData().worldGenOptions().seed();
        String devOverrides = System.getProperty(OVERRIDES_PROPERTY);
        if (devOverrides != null) {
            // Run-configuration argument files swallow quote characters, so the property writes the JSON
            // double quote as %22.
            devOverrides = devOverrides.replace("%22", "\"");
            LOGGER.warn("Tethys dev override active: {} = {} replaces the world's parameters", OVERRIDES_PROPERTY,
                    devOverrides);
        }
        monitor = new BuilderMonitor(new BuilderMonitor.Sink() {
            @Override
            public void info(String message) {
                LOGGER.info(message);
            }

            @Override
            public void warn(String message) {
                LOGGER.warn(message);
            }

            @Override
            public void error(String message) {
                LOGGER.error(message);
            }
        });
        for (LevelStem stem : server.registryAccess().registryOrThrow(Registries.LEVEL_STEM)) {
            if (stem.generator() instanceof TethysChunkGenerator generator) {
                generator.bind(new TethysWorld(
                        FMLPaths.GAMEDIR.get(),
                        seed,
                        server.getWorldPath(LevelResource.ROOT).resolve("tethys"),
                        devOverrides != null ? devOverrides : generator.overridesJson(),
                        generator.columnSettings()), seed);
            }
        }
    }

    /**
     * Opens the world when the overworld loads: this fires inside {@code MinecraftServer.createLevels},
     * after the loading screen is up, so a creation of minutes shows a screen and not a frozen window.
     * A reopened world is already initialised and will not fire {@code CreateSpawnPosition}, so its
     * spawn regions are built here; a new world builds them in {@link #onCreateSpawnPosition}. An
     * open that fails stops the server start with a translated message ({@link #guarded}).
     */
    private static void onLevelLoad(LevelEvent.Load event) {
        if (event.getLevel() instanceof ServerLevel level
                && level.dimension() == Level.OVERWORLD
                && level.getChunkSource().getGenerator() instanceof TethysChunkGenerator generator) {
            TethysWorld world = generator.world();
            long start = System.nanoTime();
            guarded(() -> {
                world.open();
                return null;
            });
            long peak = TethysWorld.peakResidentBytes();
            LOGGER.info("Tethys world opened in {} s, peak resident {} GiB",
                    (System.nanoTime() - start) / 1_000_000_000L,
                    peak < 0 ? "unknown" : String.format("%.1f", peak / BYTES_PER_GIB));
            if (level.getServer().getWorldData().overworldData().isInitialized()) {
                BlockPos spawn = level.getSharedSpawnPos();
                warmSpawn(world, spawn.getX(), spawn.getZ());
            }
        }
    }

    /** Builds the regions around the spawn before the player joins and logs how long that took. */
    private static void warmSpawn(TethysWorld world, int x, int z) {
        long start = System.nanoTime();
        guarded(() -> {
            world.warm(x, z, SPAWN_WARM_RADIUS_BLOCKS);
            return null;
        });
        LOGGER.info("Tethys spawn regions built in {} s", (System.nanoTime() - start) / 1_000_000_000L);
    }

    /**
     * Runs an engine call and turns its failure into the one exception the vanilla server-start path
     * reports (a crash report): a save of the per-continent version says so ({@code tethys.error.old_save}),
     * any other engine failure says creation failed ({@code tethys.error.create_failed}). The full
     * cause goes to the log. There is no screen of our own.
     */
    private static <T> T guarded(Supplier<T> call) {
        try {
            return call.get();
        } catch (TethysOldSaveException e) {
            LOGGER.error("Tethys cannot open this world: it was made by the per-continent version", e);
            throw new IllegalStateException(text("tethys.error.old_save"), e);
        } catch (TethysEngineException | TethysPanicException e) {
            LOGGER.error("Tethys world creation failed", e);
            throw new IllegalStateException(text("tethys.error.create_failed"), e);
        }
    }

    /**
     * The player-facing text for {@code key}. On a dedicated server, which loads no mod language file,
     * this is the key itself, never hard-coded English.
     */
    private static String text(String key) {
        return Component.translatable(key).getString();
    }

    /**
     * On the first tick and then once a second: points the builder at every overworld player (D-10, the
     * last foci stay when none is online) and logs the builder's state.
     */
    private static void onServerTick(ServerTickEvent.Post event) {
        MinecraftServer server = event.getServer();
        long tick = server.getTickCount();
        BuilderMonitor current = monitor;
        ServerLevel overworld = server.overworld();
        if (current == null || (tick % SAMPLE_TICKS != 0 && tick != 1) || overworld == null
                || !(overworld.getChunkSource().getGenerator() instanceof TethysChunkGenerator generator)) {
            return;
        }
        TethysWorld world = generator.world();
        if (!world.isOpen()) {
            return;
        }
        List<ServerPlayer> players = overworld.players();
        if (!players.isEmpty()) {
            int[] xz = new int[players.size() * 2];
            for (int i = 0; i < players.size(); i++) {
                xz[2 * i] = players.get(i).getBlockX();
                xz[2 * i + 1] = players.get(i).getBlockZ();
            }
            world.setFoci(xz);
        }
        current.observe(world.builderState(), tick);
    }

    /**
     * Spawn comes from the engine (D-14): a dry, gentle soil column on the continent nearest the world
     * centre (a landmass of at least 40,000 km2). The regions around it are built here, with the
     * loading screen's spawn stage, so the player joins on terrain that is already there (D-02). Fires
     * for a new world only; a reopened world keeps its shared spawn and is warmed in {@link #onLevelLoad}.
     */
    private static void onCreateSpawnPosition(LevelEvent.CreateSpawnPosition event) {
        if (event.getLevel() instanceof ServerLevel level
                && level.getChunkSource().getGenerator() instanceof TethysChunkGenerator generator) {
            TethysWorld world = generator.world();
            TethysWorld.Spawn spawn = guarded(world::findSpawn);
            event.getSettings().setSpawn(new BlockPos(spawn.x(), spawn.y(), spawn.z()), 0.0F);
            warmSpawn(world, spawn.x(), spawn.z());
            event.setCanceled(true);
        }
    }

    /** Closes the native engines; the server has stopped using them. */
    private static void onServerStopped(ServerStoppedEvent event) {
        monitor = null;
        for (LevelStem stem : event.getServer().registryAccess().registryOrThrow(Registries.LEVEL_STEM)) {
            if (stem.generator() instanceof TethysChunkGenerator generator) {
                generator.unbind();
            }
        }
    }
}
