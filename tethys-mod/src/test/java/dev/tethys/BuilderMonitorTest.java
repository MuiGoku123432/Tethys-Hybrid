package dev.tethys;

import static org.junit.jupiter.api.Assertions.assertEquals;
import static org.junit.jupiter.api.Assertions.assertTrue;

import dev.tethys.nativebridge.TethysWorld.BuilderState;
import java.util.ArrayList;
import java.util.List;
import org.junit.jupiter.api.Test;

/** D-15: the pause, repeat, resume, failure and progress lines of {@link BuilderMonitor}. */
class BuilderMonitorTest {
    private final List<String> lines = new ArrayList<>();
    private final BuilderMonitor monitor = new BuilderMonitor(new BuilderMonitor.Sink() {
        @Override
        public void info(String message) {
            lines.add("INFO " + message);
        }

        @Override
        public void warn(String message) {
            lines.add("WARN " + message);
        }

        @Override
        public void error(String message) {
            lines.add("ERROR " + message);
        }
    });

    private static BuilderState state(long done, long total, long failed, long queued, boolean paused) {
        return new BuilderState(done, total, failed, queued, paused);
    }

    @Test
    void aPauseIsWarnedOnceThenEveryMinuteThenResumed() {
        monitor.observe(state(3, 10, 0, 7, true), 100);
        monitor.observe(state(3, 10, 0, 7, true), 120);
        assertEquals(1, count("WARN Tethys region builder paused"), lines.toString());
        monitor.observe(state(3, 10, 0, 7, true), 100 + BuilderMonitor.MINUTE_TICKS - 20);
        assertEquals(1, count("WARN Tethys region builder paused"), "warned again before a minute");
        monitor.observe(state(3, 10, 0, 7, true), 100 + BuilderMonitor.MINUTE_TICKS);
        assertEquals(2, count("WARN Tethys region builder paused"), lines.toString());
        monitor.observe(state(4, 10, 0, 6, false), 100 + BuilderMonitor.MINUTE_TICKS + 20);
        assertEquals(1, count("INFO Tethys region builder resumed"), lines.toString());
        monitor.observe(state(4, 10, 0, 6, false), 100 + BuilderMonitor.MINUTE_TICKS + 40);
        assertEquals(1, count("INFO Tethys region builder resumed"), "resumed twice");
    }

    @Test
    void aGrowingFailureCountIsAnError() {
        monitor.observe(state(3, 10, 0, 7, false), 0);
        monitor.observe(state(3, 10, 1, 6, false), 20);
        monitor.observe(state(3, 10, 1, 6, false), 40);
        monitor.observe(state(3, 10, 2, 5, false), 60);
        assertEquals(2, count("ERROR Tethys region builder"), lines.toString());
    }

    @Test
    void progressIsLoggedEveryMinuteWhileRegionsAreLeftAndOnceWhenTheyAreDone() {
        monitor.observe(state(0, 10, 0, 10, false), 0);
        monitor.observe(state(1, 10, 0, 9, false), 20);
        assertEquals(1, count("INFO Tethys regions built"), lines.toString());
        monitor.observe(state(5, 10, 0, 5, false), BuilderMonitor.MINUTE_TICKS);
        assertEquals(2, count("INFO Tethys regions built"), lines.toString());
        monitor.observe(state(10, 10, 0, 0, false), BuilderMonitor.MINUTE_TICKS + 20);
        assertTrue(lines.get(lines.size() - 1).endsWith("Tethys regions built 10/10"), lines.toString());
        monitor.observe(state(10, 10, 0, 0, false), BuilderMonitor.MINUTE_TICKS + 40);
        assertEquals(3, count("INFO Tethys regions built"), "logged after the last region");
    }

    private long count(String prefix) {
        return lines.stream().filter(line -> line.startsWith(prefix)).count();
    }
}
