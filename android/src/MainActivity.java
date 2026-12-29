package life.tanggang.squeeze.privateapp;

import android.app.Activity;
import android.app.AlertDialog;
import android.content.*;
import android.graphics.Insets;
import android.net.Uri;
import android.webkit.*;
import java.io.ByteArrayOutputStream;
import java.io.InputStream;
import org.json.JSONException;
import android.os.*;
import android.view.*;
import android.widget.*;
import java.util.Locale;
import java.util.concurrent.Executors;
import java.util.concurrent.ExecutorService;
import org.json.JSONArray;
import org.json.JSONObject;

/** Native Android shell. The offline UI and the GPU engine use independent WebViews. */
public final class MainActivity extends Activity {
    private static final int MATCH_MS = 300_000;
    private static final String UI = "https://appassets.androidplatform.net/mobile.html";
    // Keep leave and next ordered even when Android replaces this Activity.
    private static final ExecutorService io = Executors.newSingleThreadExecutor();
    private final Handler main = new Handler(Looper.getMainLooper());
    private SharedPreferences prefs;
    private Hub hub;
    private Engine engine;
    private PowerManager power;
    private WebView web;
    private boolean loaded, boardRequested, checking, connected;
    private Boolean matchingOpen;
    private boolean light, joined, busy, fetching, foreground, destroyed;
    private boolean background, watchingPower, waiting;
    private static final long REVIEW_WINDOW_MS = 300_000;
    private static final int ASK_NOTIFICATIONS = 36;
    private volatile boolean running;
    private int submitted, battery = -1, heat, temperature;
    private boolean powered;
    private volatile int generation;
    private long end, nextAllowed, reviewUntil, rankingDue;
    // A finished match the Hub hasn't confirmed yet. Kept until it is, or until its lease runs out.
    private Finished unsent;
    private int drops; // Connection failures in a row.
    private boolean ended; // The Hub refused this key for good.
    private String updateVersion = "";
    private long updateChecked = -1;
    private static final class Finished {
        final String id, lease;
        final JSONObject output;
        final int seconds;
        final long until;
        boolean counted;
        Finished(String id, String lease, JSONObject output, int seconds, long until) {
            this.id = id; this.lease = lease; this.output = output; this.seconds = seconds; this.until = until;
        }
    }
    private boolean boardVisible, refreshAgain;
    private final Runnable review = () -> {
        if (foreground && joined && SystemClock.elapsedRealtime() < reviewUntil) refresh();
    };
    private final Runnable rerank = () -> {
        if (foreground && joined && rankingDue > 0) {
            rankingDue = 0;
            boardRequested = boardVisible;
            refresh();
        }
    };
    private String mode, route = "", lease, status = "Ready when you are.";
    private JSONObject me, boardData;
    private final BroadcastReceiver receiver = new BroadcastReceiver() {
        @Override public void onReceive(Context c, Intent i) {
            if (PowerManager.ACTION_POWER_SAVE_MODE_CHANGED.equals(i.getAction())) { safetyChanged(); return; }
            int level = i.getIntExtra(BatteryManager.EXTRA_LEVEL, -1);
            int scale = i.getIntExtra(BatteryManager.EXTRA_SCALE, 0);
            battery = level >= 0 && scale > 0 ? level * 100 / scale : -1;
            powered = i.getIntExtra(BatteryManager.EXTRA_PLUGGED, 0) != 0;
            temperature = i.getIntExtra(BatteryManager.EXTRA_TEMPERATURE, 0);
            safetyChanged();
        }
    };
    private final PowerManager.OnThermalStatusChangedListener thermal = level -> {
        heat = level;
        safetyChanged();
    };
    private final Runnable tick = new Runnable() {
        @Override public void run() {
            if (!current(generation)) return;
            render();
            main.postDelayed(this, 1000);
        }
    };

    @Override protected void onCreate(Bundle saved) {
        super.onCreate(saved);
        prefs = getSharedPreferences("preferences", MODE_PRIVATE);
        light = prefs.getBoolean("light", false);
        background = prefs.getBoolean("background", false);
        mode = prefs.getString("mode", "auto");
        power = getSystemService(PowerManager.class);
        hub = new Hub(this, Build.BASE);
        engine = new Engine(this);
        joined = hub.joined();
        FrameLayout root = new FrameLayout(this);
        web = new WebView(this);
        if (android.os.Build.VERSION.SDK_INT >= 30) getWindow().setDecorFitsSystemWindows(false);
        root.setOnApplyWindowInsetsListener((v, insets) -> {
            if (android.os.Build.VERSION.SDK_INT >= 30) {
                Insets pad = insets.getInsets(WindowInsets.Type.systemBars() | WindowInsets.Type.displayCutout()
                        | WindowInsets.Type.ime());
                v.setPadding(pad.left, pad.top, pad.right, pad.bottom);
                return WindowInsets.CONSUMED;
            }
            return insets;
        });
        root.addView(web, -1, -1);
        setContentView(root);
        applyTheme();
        if (android.os.Build.VERSION.SDK_INT >= 33) {
            getOnBackInvokedDispatcher().registerOnBackInvokedCallback(
                android.window.OnBackInvokedDispatcher.PRIORITY_DEFAULT, this::handleBack);
        }
        loadUi();
    }


