package dev.tethys.dh;

import com.seibel.distanthorizons.api.interfaces.override.worldGenerator.IDhApiWorldGenerator;
import com.seibel.distanthorizons.api.interfaces.world.IDhApiLevelWrapper;
import com.seibel.distanthorizons.api.objects.data.IDhApiFullDataSource;
import com.seibel.distanthorizons.core.api.internal.SharedApi;
import com.seibel.distanthorizons.core.dataObjects.fullData.sources.FullDataSourceV2;
import com.seibel.distanthorizons.core.generation.DhWorldGenerator;
import com.seibel.distanthorizons.core.level.IDhServerLevel;
import com.seibel.distanthorizons.core.wrapperInterfaces.world.ILevelWrapper;

/**
 * The only class that touches Distant Horizons classes outside its API (checked against DH 3.3.3).
 * Nothing else may name them, so that a DH build without them costs the features pass and nothing more:
 * {@link #available()} is asked first, and the mod falls back to terrain only.
 */
final class DhInternals {
    private static final String[] REQUIRED = {
        "com.seibel.distanthorizons.core.api.internal.SharedApi",
        "com.seibel.distanthorizons.core.generation.DhWorldGenerator",
        "com.seibel.distanthorizons.core.level.IDhServerLevel",
        "com.seibel.distanthorizons.core.wrapperInterfaces.world.ILevelWrapper",
    };

    private DhInternals() {}

    /** The reason the features pass cannot run on this DH build, or null when it can. */
    static String unavailableReason() {
        try {
            ClassLoader loader = DhInternals.class.getClassLoader();
            for (String name : REQUIRED) {
                Class.forName(name, false, loader);
            }
            Class.forName("com.seibel.distanthorizons.core.dataObjects.fullData.sources.FullDataSourceV2", false, loader)
                    .getField("regenerateLeaf");
            SharedApi.class.getMethod("tryGetDhServerWorld");
            DhWorldGenerator.class.getConstructor(IDhServerLevel.class);
            return null;
        } catch (ReflectiveOperationException | LinkageError e) {
            return e.toString();
        }
    }

    /** DH's own chunk-based generator for this level, the one an override replaces. */
    static IDhApiWorldGenerator dhGenerator(IDhApiLevelWrapper wrapper) {
        IDhServerLevel level = (IDhServerLevel) SharedApi.tryGetDhServerWorld().getLevel((ILevelWrapper) wrapper);
        return new DhWorldGenerator(level);
    }

    /** Marks a block-detail tile so DH asks for it again, nearest the player first, once it is idle. */
    static void requestSecondPass(IDhApiFullDataSource source) {
        if (source instanceof FullDataSourceV2 internal) {
            internal.regenerateLeaf = true;
        }
    }
}
