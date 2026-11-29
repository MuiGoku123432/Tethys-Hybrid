package dev.tethys.nativebridge;

/**
 * The world-open progress the loading screen shows, read by polling. The engine writes its stage
 * and percent into process-wide atomics; {@link #snapshot()} copies them on the client thread and
 * never touches a {@link TethysWorld}, so a creation that takes minutes cannot block a frame.
 *
 * <p>Stage ids are the codes of the engine's {@code Stage}: 1 reading a stored world, 2 world
 * history, 3 world edge, 4 broad terrain, 5 broad files, 6 history file, 7 waiting for the regions
 * around spawn.
 */
public final class TethysProgress {
    /** The stage id of the spawn wait; every other id 1 to 6 belongs to the creation phase. */
    private static final int SPAWN_STAGE = 7;

    private static final Snapshot IDLE = new Snapshot(0, 0, false);

    /** True while {@link TethysWorld} is inside its native create call. */
    private static volatile boolean opening;

    /** The last snapshot shown; only the client thread reads and writes it. */
    private static volatile Snapshot shown = IDLE;

    private TethysProgress() {}

    /** One reading: engine stage id (0 before the first report), percent 0 to 100, and whether an open is running. */
    public record Snapshot(int stage, int percent, boolean active) {}

    /** Marks an open as running; called right before the native create. */
    static void begin() {
        opening = true;
    }

    /** Marks the open as over, whether it succeeded or failed; called from a finally block. */
    static void end() {
        opening = false;
    }

    /**
     * The progress to show now. Inactive, without any native call, when no open is running (the
     * native library may not even be loaded yet).
     */
    public static Snapshot snapshot() {
        if (!opening) {
            shown = IDLE;
            return IDLE;
        }
        long[] raw = new long[3];
        TethysNative.progress(raw);
        Snapshot now = next(shown, raw);
        shown = now;
        return now;
    }

    /**
     * The display rule: the percent is clamped to 0 to 100 and never falls while the phase stays the
     * same (creation stages 1 to 6, or the spawn wait 7); a new phase starts from its own value.
     *
     * @param raw stage, percent and 1 while an open runs, as the engine wrote them
     */
    static Snapshot next(Snapshot previous, long[] raw) {
        if (raw[2] == 0) {
            return IDLE;
        }
        int stage = (int) Math.max(0, Math.min(raw[0], Integer.MAX_VALUE));
        int percent = (int) Math.max(0, Math.min(raw[1], 100));
        if (previous.active() && spawn(previous.stage()) == spawn(stage)) {
            percent = Math.max(percent, previous.percent());
        }
        return new Snapshot(stage, percent, true);
    }

    /** The lang key of the line that names {@code stage}. */
    public static String stageKey(int stage) {
        return switch (stage) {
            case 1 -> "tethys.loading.stage.reading";
            case 2 -> "tethys.loading.stage.tectonics";
            case 3 -> "tethys.loading.stage.cut";
            case 4 -> "tethys.loading.stage.broad";
            case 5 -> "tethys.loading.stage.broad_files";
            case 6 -> "tethys.loading.stage.history_files";
            case SPAWN_STAGE -> "tethys.loading.spawn";
            default -> "tethys.loading.stage.unknown";
        };
    }

    /** Whether the first-run hint (a new world takes minutes) shows with {@code stage}: only while creating. */
    public static boolean firstRun(int stage) {
        return stage >= 2 && stage <= 6;
    }

    private static boolean spawn(int stage) {
        return stage == SPAWN_STAGE;
    }
}