    private void applyTheme() {
        int color = light ? 0xfff8f8fa : 0xff101113;
        web.setBackgroundColor(color);
        getWindow().getDecorView().setBackgroundColor(color);
        int flags = View.SYSTEM_UI_FLAG_LIGHT_STATUS_BAR | View.SYSTEM_UI_FLAG_LIGHT_NAVIGATION_BAR;
        View decor = getWindow().getDecorView();
        int old = decor.getSystemUiVisibility();
        decor.setSystemUiVisibility(light ? old | flags : old & ~flags);
    }

    private void loadUi() {
        WebSettings settings = web.getSettings();
        settings.setAllowContentAccess(false);
        settings.setAllowFileAccess(false);
        settings.setBlockNetworkLoads(true);
        settings.setCacheMode(WebSettings.LOAD_NO_CACHE);
        settings.setJavaScriptEnabled(true);
        web.setImportantForAutofill(View.IMPORTANT_FOR_AUTOFILL_NO_EXCLUDE_DESCENDANTS);
        web.setSaveEnabled(false);
        web.setWebViewClient(new WebViewClient() {
            @Override public boolean shouldOverrideUrlLoading(WebView view, WebResourceRequest request) {
                return true;
            }
            @Override public WebResourceResponse shouldInterceptRequest(WebView view, WebResourceRequest request) {
                // Android routes loadDataWithBaseURL and embedded fonts here as data:.
                if ("data".equals(request.getUrl().getScheme())) return null;
                return new WebResourceResponse("text/plain", "UTF-8", null);
            }
            @Override public void onPageFinished(WebView view, String url) {
                loaded = UI.equals(url);
                render();
            }
            @Override public boolean onRenderProcessGone(WebView view, RenderProcessGoneDetail detail) {
                loaded = false;
                stop("Stopped after a display error.");
                finish();
                return true;
            }
        });
        web.addJavascriptInterface(new Commands(), "Native");
        try (InputStream in = getAssets().open("mobile.html");
             ByteArrayOutputStream out = new ByteArrayOutputStream()) {
            byte[] buffer = new byte[8192];
            int n;
            while ((n = in.read(buffer)) > 0) out.write(buffer, 0, n);
            web.loadDataWithBaseURL(UI, out.toString("UTF-8"), "text/html", "UTF-8", UI);
        } catch (java.io.IOException e) { finish(); }
    }

    private void handleBack() {
        if (!loaded) { finish(); return; }
        web.evaluateJavascript("Boolean(window.squeeze?.back?.())", answer -> {
            if (!destroyed && !"true".equals(answer)) finish();
        });
    }

    @Override public void onBackPressed() { handleBack(); }

    private void checkRelease() {
        long now = SystemClock.elapsedRealtime();
        if (destroyed || !foreground || (updateChecked >= 0 && now - updateChecked < 86_400_000L)) return;
        updateChecked = now;
        new Thread(() -> {
            try {
                String latest = hub.latestVersion();
                if (!isNewer(latest, Build.VERSION)) return;
                main.post(() -> { if (!destroyed) { updateVersion = latest; render(); } });
            } catch (Exception offline) { main.post(() -> updateChecked = -1); /* Asked again the next time the app opens. */ }
        }, "SqueezeUpdate").start();
    }

    static boolean isNewer(String latest, String current) {
        String pattern = "[0-9]{1,6}[.][0-9]{1,6}[.][0-9]{1,6}";
        if (!latest.matches(pattern) || !current.matches(pattern)) return false;
        String[] a = latest.split("[.]"), b = current.split("[.]");
        for (int i = 0; i < 3; i++) {
            int diff = Integer.parseInt(a[i]) - Integer.parseInt(b[i]);
            if (diff != 0) return diff > 0;
        }
        return false;
    }

