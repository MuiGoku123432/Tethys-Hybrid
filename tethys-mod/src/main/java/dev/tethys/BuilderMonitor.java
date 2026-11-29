package dev.tethys;

import dev.tethys.nativebridge.TethysWorld.BuilderState;

/**
 * Turns the region builder's state, sampled every second or so, into log lines (D-15): a warning when
 * the builder pauses on low disk space, again every minute while it stays paused, a line when it
 * resumes, an error when regions fail, and the progress every minute while regions are left. Time is
 * counted in server ticks so the rules are testable without a clock.
 */
final class BuilderMonitor {
    /** Ticks in one minute: the interval of the repeated pause warning and the progress line. */
    static final long MINUTE_TICKS = 1_200;

    /** Where the lines go. */
    interface Sink {
        void info(String message);

        void warn(String message);

        void error(String message);
    }

    private final Sink sink;
    private boolean paused;
    private long nextPauseWarning;
    private long failed;
    private boolean hadQueued;
    private long nextProgress;

    BuilderMonitor(Sink sink) {
        this.sink = sink;
    }

    /** Logs what changed since the last call; {@code tick} is the server's tick count. */
    void observe(BuilderState state, long tick) {
        if (state.paused()) {
            if (!paused || tick >= nextPauseWarning) {
                sink.warn("Tethys region builder paused: less than 10 GiB free on the save's disk;"
                        + " chunks in unbuilt regions wait");
                nextPauseWarning = tick + MINUTE_TICKS;
            }
        } else if (paused) {
            sink.info("Tethys region builder resumed: free disk space is back above 10 GiB");
        }
        paused = state.paused();

        if (state.failed() > failed) {
            sink.error("Tethys region builder: " + state.failed() + " of " + state.total()
                    + " regions failed to build; chunks in them fail");
            failed = state.failed();
        }

        if (state.queued() > 0) {
            hadQueued = true;
            if (tick >= nextProgress) {
                sink.info("Tethys regions built " + state.done() + "/" + state.total());
                nextProgress = tick + MINUTE_TICKS;
            }
        } else if (hadQueued) {
            hadQueued = false;
            sink.info("Tethys regions built " + state.done() + "/" + state.total());
        }
    }
}
