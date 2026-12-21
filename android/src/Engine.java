package life.tanggang.squeeze.privateapp;

import android.app.Activity;
import android.os.Handler;
import android.os.Looper;
import android.webkit.RenderProcessGoneDetail;
import android.webkit.WebResourceRequest;
import android.webkit.WebSettings;
import android.webkit.WebView;
import android.webkit.WebViewClient;
import java.io.ByteArrayOutputStream;
import java.io.InputStream;
import java.util.concurrent.ExecutorService;
import java.util.concurrent.Executors;
import org.json.JSONArray;
import org.json.JSONObject;

/** One foreground lease at a time. Auto selects native CPU for these small packets. */
public final class Engine {
    public interface Callback { void done(JSONObject output, String route, String error); }
    private final Activity activity;
    private final Handler ui = new Handler(Looper.getMainLooper());
    private final ExecutorService background = Executors.newSingleThreadExecutor();
    private int generation;
    private WebView web;
    private boolean loaded;

    public Engine(Activity activity) { this.activity = activity; }

    static long[][] validate(JSONObject input) throws Exception {
        if (input == null || input.length() != 1) throw new IllegalArgumentException();
        JSONArray sets = input.getJSONArray("sets");
        if (sets.length() < 2 || sets.length() > 96) throw new IllegalArgumentException();
        long[][] values = new long[sets.length()][];
        for (int i = 0; i < sets.length(); i++) {
            JSONArray set = sets.getJSONArray(i);
            if (set.length() < 4 || set.length() > 96) throw new IllegalArgumentException();
            long[] a = values[i] = new long[set.length()];
            for (int j = 0; j < a.length; j++) {
                Object v = set.get(j);
                if (!(v instanceof Integer || v instanceof Long)) throw new IllegalArgumentException();
                long n = ((Number)v).longValue();
                if (n < 0 || n > 4294967295L || (j > 0 && n <= a[j-1])) throw new IllegalArgumentException();
                a[j] = n;
            }
        }
        return values;
    }

    static JSONObject cpu(long[][] sets) throws Exception {
        JSONArray pairs = new JSONArray();
        for (int i = 0; i < sets.length; i++) for (int j = i+1; j < sets.length; j++) {
            long[] a = sets[i], b = sets[j];
            int x = 0, y = 0, k = 0;
            while (x < a.length && y < b.length) {
                if (a[x] < b[y]) x++;
                else if (a[x] > b[y]) y++;
                else { x++; y++; k++; }
            }
            if (k >= 4 && 3*k >= a.length+b.length)
                pairs.put(new JSONArray().put(i).put(j).put(k));
        }
        return new JSONObject().put("pairs",pairs);
    }

    public void match(JSONObject input, String mode, Callback cb) {
        final int job = ++generation;
        background.execute(() -> {
            try {
                long[][] values = validate(input);
                if ("gpu".equalsIgnoreCase(mode)) {
                    // Rebuild the message from typed numbers. No Hub string is evaluated.
                    String numbers = java.util.Arrays.deepToString(values);
                    ui.post(() -> { if (generation == job) gpu(job, numbers, values, cb); });
                } else completeCpu(job, values, cb, "CPU");
            } catch (Exception e) {
                ui.post(() -> finish(job, cb, null, "CPU", "Invalid match packet"));
            }
        });
    }

    private void completeCpu(int job, long[][] values, Callback cb, String route) {
        try {
            JSONObject output = cpu(values);
            ui.post(() -> finish(job, cb, output, route, null));
        } catch (Exception e) {
            ui.post(() -> finish(job, cb, null, route, "Matching failed"));
        }
    }

    private void finish(int job, Callback cb, JSONObject output, String route, String error) {
        if (job != generation) return;
        generation++;
        ui.removeCallbacksAndMessages(null);
        cb.done(output, route, error);
    }

    // Isolated, off-screen compute context. No remote loads, local file access or Java bridge.
    private void initWeb() throws Exception {
        String source;
        try (InputStream in = activity.getAssets().open("worker.js");
             ByteArrayOutputStream buffer = new ByteArrayOutputStream()) {
            byte[] bytes = new byte[4096];
            int count;
            while ((count = in.read(bytes)) != -1) buffer.write(bytes,0,count);
            source = buffer.toString("UTF-8");
        }
        web = new WebView(activity);
        WebSettings settings = web.getSettings();
        settings.setAllowContentAccess(false);
        settings.setAllowFileAccess(false);
        settings.setBlockNetworkLoads(true);
        settings.setJavaScriptEnabled(true);
        web.setWebViewClient(new WebViewClient() {
            @Override public boolean shouldOverrideUrlLoading(WebView view, WebResourceRequest request) {
                return true;
            }
            @Override public void onPageFinished(WebView view, String url) {
                if (web == view) loaded = true;
            }
            @Override public boolean onRenderProcessGone(WebView view, RenderProcessGoneDetail detail) {
                if (web == view) closeWeb();
                return true;
            }
        });
        web.loadDataWithBaseURL("https://appassets.androidplatform.net/",
                "<!doctype html><meta http-equiv='Content-Security-Policy' content=\"default-src 'none'; script-src 'unsafe-inline'\"><script>"
                + source + "</script>", "text/html","UTF-8",null);
    }

    private void gpu(int job, String numbers, long[][] values, Callback cb) {
        Runnable fallback = () -> {
            if (job != generation) return;
            int next = ++generation;
            ui.removeCallbacksAndMessages(null);
            closeWeb();
            background.execute(() -> completeCpu(next, values, cb, "CPU fallback"));
        };
        try {
            if (web == null) initWeb();
            ui.postDelayed(fallback, 8000);
            Runnable poll = new Runnable() {
                boolean sent;
                @Override public void run() {
                    if (job != generation) return;
                    if (web == null) { fallback.run(); return; }
                    if (!loaded) { ui.postDelayed(this, 20); return; }
                    try {
                        String script = sent ? "result" : "begin({sets:" + numbers + "});null";
                        sent = true;
                        web.evaluateJavascript(script, answer -> {
                            if (job != generation) return;
                            if ("null".equals(answer)) { ui.postDelayed(this, 16); return; }
                            try {
                                JSONObject output = new JSONObject(answer);
                                if (output.getJSONArray("pairs").length() > 4560) throw new IllegalArgumentException();
                                finish(job, cb, output, "GPU", null);
                            } catch (Exception invalid) { fallback.run(); }
                        });
                    } catch (RuntimeException unavailable) { fallback.run(); }
                }
            };
            poll.run();
        } catch (Exception unavailable) { fallback.run(); }
    }

    private void closeWeb() {
        loaded = false;
        if (web != null) {
            WebView old = web;
            web = null;
            old.destroy();
        }
    }

    public void stop() {
        generation++;
        ui.removeCallbacksAndMessages(null);
        closeWeb();
    }

    public void destroy() { stop(); background.shutdownNow(); }
}
