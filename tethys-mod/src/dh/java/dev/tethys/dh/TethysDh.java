package dev.tethys.dh;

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
 * Feeds Distant Horizons far terrain straight from the Tethys engine on every Tethys server level.
 *
 * <p>{@code -Dtethys.dh.mode}: {@code hybrid} (default) is Rust terrain first, then DH's own features
 * pass over it; {@code terrain} is Rust terrain only; {@code off} leaves DH on its normal path.
 */
@Mod("tethys_dh")
public final class TethysDh {
    static final Logger LOGGER = LogUtils.getLogger();

    public TethysDh() {
        String mode = System.getProperty("tethys.dh.mode", "hybrid");
        boolean featuresPass;
        switch (mode) {
            case "off" -> {
                LOGGER.info("[tethys-dh] off: Distant Horizons generates Tethys levels on its normal path");
                return;
            }
            case "terrain" -> featuresPass = false;
            case "hybrid" -> {
                String reason = DhInternals.unavailableReason();
                featuresPass = reason == null;
                if (!featuresPass) {
                    LOGGER.warn("[tethys-dh] Distant Horizons {} lacks what the features pass needs ({});"
                            + " far terrain will be bare", DhApi.getModVersion(), reason);
                }
            }
            default -> throw new IllegalArgumentException("tethys.dh.mode must be hybrid, terrain or off: " + mode);
        }
        DhApi.events.bind(DhApiLevelLoadEvent.class, new OnLevelLoad(featuresPass));
    }

    private static final class OnLevelLoad extends DhApiLevelLoadEvent {
        private final boolean featuresPass;

        OnLevelLoad(boolean featuresPass) {
            this.featuresPass = featuresPass;
        }

        @Override
        public void onLevelLoad(DhApiEventParam<EventParam> event) {
            IDhApiLevelWrapper wrapper = event.value.levelWrapper;
            if (wrapper.getWrappedMcObject() instanceof ServerLevel server
                    && server.getChunkSource().getGenerator() instanceof TethysChunkGenerator generator) {
                var result = DhApi.worldGenOverrides.registerWorldGeneratorOverride(
                        wrapper, new RustLodGenerator(wrapper, server, generator, featuresPass));
                if (result.success) {
                    LOGGER.info("[tethys-dh] far terrain for {} comes from the Tethys engine (features pass: {})",
                            wrapper.getDimensionName(), featuresPass);
                } else {
                    LOGGER.error("[tethys-dh] Distant Horizons refused the generator for {}: {}",
                            wrapper.getDimensionName(), result.message);
                }
            }
        }
    }
}
