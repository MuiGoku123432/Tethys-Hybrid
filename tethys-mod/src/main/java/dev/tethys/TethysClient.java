package dev.tethys;

import dev.tethys.nativebridge.TethysProgress;
import dev.tethys.nativebridge.TethysProgress.Snapshot;
import net.minecraft.client.Minecraft;
import net.minecraft.client.gui.Font;
import net.minecraft.client.gui.GuiGraphics;
import net.minecraft.client.gui.screens.LevelLoadingScreen;
import net.minecraft.network.chat.Component;
import net.minecraft.server.MinecraftServer;
import net.minecraft.server.level.ChunkLevel;
import net.minecraft.server.level.progress.ChunkProgressListener;
import net.minecraft.util.FormattedCharSequence;
import net.minecraft.world.level.GameRules;
import net.neoforged.api.distmarker.Dist;
import net.neoforged.bus.api.IEventBus;
import net.neoforged.fml.ModContainer;
import net.neoforged.fml.common.Mod;
import net.neoforged.neoforge.client.event.ScreenEvent;
import net.neoforged.neoforge.common.NeoForge;

/**
 * Client-only part of the mod: the world-creation progress under the vanilla loading screen (D-05).
 * Lives in its own {@code @Mod(dist = Dist.CLIENT)} class so a dedicated server never loads a client
 * class; {@link Tethys} imports nothing from {@code net.minecraft.client}.
 */
@Mod(value = Tethys.MOD_ID, dist = Dist.CLIENT)
public final class TethysClient {
    /** Pixels between the vanilla content and the first line. */
    private static final int GAP = 8;

    /** Pixels from one drawn line to the next. */
    private static final int LINE_STEP = 12;

    /** Pixels kept free at each side, so no line is clipped at a small GUI scale. */
    private static final int MARGIN = 16;

    private static final int GREY = 0xA0A0A0;
    private static final int WHITE = 0xFFFFFF;

    /** The spawn chunk radius when no integrated server is running. */
    private static final int DEFAULT_SPAWN_CHUNK_RADIUS = 2;

    public TethysClient(IEventBus modBus, ModContainer container) {
        NeoForge.EVENT_BUS.addListener(TethysClient::onRenderPost);
    }

    private static void onRenderPost(ScreenEvent.Render.Post event) {
        if (!(event.getScreen() instanceof LevelLoadingScreen screen)) {
            return;
        }
        Snapshot progress = TethysProgress.snapshot();
        if (!progress.active()) {
            return;
        }
        GuiGraphics graphics = event.getGuiGraphics();
        Font font = Minecraft.getInstance().font;
        int y = screen.height / 2 + vanillaDiameter() + GAP;
        if (TethysProgress.firstRun(progress.stage())) {
            y = drawLines(graphics, font, screen.width, y, Component.translatable("tethys.loading.first_run"), GREY);
        }
        y = drawLines(graphics, font, screen.width, y,
                Component.translatable(TethysProgress.stageKey(progress.stage())), GREY);
        drawLines(graphics, font, screen.width, y,
                Component.translatable("tethys.loading.percent", progress.percent()), WHITE);
    }

    /**
     * Half the height in pixels of the vanilla chunk grid, which is centred on the screen: two pixels
     * a cell, {@code diameter} cells. Vanilla keeps its listener private, so this is computed from
     * the same statics it uses: the spawn chunk radius plus one, plus the radius around a full chunk.
     */
    private static int vanillaDiameter() {
        MinecraftServer server = Minecraft.getInstance().getSingleplayerServer();
        int radius = server == null
                ? DEFAULT_SPAWN_CHUNK_RADIUS
                : server.getGameRules().getInt(GameRules.RULE_SPAWN_CHUNK_RADIUS);
        return ChunkProgressListener.calculateDiameter(radius + 1 + ChunkLevel.RADIUS_AROUND_FULL_CHUNK);
    }

    /** Draws {@code text} wrapped inside the margins, centred, one {@link #LINE_STEP} per piece; returns the next y. */
    private static int drawLines(GuiGraphics graphics, Font font, int width, int y, Component text, int color) {
        for (FormattedCharSequence line : font.split(text, width - 2 * MARGIN)) {
            graphics.drawCenteredString(font, line, width / 2, y, color);
            y += LINE_STEP;
        }
        return y;
    }
}
