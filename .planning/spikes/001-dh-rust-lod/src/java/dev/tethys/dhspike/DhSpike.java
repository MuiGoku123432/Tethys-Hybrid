package dev.tethys.dhspike;

import com.mojang.logging.LogUtils;
import com.seibel.distanthorizons.api.DhApi;
import com.seibel.distanthorizons.api.interfaces.world.IDhApiLevelWrapper;
import com.seibel.distanthorizons.api.methods.events.abstractEvents.DhApiLevelLoadEvent;
import com.seibel.distanthorizons.api.methods.events.sharedParameterObjects.DhApiEventParam;
import dev.tethys.TethysChunkGenerator;
import net.minecraft.server.level.ServerLevel;
import net.neoforged.fml.common.Mod;
import org.slf4j.Logger;

/**
 * Spike 001 (throwaway): registers a Distant Horizons world-generator override on every Tethys
 * server level, so far LODs come from the Rust column function and not from vanilla chunk generation.
 * {@code -Dtethys.dhspike.mode=vanilla} leaves DH on its default path, as the baseline;
 * {@code hybrid} answers from Rust first and hands DH's repeat requests to DH's own generator.
 */
@Mod("tethys_dh_spike")
public final class DhSpike {
    static final Logger LOGGER = LogUtils.getLogger();

    public DhSpike() {
        String mode = System.getProperty("tethys.dhspike.mode", "override");
        LOGGER.info("[dhspike] mode={} DH={} API={}.{}.{}", mode, DhApi.getModVersion(),
                DhApi.getApiMajorVersion(), DhApi.getApiMinorVersion(), DhApi.getApiPatchVersion());
        if (mode.equals("override") || mode.equals("hybrid")) {
            DhApi.events.bind(DhApiLevelLoadEvent.class, new OnLevelLoad());
        }
    }

    private static final class OnLevelLoad extends DhApiLevelLoadEvent {
        @Override
        public void onLevelLoad(DhApiEventParam<EventParam> event) {
            IDhApiLevelWrapper wrapper = event.value.levelWrapper;
            Object level = wrapper.getWrappedMcObject();
            LOGGER.info("[dhspike] level load: {} ({})", wrapper.getDimensionName(), level.getClass().getSimpleName());
            if (level instanceof ServerLevel server
                    && server.getChunkSource().getGenerator() instanceof TethysChunkGenerator generator) {
                var result = DhApi.worldGenOverrides.registerWorldGeneratorOverride(
                        wrapper, new RustLodGenerator(wrapper, server, generator));
                LOGGER.info("[dhspike] override registered: success={} message={}", result.success, result.message);
            }
        }
    }
}