    @Override protected void onResume() {
        super.onResume();
        foreground = true;
        web.onResume();
        main.postDelayed(this::checkRelease, 3000);
        if (background && !SessionService.available(this)) {
            stop("Stopped because notifications are disabled.");
            setBackground(false);
            say("Background sessions are off. Allow notifications in Android Settings to enable them.");
        }
        if (!watchingPower) {
            heat = power.getCurrentThermalStatus();
            power.addThermalStatusListener(thermal);
            IntentFilter filter = new IntentFilter(Intent.ACTION_BATTERY_CHANGED);
            filter.addAction(PowerManager.ACTION_POWER_SAVE_MODE_CHANGED);
            Intent initial = registerReceiver(receiver, filter);
            watchingPower = true;
            if (initial != null) receiver.onReceive(this,initial);
        }
        render();
        if (joined) {
            // Recheck receipts after sleep, including sessions submitted while the UI was paused.
            reviewUntil = SystemClock.elapsedRealtime() + REVIEW_WINDOW_MS;
            boardRequested = boardVisible;
            refresh();
            scheduleFollowup();
        } else checkHub();
    }

    @Override protected void onPause() {
        foreground = false;
        main.removeCallbacks(review);
        main.removeCallbacks(rerank);
        if (!background) stop("Stopped when the app left the foreground.");
        web.onPause();
        if (!running) unwatch();
        super.onPause();
    }

    private void unwatch() {
        if (!watchingPower) return;
        unregisterReceiver(receiver);
        power.removeThermalStatusListener(thermal);
        watchingPower = false;
    }

    private void setBackground(boolean enabled) {
        background = enabled;
        prefs.edit().putBoolean("background",enabled).apply();
        render();
    }

    private void enableBackground() {
        boolean allowed = SessionService.available(this);
        setBackground(allowed);
        say(allowed ? "Ready when you are."
                : "Allow notifications in Android Settings to run in the background.");
    }

    @Override public void onRequestPermissionsResult(int requestCode, String[] permissions, int[] results) {
        super.onRequestPermissionsResult(requestCode,permissions,results);
        if (requestCode == ASK_NOTIFICATIONS && !destroyed && joined && !running) enableBackground();
    }

    @Override protected void onDestroy() {
        destroyed = true;
        stop("Stopped.");
        unwatch();
        engine.destroy();
        web.removeJavascriptInterface("Native");
        ((ViewGroup)web.getParent()).removeView(web);
        web.destroy();
        main.removeCallbacksAndMessages(null);
        super.onDestroy();
    }

    private String unsafe() {
        if (battery < 0) return "Waiting for a battery reading.";
        if (battery <= 20 && !powered) return "Connect power to continue at 20% or lower.";
        if (power.isPowerSaveMode()) return "Battery Saver is active. Matching is paused.";
        if (heat >= PowerManager.THERMAL_STATUS_MODERATE || temperature >= 380)
            return "Let your phone cool down before starting again.";
        return null;
    }

    private void safetyChanged() {
        render();
        if (running && unsafe() != null) stop("Session stopped for battery protection. Start again when ready.");
    }

    private String batteryText() {
        if (battery < 0) return "Reading battery…";
        return battery + "% battery" + (powered ? " · Plugged in" : "") +
              (temperature > 0 ? String.format(Locale.US, " · %.1f °C", temperature / 10.0) : "") +
              (heat >= 2 ? " · Cooling needed" : "");
    }

    private boolean current(int gen) {
        if (destroyed || (!foreground && !background) || !running || gen != generation) return false;
        if (SystemClock.elapsedRealtime() >= end) stop("Session complete. Thank you for helping.");
        else if (unsafe() != null) stop("Session stopped for battery protection. Start again when ready.");
        return running;
    }

    private void start() {
        if (!foreground || !joined || running || busy || ended || hub.pendingRestore()) return;
        if (unsafe() != null) { render(); return; }
        if (nextAllowed > SystemClock.elapsedRealtime()) { say("The Hub requested a short break. Try again later."); return; }
        generation++;
        end = SystemClock.elapsedRealtime() + MATCH_MS;
        running = true;
        waiting = true;
        if (background && !SessionService.start(this,end,this::stop)) {
            stop("Could not start the session notification.");
            return;
        }
        submitted = 0;
        drops = 0;
        route = "";
        if (!background) getWindow().addFlags(WindowManager.LayoutParams.FLAG_KEEP_SCREEN_ON);
        status = "Looking for an archive match…";
        render();
        tick.run();
        poll(generation);
    }

