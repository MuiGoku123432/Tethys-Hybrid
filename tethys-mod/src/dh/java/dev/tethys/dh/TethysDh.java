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
 * Tiles never wait for a region build; a tile filled partly from the broad pass is asked for again
 * (through DH's {@code regenerateLeaf}) when this DH build has it.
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
            case "terrain", "hybrid" -> featuresPass = mode.equals("hybrid");
            default -> throw new IllegalArgumentException("tethys.dh.mode must be hybrid, terrain or off: " + mode);
        }
        // The features pass and the repeat request of a tile both need the same DH internals.
        String reason = DhInternals.unavailableReason();
        boolean reRequest = reason == null;
        if (!reRequest) {
            if (featuresPass) {
                LOGGER.warn("[tethys-dh] Distant Horizons {} lacks what the features pass needs ({});"
                        + " far terrain will be bare", DhApi.getModVersion(), reason);
                featuresPass = false;
            }
            LOGGER.warn("[tethys-dh] Distant Horizons {} cannot be asked for a tile again ({}); tiles filled"
                    + " before their region is built stay on broad-pass terrain", DhApi.getModVersion(), reason);
        }
        DhApi.events.bind(DhApiLevelLoadEvent.class, new OnLevelLoad(featuresPass, reRequest));
    }

    private static final class OnLevelLoad extends DhApiLevelLoadEvent {
        private final boolean featuresPass;
        private final boolean reRequest;

        OnLevelLoad(boolean featuresPass, boolean reRequest) {
            this.featuresPass = featuresPass;
            this.reRequest = reRequest;
        }

        @Override
        public void onLevelLoad(DhApiEventParam<EventParam> event) {
            IDhApiLevelWrapper wrapper = event.value.levelWrapper;
            if (wrapper.getWrappedMcObject() instanceof ServerLevel server
                    && server.getChunkSource().getGenerator() instanceof TethysChunkGenerator generator) {
                var result = DhApi.worldGenOverrides.registerWorldGeneratorOverride(
                        wrapper, new RustLodGenerator(wrapper, server, generator, featuresPass, reRequest));
                if (result.success) {
                    LOGGER.info("[tethys-dh] far terrain for {} comes from the Tethys engine"
                            + " (features pass: {}, repeat requests: {})",
                            wrapper.getDimensionName(), featuresPass, reRequest);
                } else {
                    LOGGER.error("[tethys-dh] Distant Horizons refused the generator for {}: {}",
                            wrapper.getDimensionName(), result.message);
                }
            }
        }
    }
}
