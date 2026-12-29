package dev.compare.probe;

import android.app.UiAutomation;
import android.graphics.Bitmap;
import android.os.Bundle;
import android.os.ParcelFileDescriptor;
import android.os.SystemClock;
import androidx.test.platform.app.InstrumentationRegistry;
import java.io.BufferedReader;
import java.io.ByteArrayOutputStream;
import java.io.File;
import java.io.FileInputStream;
import java.io.FileOutputStream;
import java.io.IOException;
import java.io.InputStream;
import java.io.InputStreamReader;
import java.nio.charset.StandardCharsets;
import java.util.ArrayList;
import java.util.Collections;
import java.util.List;
import java.util.concurrent.LinkedBlockingQueue;
import java.util.concurrent.TimeUnit;
import java.util.regex.Matcher;
import java.util.regex.Pattern;
import org.junit.Assert;
import org.junit.Test;

/**
 * Measures one Market Watch app from outside, on the phone itself: what
 * device-farm/run-android.sh does over adb, for Firebase Test Lab, which gives
 * no adb. Every number is Android's (SurfaceFlinger's count of the frames it
 * showed, the process's CPU time, `am start -W`), so an app that prints
 * nothing, as a production Valdi does, is measured exactly as the others are.
 *
 * <p>Arguments: {@code app} = vieww, valdi or flutter. Vieww plays the schedule
 * four times: its GPU path, its CPU rasterizer, and two A/B passes of the first. Files go to /sdcard/mw in
 * run-android.sh's layout.
 */
public class MarketWatchTest {
    private static final int SETTLE_MS = 1500;
    private static final int COLD_STARTS = 5;
    private static final int REST_MS = 60_000;
    private static final Pattern PHASE = Pattern.compile("\"ev\":\"phase\".*?\"phase\":\"([^\"]+)\"");

    /** market_watch::schedule, in seconds. */
    private static final Object[][] SCHEDULE = {
        {"load2k", 2}, {"idle2k", 2}, {"tick2k", 1}, {"jump2k", 1}, {"scroll2k", 8}, {"live2k", 8}, {"storm2k", 8},
        {"load20k", 2}, {"idle20k", 2}, {"tick20k", 1}, {"jump20k", 1}, {"scroll20k", 8}, {"live20k", 8},
        {"storm20k", 8}, {"load2k-thermal", 2}, {"thermal", 60},
    };

    private final StringBuilder result = new StringBuilder();
    private UiAutomation shell;
    private File out;

    @Test
    public void measure() throws Exception {
        Bundle args = InstrumentationRegistry.getArguments();
        String app = args.getString("app", "vieww");
        // No accessibility: with it on, Flutter builds its semantics tree and
        // Android's views send events, work no user's phone would be doing.
        shell = InstrumentationRegistry.getInstrumentation()
                .getUiAutomation(UiAutomation.FLAG_DONT_USE_ACCESSIBILITY);
        out = InstrumentationRegistry.getInstrumentation().getContext().getExternalFilesDir("mw");

        describePhone();
        sh("svc power stayon true");
        sh("input keyevent KEYCODE_WAKEUP");
        sh("wm dismiss-keyguard");
        sh("logcat -G 16M");
        sh("setprop debug.mw.thermal 1");

        boolean pass;
        switch (app) {
            case "vieww":
                pass = leg("vieww-gpu", "dev.vieww.marketwatch", 1, true);
                SystemClock.sleep(REST_MS);
                pass &= leg("vieww-cpu", "dev.vieww.marketwatch", 0, true);
                // What the GPU path's choices are worth on this phone, in the
                // same run: the other route, then painter's order. After the
                // two that are compared, so they get the cool phone.
                SystemClock.sleep(REST_MS);
                sh("setprop debug.mw.direct 0");
                leg("vieww-blit", "dev.vieww.marketwatch", 1, true);
                SystemClock.sleep(REST_MS);
                sh("setprop debug.mw.direct 1");
                sh("setprop debug.mw.flat 0");
                leg("vieww-painter", "dev.vieww.marketwatch", 1, true);
                break;
            case "valdi":
                pass = leg("valdi", "com.snap.valdi.marketwatch", 0, false);
                break;
            case "flutter":
                pass = leg("flutter", "dev.compare.marketwatch_flutter", 0, true);
                break;
            default:
                throw new IllegalArgumentException("app=" + app);
        }
        kv("status", pass ? "PASS" : "FAIL");
        write(new File(out, "result.txt"), result.toString());
        // Where Test Lab is told to look; the app's own folder goes when it does.
        sh("mkdir -p /sdcard/mw");
        sh("cp -r " + out.getAbsolutePath() + "/. /sdcard/mw/");
        for (String line : result.toString().split("\n")) {
            android.util.Log.i("mw-probe", line);
        }
        Assert.assertTrue(result.toString(), pass);
    }