    /** Stopping with a finished match in hand: send it once more, then hand the lease back. */
    private void handIn(Finished work) {
        io.execute(() -> {
            try {
                JSONObject result = hub.result(work.id, work.lease, work.output, work.seconds);
                if (result.optBoolean("ok") && result.optBoolean("completed")) {
                    main.post(() -> {
                        if (destroyed || !joined) return;
                        if (!running && !work.counted) submitted++;
                        work.counted = true;
                        reviewUntil = SystemClock.elapsedRealtime() + REVIEW_WINDOW_MS;
                        render();
                        refresh();
                    });
                    return;
                }
            } catch (Exception ignored) { /* Fall through and give the job back. */ }
            try { hub.leave(work.lease); } catch (Exception ignored) { /* Short leases expire server-side. */ }
        });
    }

    private void leave(String held) {
        io.execute(() -> { try { hub.leave(held); } catch (Exception ignored) { /* Short leases expire server-side. */ } });
    }

    private void stop(String why) {
        if (!running) return;
        running = false;
        waiting = false;
        if (background) SessionService.stop(this);
        if (!foreground) unwatch();
        generation++;
        main.removeCallbacks(tick);
        engine.stop();
        getWindow().clearFlags(WindowManager.LayoutParams.FLAG_KEEP_SCREEN_ON);
        if (unsent != null && SystemClock.elapsedRealtime() < unsent.until) handIn(unsent);
        else leave(lease);
        unsent = null;
        lease = null;
        status = why;
        if (!destroyed) render();
    }

    private void poll(int gen) {
        if (!current(gen)) return;
        if (nextAllowed > SystemClock.elapsedRealtime()) {
            main.postDelayed(() -> poll(gen),nextAllowed-SystemClock.elapsedRealtime()); return;
        }
        io.execute(() -> {
            try {
                if (!running || gen != generation) return;
                JSONObject response = hub.next();
                main.post(() -> {
                    connected = true;
                    drops = 0;
                    JSONObject job = response.optJSONObject("job");
                    if (!current(gen)) {
                        if (job != null) leave(job.optString("lease_id", null));
                        return;
                    }
                    if (job == null) {
                        waiting = true;
                        String reason = response.optString("reason");
                        if (reason.equals("waiting for approval")) { stop("Waiting for Hub approval."); return; }
                        if (reason.contains("isn't open")) { stop("Matching is closed at the Hub."); return; }
                        say(reason.equals("already busy") ? "A previous job is still active." : "Standing by. No posts to compare right now.");
                        refresh();
                        later(gen, Math.max(10, response.optInt("retry_after", 30)));
                        return;
                    }
                    waiting = false;
                    lease = job.optString("lease_id", "");
                    String id = job.optString("id", "");
                    JSONObject input = job.optJSONObject("input");
                    if (!"archive.match".equals(job.optString("kind")) || input == null ||
                        !id.matches("[a-zA-Z0-9_-]{1,100}") || !lease.matches("[a-zA-Z0-9_-]{1,100}")) {
                        stop("Unexpected job returned to the Hub.");
                        return;
                    }
                    say("Comparing public posts to spot duplicates…");
                    long then = SystemClock.elapsedRealtime();
                    String held = lease;
                    long until = then + Math.max(10, Math.min(3600, job.optInt("lease_seconds", 60))) * 1000L;
                    Runnable timeout = () -> { if (current(gen)) stop("Matching timed out. Try again."); };
                    main.postDelayed(timeout, 15000);
                    engine.match(input, mode, (output, used, error) -> {
                        main.removeCallbacks(timeout);
                        if (!current(gen)) return;
                        if (output == null || error != null) { stop("Unable to verify this packet. Job returned."); return; }
                        route = used;
                        render();
                        unsent = new Finished(id, held, output, (int)((SystemClock.elapsedRealtime() - then) / 1000), until);
                        submit(gen, unsent);
                    });
                });
            } catch (Exception e) { main.post(() -> failed(gen, e)); }
        });
    }

    private void submit(int gen, Finished work) {
        io.execute(() -> {
            try {
                if (!running || gen != generation) return;
                JSONObject result = hub.result(work.id, work.lease, work.output, work.seconds);
                main.post(() -> {
                    if (unsent == work) unsent = null;
                    if (destroyed || !joined) return;
                    if (!result.optBoolean("ok") || !result.optBoolean("completed")) {
                        if (current(gen)) stop("Hub did not confirm receipt.");
                        return;
                    }
                    // A receipt can race Stop. It still belongs to this account.
                    reviewUntil = SystemClock.elapsedRealtime() + REVIEW_WINDOW_MS;
                    if (!work.counted && (gen == generation || (!running && gen + 1 == generation))) submitted++;
                    work.counted = true;
                    if (current(gen)) {
                        connected = true;
                        drops = 0;
                        lease = null;
                        say(result.optBoolean("pending") ? "Submitted for archive review." : "Submission confirmed.");
                        later(gen, 4);
                    }
                    if (fetching) refreshAgain = true;
                    else refresh();
                    scheduleFollowup();
                });
            } catch (Exception e) { main.post(() -> failed(gen, e)); }
        });
    }

