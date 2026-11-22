package dev.tethys;

import com.mojang.serialization.MapCodec;
import dev.tethys.nativebridge.TethysWorld;
import net.minecraft.core.BlockPos;
import net.minecraft.core.registries.Registries;
import net.minecraft.server.level.ServerLevel;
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
import net.neoforged.neoforge.registries.DeferredRegister;

/**
 * Mod entry. Registers the chunk generator codec and binds a native world to every Tethys generator
 * when a logical server starts. Nothing here loads the native library (D-02).
 */
@Mod(Tethys.MOD_ID)
public final class Tethys {
    public static final String MOD_ID = "tethys";

    private static final DeferredRegister<MapCodec<? extends ChunkGenerator>> GENERATORS =
            DeferredRegister.create(Registries.CHUNK_GENERATOR, MOD_ID);

    static {
        GENERATORS.register("tethys", () -> TethysChunkGenerator.CODEC);
    }

    public Tethys(IEventBus modBus, ModContainer container) {
        GENERATORS.register(modBus);
        NeoForge.EVENT_BUS.addListener(Tethys::onServerAboutToStart);
        NeoForge.EVENT_BUS.addListener(Tethys::onServerStopped);
        NeoForge.EVENT_BUS.addListener(Tethys::onCreateSpawnPosition);
        if (System.getProperty("tethys.probe.out") != null) {
            dev.tethys.probe.TethysProbe.register();
        }
    }

    /** Binds the engine the way TerraBlender initialises its levels: from the level-stem registry. */
    private static void onServerAboutToStart(ServerAboutToStartEvent event) {
        var server = event.getServer();
        long seed = server.getWorldData().worldGenOptions().seed();
        for (LevelStem stem : server.registryAccess().registryOrThrow(Registries.LEVEL_STEM)) {
            if (stem.generator() instanceof TethysChunkGenerator generator) {
                generator.bind(new TethysWorld(
                        FMLPaths.GAMEDIR.get(),
                        seed,
                        server.getWorldPath(LevelResource.ROOT).resolve("tethys"),
                        generator.overridesJson(),
                        generator.columnSettings()), seed);
            }
        }
    }

    /**
     * Spawn comes from the engine (D-14): a dry soil column on continent (0, 0). Asking for it also
     * simulates that continent before the first chunks, so the one-off cost lands at world creation.
     */
    private static void onCreateSpawnPosition(LevelEvent.CreateSpawnPosition event) {
        if (event.getLevel() instanceof ServerLevel level
                && level.getChunkSource().getGenerator() instanceof TethysChunkGenerator generator) {
            TethysWorld.Spawn spawn = generator.world().findSpawn();
            event.getSettings().setSpawn(new BlockPos(spawn.x(), spawn.y(), spawn.z()), 0.0F);
            event.setCanceled(true);
        }
    }

    /** Closes the native engines; the server has stopped using them. */
    private static void onServerStopped(ServerStoppedEvent event) {
        for (LevelStem stem : event.getServer().registryAccess().registryOrThrow(Registries.LEVEL_STEM)) {
            if (stem.generator() instanceof TethysChunkGenerator generator) {
                generator.unbind();
            }
        }
    }
}