    private void describePhone() throws Exception {
        kv("device_name", prop("ro.product.model"));
        kv("model", prop("ro.product.model"));
        kv("android", prop("ro.build.version.release"));
        kv("sdk", prop("ro.build.version.sdk"));
        String soc = prop("ro.soc.model");
        kv("soc", soc.isEmpty() ? prop("ro.board.platform") : soc);
        kv("cpu_cores", String.valueOf(Runtime.getRuntime().availableProcessors()));
        kv("mem_total_kb", first(sh("cat /proc/meminfo"), "MemTotal:\\s+(\\d+)"));
        kv("display", first(sh("wm size"), "Physical size: (\\S+)"));
        kv("density", first(sh("wm density"), "Physical density: (\\S+)"));
        double hz = 0;
        Matcher m = Pattern.compile("fps=([0-9.]+)").matcher(sh("dumpsys display"));
        while (m.find()) {
            hz = Math.max(hz, Double.parseDouble(m.group(1)));
        }
        kv("refresh_hz", hz > 0 ? String.valueOf(hz) : "");
        kv("mode", "firebase-probe");
    }

    /** One pass of the schedule. {@code narrates}: the app prints its phases. */
    private boolean leg(String name, String pkg, int gpu, boolean narrates) throws Exception {
        File dir = new File(out, name);
        Assert.assertTrue(dir.isDirectory() || dir.mkdirs());
        sh("setprop debug.mw.gpu " + gpu);
        String[] resolved = sh("cmd package resolve-activity --brief " + pkg).trim().split("\n");
        String component = resolved[resolved.length - 1].trim();
        if (!component.contains("/")) {
            kv(name + "_status", "SKIPPED (not installed)");
            return false;
        }

        List<String> starts = new ArrayList<>();
        for (int i = 0; i < COLD_STARTS; i++) {
            sh("am force-stop " + pkg);
            SystemClock.sleep(1000);
            String t = first(sh("am start -W -n " + component), "TotalTime: (\\d+)");
            starts.add(t.isEmpty() ? "NA" : t);
            SystemClock.sleep(2000);
        }
        kv(name + "_cold_start_ms", String.join(" ", starts));
        sh("am force-stop " + pkg);
        SystemClock.sleep(3000);

        sh("logcat -c");
        sh("dumpsys SurfaceFlinger --timestats -disable");
        sh("dumpsys SurfaceFlinger --timestats -clear");
        sh("dumpsys SurfaceFlinger --timestats -enable");
        Narration heard = new Narration();
        heard.start();
        sh("am start -W -n " + component);
        // A silent app's clock starts when its first frame is up; a narrating
        // one's own words move it to the exact moment.
        long origin = now() + SETTLE_MS;
        String pid = sh("pidof " + pkg).trim();

        StringBuilder runner = new StringBuilder();
        long since = now();
        long cpuSince = cpuTicks(pid);
        int offset = 0;
        boolean seen = false;
        String phase = null;
        for (int i = 0; i <= SCHEDULE.length; i++) {
            String next = i < SCHEDULE.length ? (String) SCHEDULE[i][0] : null;
            long due = origin + offset;
            if (narrates && next != null) {
                // Its word first; the clock only if it stays silent.
                if (heard.waitFor(next, due + 1500)) {
                    origin = now() - offset;
                }
            } else {
                sleepUntil(due);
            }
            // The boundary: read the ended phase, start the next at once.
            long cpu = cpuTicks(pid);
            String stats = sh("dumpsys SurfaceFlinger --timestats -dump");
            long end = now();
            sh("dumpsys SurfaceFlinger --timestats -clear");
            if (phase != null) {
                write(new File(dir, "timestats-" + phase + ".txt"), stats);
                runner.append("{\"phase\":\"").append(phase).append("\",\"wall_ms\":").append(end - since)
                        .append(",\"cpu_ticks\":").append(cpu - cpuSince)
                        .append(",\"rss_kb\":").append(number(first(sh("cat /proc/" + pid + "/status"), "VmRSS:\\s+(\\d+)")))
                        .append("}\n");
                if (phase.startsWith("load") || phase.startsWith("tick") || phase.startsWith("jump")) {
                    sh("screencap -p " + dir.getAbsolutePath() + "/shot-" + phase + ".png");
                    seen |= listIsDrawn(shell.takeScreenshot());
                }
            }
            since = end;
            cpuSince = cpu;
            phase = next;
            if (next != null) {
                offset += ((Integer) SCHEDULE[i][1]) * 1000;
            }
        }
        sh("dumpsys SurfaceFlinger --timestats -disable");
        // Flutter's last frame timings reach the app a second late.
        SystemClock.sleep(3500);
        heard.finish();

        write(new File(dir, "runner.jsonl"), runner.toString());
        write(new File(dir, "events.jsonl"), heard.json());
        String memory = sh("dumpsys meminfo " + pkg);
        write(new File(dir, "meminfo.txt"), memory);
        kv(name + "_pss_kb", first(memory, "TOTAL PSS:\\s+(\\d+)"));
        kv(name + "_battery_temp_dC", first(sh("dumpsys battery"), "temperature: (\\d+)"));
        write(new File(dir, "logcat.txt"), sh("logcat -d -v threadtime --pid=" + pid));
        boolean sameProcess = !pid.isEmpty() && pid.equals(sh("pidof " + pkg).trim());
        sh("am force-stop " + pkg);

        int frames = 0;
        for (File f : new File[] {new File(dir, "timestats-live2k.txt"), new File(dir, "timestats-thermal.txt")}) {
            frames = framesOf(read(new FileInputStream(f)), pkg);
        }
        String status = !sameProcess ? "FAIL (the app died during the schedule)"
                : frames == 0 ? "FAIL (no frames presented in thermal: the app is not drawing)"
                : !seen ? "FAIL (the list is blank in every screenshot)" : "PASS";
        kv(name + "_status", status);
        return status.equals("PASS");
    }