    private void later(int gen, int seconds) {
        main.postDelayed(() -> poll(gen), Math.min(seconds, 600) * 1000L);
    }

    private void failed(int gen, Exception e) {
        if (!current(gen)) return;
        connected = e instanceof Hub.ApiError;
        if (e instanceof Hub.ApiError) {
            Hub.ApiError err = (Hub.ApiError)e;
            if (err.status == 429) {
                nextAllowed = SystemClock.elapsedRealtime() + Math.max(1, err.retryAfter) * 1000L;
                if (lease != null) { stop("Hub busy. Job returned. Try again later."); return; }
                waiting = true;
                say("Hub busy. Waiting to retry.");
                later(gen, Math.max(1, err.retryAfter));
                return;
            }
            if (err.status == 409) { unsent = null; stop("Lease ended. Refresh to check your credit."); return; }
            if (err.status == 401) { ended = true; unsent = null; stop(err.getMessage()); return; }
        }
        // A dropped connection or a Hub hiccup doesn't end the session. Finished work is kept and sent again.
        if (!(e instanceof Hub.ApiError) ? e instanceof java.io.IOException : ((Hub.ApiError)e).status >= 500) {
            connected = false;
            int wait = Math.min(30, 3 << Math.min(drops++, 4));
            Finished work = unsent;
            if (work != null && SystemClock.elapsedRealtime() + wait * 1000L < work.until) {
                say("Connection lost. Your finished match is kept and will be sent again.");
                main.postDelayed(() -> { if (current(gen) && unsent == work) submit(gen, work); }, wait * 1000L);
                return;
            }
            unsent = null;
            lease = null; // Too late to send. The Hub has already given the job to someone else.
            waiting = true;
            say("Connection lost. Trying again.");
            later(gen, wait);
            return;
        }
        stop("Connection interrupted. Check the Hub and refresh.");
    }

    private void checkHub() {
        if (joined || checking || destroyed || !foreground || busy) return;
        checking = true;
        connected = false;
        matchingOpen = null;
        render();
        io.execute(() -> {
            Boolean result = null;
            try { result = hub.browserOpen(); } catch (Exception ignored) { }
            Boolean open = result;
            main.post(() -> {
                checking = false;
                if (joined || destroyed) return;
                matchingOpen = open;
                connected = open != null;
                render();
            });
        });
    }

    private void scheduleFollowup() {
        main.removeCallbacks(review);
        main.removeCallbacks(rerank);
        if (!foreground || destroyed || !joined) return;
        long now = SystemClock.elapsedRealtime();
        long wait = Math.max(12000, nextAllowed - now);
        if (now + wait <= reviewUntil) main.postDelayed(review, wait);
        if (rankingDue > 0) main.postDelayed(rerank, Math.max(0, Math.max(rankingDue, nextAllowed) - now));
    }

    private void showProfile(JSONObject profile) {
        if (destroyed || !joined) return;
        long previous = me == null ? -1 : me.optLong("points", -1);
        me = profile;
        ended = false;
        connected = true;
        JSONObject quality = me.optJSONObject("quality");
        if (quality != null && quality.optInt("pending", -1) == 0) reviewUntil = 0;
        if (previous >= 0 && previous != me.optLong("points", previous)) {
            // Leaderboard generations last 30 seconds, plus five seconds of edge cache.
            rankingDue = SystemClock.elapsedRealtime() + 36000;
        }
        render();
    }

    private void refresh() {
        if (!joined || fetching || destroyed || !foreground || nextAllowed > SystemClock.elapsedRealtime()) return;
        fetching = true;
        render();
        boolean board = boardRequested;
        boardRequested = false;
        io.execute(() -> {
            try {
                JSONObject profile = hub.me();
                main.post(() -> showProfile(profile));
                if (board) {
                    JSONObject data = hub.leaderboard();
                    main.post(() -> { if (!destroyed && joined) { boardData = data; render(); } });
                }
            } catch (Exception e) {
                main.post(() -> { if (e instanceof Hub.ApiError && ((Hub.ApiError)e).status == 429)
                    nextAllowed = SystemClock.elapsedRealtime() + ((Hub.ApiError)e).retryAfter * 1000L;
                    if (!destroyed && joined) {
                        connected = e instanceof Hub.ApiError;
                        if (e instanceof Hub.ApiError && ((Hub.ApiError)e).status == 401 && !hub.pendingRestore()) ended = true;
                        say(hub.pendingRestore() ? "Restore not confirmed. Refresh or retry with the same code."
                            : e instanceof Hub.ApiError ? e.getMessage() : "Couldn’t refresh. Showing the last available figures.");
                    } });
            } finally {
                main.post(() -> {
                    fetching = false;
                    render();
                    scheduleFollowup();
                    if (boardRequested || refreshAgain) {
                        refreshAgain = false;
                        refresh();
                    }
                });
            }
        });
    }