    /**
     * Whether there are rows where the rows go. An app that presents frames of
     * nothing is very fast: Valdi once "won" a run at 119 frames a second with
     * an empty list. A blank one is a single colour; a drawn one was 34 or more
     * in every screenshot of the three apps.
     */
    private static boolean listIsDrawn(Bitmap shot) {
        if (shot == null) {
            return false;
        }
        Bitmap pixels = shot.copy(Bitmap.Config.ARGB_8888, false);
        int[] colours = new int[512];
        int total = 0;
        for (int y = pixels.getHeight() * 35 / 100; y < pixels.getHeight() * 88 / 100; y += 6) {
            for (int x = pixels.getWidth() * 6 / 100; x < pixels.getWidth() * 94 / 100; x += 6) {
                int c = pixels.getPixel(x, y);
                colours[(c >> 21 & 7) << 6 | (c >> 13 & 7) << 3 | c >> 5 & 7]++;
                total++;
            }
        }
        int distinct = 0;
        int most = 0;
        for (int n : colours) {
            distinct += n >= 3 ? 1 : 0;
            most = Math.max(most, n);
        }
        return distinct >= 10 && total - most > total * 3 / 100;
    }

    /** Frames SurfaceFlinger showed from {@code pkg}'s layers. */
    private static int framesOf(String stats, String pkg) {
        int sum = 0;
        boolean ours = false;
        for (String line : stats.split("\n")) {
            if (line.startsWith("layerName = ")) {
                ours = line.contains(pkg);
            } else if (ours && line.startsWith("totalFrames = ")) {
                sum += Integer.parseInt(line.substring(14).trim());
            }
        }
        return sum;
    }

    /** The app's `__MW__` lines, as they are printed. */
    private final class Narration extends Thread {
        private final LinkedBlockingQueue<String> phases = new LinkedBlockingQueue<>();
        private final List<String> lines = Collections.synchronizedList(new ArrayList<>());
        private final ParcelFileDescriptor pipe = shell.executeShellCommand("logcat -v raw -e __MW__");

        @Override
        public void run() {
            try (BufferedReader in = new BufferedReader(
                    new InputStreamReader(new FileInputStream(pipe.getFileDescriptor()), StandardCharsets.UTF_8))) {
                for (String line = in.readLine(); line != null; line = in.readLine()) {
                    int at = line.indexOf("__MW__ {");
                    if (at < 0) {
                        continue;
                    }
                    String json = line.substring(at + 7).trim();
                    lines.add(json);
                    Matcher m = PHASE.matcher(json);
                    if (m.find()) {
                        phases.add(m.group(1));
                    }
                }
            } catch (IOException closed) {
                // finish() closes the pipe.
            }
        }

        boolean waitFor(String phase, long until) throws InterruptedException {
            for (long left = until - now(); left > 0; left = until - now()) {
                if (phase.equals(phases.poll(left, TimeUnit.MILLISECONDS))) {
                    return true;
                }
            }
            return false;
        }

        String json() {
            synchronized (lines) {
                return lines.isEmpty() ? "" : String.join("\n", lines) + "\n";
            }
        }

        void finish() throws IOException, InterruptedException {
            pipe.close();
            join(1000);
        }
    }

    private long cpuTicks(String pid) throws IOException {
        String stat = sh("cat /proc/" + pid + "/stat");
        int close = stat.lastIndexOf(") ");
        if (close < 0) {
            return 0;
        }
        String[] f = stat.substring(close + 2).split(" ");
        return Long.parseLong(f[11]) + Long.parseLong(f[12]);
    }

    private static long now() {
        return SystemClock.elapsedRealtime();
    }

    private static void sleepUntil(long t) {
        long left = t - now();
        if (left > 0) {
            SystemClock.sleep(left);
        }
    }

    private String prop(String name) throws IOException {
        return sh("getprop " + name).trim();
    }

    private static String number(String v) {
        return v.isEmpty() ? "0" : v;
    }

    private static String first(String text, String pattern) {
        Matcher m = Pattern.compile(pattern).matcher(text);
        return m.find() ? m.group(1) : "";
    }

    private void kv(String key, String value) {
        result.append(key).append('=').append(value).append('\n');
    }

    /** One command as the shell user. Split on spaces: no pipes, no quotes. */
    private String sh(String command) throws IOException {
        try (ParcelFileDescriptor pipe = shell.executeShellCommand(command)) {
            return read(new FileInputStream(pipe.getFileDescriptor()));
        }
    }

    private static String read(InputStream in) throws IOException {
        ByteArrayOutputStream all = new ByteArrayOutputStream();
        byte[] buffer = new byte[65536];
        for (int n = in.read(buffer); n > 0; n = in.read(buffer)) {
            all.write(buffer, 0, n);
        }
        return new String(all.toByteArray(), StandardCharsets.UTF_8);
    }

    private static void write(File file, String text) throws IOException {
        try (FileOutputStream f = new FileOutputStream(file)) {
            f.write(text.getBytes(StandardCharsets.UTF_8));
        }
    }
}