    private void restoreDialog() {
        EditText field = new EditText(this);
        field.setHint("SQZR-…");
        field.setSingleLine();
        field.setInputType(android.text.InputType.TYPE_CLASS_TEXT | android.text.InputType.TYPE_TEXT_VARIATION_PASSWORD);
        field.setImportantForAutofill(View.IMPORTANT_FOR_AUTOFILL_NO);
        field.setSaveEnabled(false);
        field.setImeOptions(android.view.inputmethod.EditorInfo.IME_FLAG_NO_PERSONALIZED_LEARNING);
        AlertDialog dialog = new AlertDialog.Builder(this).setTitle("Restore this juicer")
                .setMessage("Enter your single-use recovery code. Your points, name and history move here. The previous installation will lose access.")
                .setView(field).setNegativeButton("Cancel", null)
                .setPositiveButton("Restore", (d,i) -> account("restore",field.getText().toString().trim().toUpperCase(Locale.ROOT)))
                .create();
        dialog.getWindow().addFlags(WindowManager.LayoutParams.FLAG_SECURE);
        dialog.setOnDismissListener(d -> field.setText(""));
        dialog.show();
    }

    private void issueDialog() {
        new AlertDialog.Builder(this).setTitle("Create a recovery code?")
            .setMessage("This replaces any earlier code. Anyone with the new code can take over this juicer. Save it privately away from this phone.")
            .setNegativeButton("Cancel",null).setPositiveButton("Create code",(d,i)->{
                if (!foreground || busy || running || !joined) return;
                busy = true;
                say("Creating recovery code…");
                io.execute(() -> {
                    try {
                        String code = hub.issueRecovery();
                        main.post(() -> {
                            busy = false;
                            if (destroyed) return;
                            if (!foreground) { say("Create another recovery code to save it privately."); return; }
                            TextView text = new TextView(this);
                            text.setTypeface(android.graphics.Typeface.MONOSPACE);
                            text.setTextSize(17);
                            text.setPadding(52,24,52,24);
                            text.setText(code);
                            text.setTextIsSelectable(true);
                            text.setSaveEnabled(false);
                            AlertDialog result = new AlertDialog.Builder(this).setTitle("Save your recovery code")
                                .setMessage("Shown once. Store in a password manager. Never share this code, including with support.")
                                .setView(text).setPositiveButton("Done",null).create();
                            result.getWindow().addFlags(WindowManager.LayoutParams.FLAG_SECURE);
                            result.setOnDismissListener(x -> text.setText(""));
                            result.show();
                            say("Recovery code created.");
                            refresh();
                        });
                    } catch (Exception e) {
                        main.post(() -> {
                            busy = false;
                            if (!destroyed) say("No code received. Create a fresh code before removing this phone.");
                        });
                    }
                });
            }).show();
    }

    private void account(String action, String value) {
        if (busy || running) return;
        if (action.equals("name") && !value.isEmpty() && !value.matches("[a-zA-Z0-9_]{3,20}")) {
            say("Use 3–20 letters, numbers or underscores."); return;
        }
        if (action.equals("restore") && !value.matches("SQZR-[0-9A-F]{32}")) { say("Check the recovery code and try Restore again."); return; }
        if (action.equals("join") && value.regionMatches(true,0,"SQZR-",0,5)) { say("Use Restore instead of Join for a recovery code."); return; }
        if (action.equals("join") && !value.matches("[a-zA-Z0-9_-]{1,64}")) { say("Check the one-time code."); return; }
        busy = true;
        say("Connecting…");
        io.execute(() -> {
            try {
                if (action.equals("join")) hub.join(value);
                else if (action.equals("restore")) hub.restore(value);
                else if (action.equals("name")) hub.setName(value);
                else hub.forget();
                main.post(() -> {
                    if (destroyed) return;
                    busy = false;
                    joined = hub.joined();
                    ended = false;
                    matchingOpen = null;
                    connected = joined;
                    boardRequested = false;
                    if (!joined) {
                        setBackground(false);
                        me = boardData = null; submitted = 0; route = "";
                        boardVisible = refreshAgain = false;
                        reviewUntil = rankingDue = nextAllowed = 0;
                        scheduleFollowup();
                    }
                    status = action.equals("restore") ? "Juicer restored. Create a fresh recovery code in Settings."
                        : action.equals("name") ? (value.isEmpty() ? "Public name removed." : "Leaderboard name saved.")
                        : joined ? "Ready when you are." : "Juicer removed from this phone.";
                    if (action.equals("name")) rankingDue = SystemClock.elapsedRealtime() + 36000;
                    render();
                    if (joined) refresh(); else checkHub();
                });
            } catch (Exception e) {
                main.post(() -> {
                    busy = false;
                    connected = e instanceof Hub.ApiError;
                    if (!destroyed && action.equals("restore")) {
                        joined = hub.joined();
                        if (joined) {
                            say("Checking your saved restore request…");
                            refresh();
                        } else say(e instanceof Hub.ApiError && ((Hub.ApiError)e).status == 429
                            ? e.getMessage() : "Restore unsuccessful. Check your code and connection. A used code cannot be reused.");
                        return;
                    }
                    if (!destroyed) say(e instanceof Hub.ApiError ? e.getMessage() : "Connection failed. Check the Hub and try again.");
                });
            }
        });
    }

    private void say(String text) {
        status = text;
        render();
    }

    private String remaining() {
        long seconds = Math.max(0, end - SystemClock.elapsedRealtime() + 999) / 1000;
        return String.format(Locale.US, "%02d:%02d", seconds / 60, seconds % 60);
    }

    // Only commands are accepted from the signed, self-contained UI. No Java method
    // exposed to it returns account state, raw Hub responses or credentials.
    private final class Commands {
        @JavascriptInterface public void send(String json) {
            if (json == null || json.length() > 512) return;
            try {
                JSONObject action = new JSONObject(json);
                String cmd = action.getString("cmd");
                Object value = action.opt("value");
                main.post(() -> dispatch(cmd, value));
            } catch (JSONException ignored) { }
        }
    }

    private void dispatch(String cmd, Object raw) {
        if (!foreground || destroyed || !loaded || !UI.equals(web.getUrl())) return;
        String value = raw instanceof String ? ((String)raw).trim() : "";
        switch (cmd) {
            case "background":
                if (!joined || running || busy || !(raw instanceof Boolean)) return;
                if (!(Boolean)raw) {
                    setBackground(false);
                    say("Ready when you are.");
                } else if (android.os.Build.VERSION.SDK_INT >= 33 &&
                        checkSelfPermission(android.Manifest.permission.POST_NOTIFICATIONS)
                        != android.content.pm.PackageManager.PERMISSION_GRANTED) {
                    requestPermissions(new String[]{android.Manifest.permission.POST_NOTIFICATIONS},ASK_NOTIFICATIONS);
                } else enableBackground();
                break;
            case "theme":
                if (!(raw instanceof Boolean)) break;
                light = (Boolean)raw;
                prefs.edit().putBoolean("light",light).apply();
                applyTheme();
                render();
                break;
            case "mode":
                if (running || !("auto".equals(value) || "cpu".equals(value) || "gpu".equals(value))) break;
                mode = value;
                route = "";
                prefs.edit().putString("mode",mode).apply();
                render();
                break;
            case "start": start(); break;
            case "stop": stop("Session stopped."); break;
            case "refresh": if (joined) refresh(); else checkHub(); break;
            case "board":
                boardVisible = joined && !Boolean.FALSE.equals(raw);
                boardRequested = boardVisible;
                if (boardVisible) refresh();
                break;
            case "join":
                if (!joined && raw instanceof String) account(cmd,value);
                break;
            case "restore":
                if ((!joined || hub.pendingRestore()) && !busy && !running) restoreDialog();
                break;
            case "pair":
                if (!joined || busy || running || me == null || !(raw instanceof JSONObject)) {
                    web.evaluateJavascript("window.pairReply({error:true})",null);
                    break;
                }
                io.execute(() -> {
                    String reply;
                    try {
                        reply = fields(hub.pair((JSONObject)raw),"crate","device","owner","name","tag","points",
                            "devices","pending","code","expires","qr","ref","ok").toString();
                    } catch (Exception e) { reply = "{\"error\":true}"; }
                    String script = "window.pairReply(JSON.parse("+JSONObject.quote(reply)+"))";
                    main.post(() -> { if (!destroyed) web.evaluateJavascript(script,null); });
                });
                break;
            case "issue":
                if (joined && !busy && !running && me != null) issueDialog();
                break;
            case "name":
                if (joined && raw instanceof String) account(cmd,value);
                break;
            case "update":
                if (!Build.TEST && !updateVersion.isEmpty()) {
                    try { startActivity(new Intent(Intent.ACTION_VIEW, Uri.parse(Build.BASE + "/#join"))); }
                    catch (ActivityNotFoundException e) { say("Visit gpu.tanggang.life in your browser to update."); }
                }
                break;
            case "getCode":
                if (!joined && !Build.TEST) {
                    try { startActivity(new Intent(Intent.ACTION_VIEW, Uri.parse(Build.BASE + "/#join"))); }
                    catch (ActivityNotFoundException e) { say("Open gpu.tanggang.life in your browser for a join code."); }
                }
                break;
            case "forget":
                if (!joined || running || busy) break;
                if (ended) {
                    new AlertDialog.Builder(this).setTitle("Join again?")
                        .setMessage("The Hub no longer accepts this phone's key, so removing it loses nothing. Next, enter a new join code, or restore with a recovery code to keep your points.")
                        .setNegativeButton("Not now",null).setPositiveButton("Join again",(d,i)->account("forget","")).show();
                    break;
                }
                new AlertDialog.Builder(this).setTitle("Lose access to this juicer?")
                    .setMessage("Save a recovery code before removing this key. Without it you may permanently lose access. A new join code starts at zero.")
                    .setNegativeButton("Keep juicer",null).setPositiveButton("Remove key",(d,i)->account("forget","")).show();
                break;
            default: break;
        }
    }

    // Project only fields used by the local dashboard. Job payloads, leases and
    // registration responses remain on the native side.
    private static JSONObject fields(JSONObject source, String... keys) throws JSONException {
        JSONObject out = new JSONObject();
        if (source != null) for (String key : keys) out.put(key,source.opt(key));
        return out;
    }
    private static JSONArray rows(JSONObject source, String key, int limit, String... keys) throws JSONException {
        JSONArray out = new JSONArray();
        JSONArray items = source.optJSONArray(key);
        if (items != null) {
            for (int i=0; i<Math.min(limit,items.length()); i++)
                out.put(fields(items.optJSONObject(i),keys));
        }
        return out;
    }
    private JSONObject profile() throws JSONException {
        JSONObject out = fields(me,"device_id","linked","username","tag","jobs_done","points","hours_given","streak","status","recovery_ready");
        out.put("week",fields(me.optJSONObject("week"),"rank","oranges","of"));
        out.put("quality",fields(me.optJSONObject("quality"),"accepted","pending","returned"));
        out.put("history",rows(me,"history",20,"type","at","quality","points","leads","findings"));
        out.put("badges",rows(me,"badges",20,"label","id"));
        JSONObject archive = me.optJSONObject("archive");
        if (archive != null) {
            JSONObject progress = fields(archive,"done","total");
            JSONObject lanes = archive.optJSONObject("lanes");
            if (lanes != null) {
                JSONObject counts = new JSONObject();
                for (String key : new String[]{"discovery","ocr","rapid","matching","links"})
                    if (lanes.has(key)) counts.put(key,fields(lanes.optJSONObject(key),"done","total"));
                progress.put("lanes",counts);
            }
            out.put("archive",progress);
        }
        return out;
    }

    private void render() {
        if (destroyed || !loaded || !foreground) return;
        try {
            String reason = unsafe();
            JSONObject state = new JSONObject()
                .put("version",Build.VERSION).put("updateVersion",updateVersion).put("ended",ended)
                .put("connected",connected).put("online",connected).put("checking",checking)
                .put("matchingOpen",matchingOpen == null ? JSONObject.NULL : matchingOpen)
                .put("fetching",fetching)
                .put("restoring",hub.pendingRestore())
                .put("background",background).put("waiting",waiting)
                .put("joined",joined).put("running",running).put("busy",busy).put("light",light)
                .put("mode",mode).put("route",route).put("status",status)
                .put("submitted",submitted).put("remaining",running ? remaining() : "05:00")
                .put("batteryText",batteryText()).put("safe",reason == null)
                .put("unsafe",reason == null ? "" : reason).put("testing",Build.TEST)
                .put("me",me == null ? JSONObject.NULL : profile())
                .put("boardData",boardData == null ? JSONObject.NULL : new JSONObject()
                    .put("rows",rows(boardData,"rows",50,"rank","name","tag","tier","oranges","hours","streak"))
                    .put("totals",fields(boardData.optJSONObject("totals"),"juicers","oranges")));
            web.evaluateJavascript("window.squeeze.render(JSON.parse(" + JSONObject.quote(state.toString()) + "))",null);
        } catch (JSONException ignored) { /* Skip an invalid snapshot. */ }
    }
}
