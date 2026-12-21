package life.tanggang.squeeze.privateapp;

import android.app.Activity;
import android.app.Notification;
import android.app.NotificationChannel;
import android.app.NotificationManager;
import android.app.PendingIntent;
import android.app.Service;
import android.content.Context;
import android.content.Intent;
import android.os.Handler;
import android.os.IBinder;
import android.os.Looper;
import android.os.PowerManager;
import android.os.SystemClock;

/** Notification and lifetime only. The existing Activity owns the matching loop. */
public final class SessionService extends Service {
    public interface Listener { void onStop(String reason); }

    private static final String CHANNEL = "matching";
    private static final String STOP = "life.tanggang.squeeze.privateapp.STOP";
    private static final int NOTICE = 1;
    private static final String UNAVAILABLE = "Stopped. Enable session notifications to run in the background.";
    private static final String FAILED = "Stopped. Android could not keep this session active.";

    // Main-thread only. Never reconstruct a session from a notification or intent.
    private static Session current;
    private static int serial;
    private static final class Session {
        final Activity owner;
        final Listener listener;
        final long deadline;
        final int id = ++serial;

        Session(Activity owner, Listener listener, long deadline) {
            this.owner = owner;
            this.listener = listener;
            this.deadline = deadline;
        }
    }

    public static boolean available(Context context) {
        try {
            NotificationManager manager = context.getSystemService(NotificationManager.class);
            if (!manager.areNotificationsEnabled()) return false;
            NotificationChannel channel = manager.getNotificationChannel(CHANNEL);
            if (channel == null) {
                manager.createNotificationChannel(new NotificationChannel(
                        CHANNEL, "Matching sessions", NotificationManager.IMPORTANCE_LOW));
                channel = manager.getNotificationChannel(CHANNEL);
            }
            return channel != null && channel.getImportance() != NotificationManager.IMPORTANCE_NONE;
        } catch (RuntimeException e) { return false; }
    }

    public static boolean start(Activity owner, long until, Listener listener) {
        long now = SystemClock.elapsedRealtime();
        if (current != null || until <= now || owner.isFinishing() || owner.isDestroyed()) {
            listener.onStop(FAILED);
            return false;
        }
        if (!available(owner)) {
            listener.onStop(UNAVAILABLE);
            return false;
        }
        current = new Session(owner, listener, Math.min(until, now + 300_000L));
        try {
            Intent intent = new Intent(owner, SessionService.class).putExtra("id", current.id);
            if (owner.startForegroundService(intent) != null) return true;
        } catch (RuntimeException ignored) { /* Lost foreground eligibility. */ }
        current = null;
        listener.onStop(FAILED);
        return false;
    }

    public static void stop(Activity owner) {
        if (current != null && current.owner == owner) {
            current = null;
            owner.stopService(new Intent(owner, SessionService.class));
        }
    }

    private final Handler handler = new Handler(Looper.getMainLooper());
    private Session active;
    private PowerManager.WakeLock wake;

    @Override public IBinder onBind(Intent intent) { return null; }

    @Override public int onStartCommand(Intent intent, int flags, int startId) {
        if (current == null) {
            stopSelf(startId);
        } else if (intent != null && intent.getIntExtra("id", 0) == current.id) {
            if (STOP.equals(intent.getAction())) {
                finishSession("Stopped from the session notification.");
            } else if (active != current) {
                release();
                active = current;
                try {
                    if (!available(this)) {
                        finishSession(UNAVAILABLE);
                    } else {
                        startForeground(NOTICE, notification(active));
                        long remaining = active.deadline - SystemClock.elapsedRealtime();
                        if (remaining > 0) {
                            wake = getSystemService(PowerManager.class).newWakeLock(
                                    PowerManager.PARTIAL_WAKE_LOCK, "Squeeze:Matching");
                            wake.setReferenceCounted(false);
                            wake.acquire(remaining);
                        }
                        check();
                    }
                } catch (RuntimeException e) { finishSession(FAILED); }
            }
        }
        return START_NOT_STICKY;
    }

    private Notification notification(Session session) {
        Intent open = new Intent(this, MainActivity.class)
                .addFlags(Intent.FLAG_ACTIVITY_SINGLE_TOP | Intent.FLAG_ACTIVITY_CLEAR_TOP);
        Intent stop = new Intent(this, SessionService.class).setAction(STOP).putExtra("id", session.id);
        PendingIntent cancel = PendingIntent.getService(this, session.id, stop, PendingIntent.FLAG_IMMUTABLE);
        Notification.Builder builder = new Notification.Builder(this, CHANNEL)
                .setSmallIcon(R.drawable.ic_session)
                .setContentTitle("Matching archive transcripts")
                .setContentText("Time remaining in this session")
                .setContentIntent(PendingIntent.getActivity(this, 0, open, PendingIntent.FLAG_IMMUTABLE))
                .setOngoing(true).setOnlyAlertOnce(true).setCategory(Notification.CATEGORY_SERVICE)
                .setShowWhen(true).setUsesChronometer(true).setChronometerCountDown(true)
                .setWhen(System.currentTimeMillis() + (session.deadline - SystemClock.elapsedRealtime()))
                .setDeleteIntent(cancel)
                .addAction(new Notification.Action.Builder(
                        android.graphics.drawable.Icon.createWithResource(this, android.R.drawable.ic_media_pause),
                        "Stop", cancel).build());
        if (android.os.Build.VERSION.SDK_INT >= 31)
            builder.setForegroundServiceBehavior(Notification.FOREGROUND_SERVICE_IMMEDIATE);
        return builder.build();
    }

    private void check() {
        if (current == null || current != active) return;
        long remaining = active.deadline - SystemClock.elapsedRealtime();
        if (remaining <= 0) finishSession("Session complete.");
        else if (!available(this)) finishSession(UNAVAILABLE);
        else if (active.owner.isDestroyed() || active.owner.isFinishing() || wake == null || !wake.isHeld())
            finishSession(FAILED);
        else handler.postDelayed(this::check, Math.min(1000L, remaining));
    }

    private void release() {
        handler.removeCallbacksAndMessages(null);
        if (wake != null && wake.isHeld()) wake.release();
        wake = null;
    }

    private void finishSession(String reason) {
        Session session = current;
        current = active = null;
        release();
        stopForeground(STOP_FOREGROUND_REMOVE);
        stopSelf();
        if (session != null) session.listener.onStop(reason);
    }

    @Override public void onTaskRemoved(Intent rootIntent) { finishSession("Stopped when the app was dismissed."); }
    @Override public void onTimeout(int id) { finishSession("Session timed out."); }
    @Override public void onTimeout(int id, int type) { finishSession("Session timed out."); }

    @Override public void onDestroy() {
        Session session = active;
        active = null;
        release();
        if (session != null && session == current) {
            current = null;
            session.listener.onStop(FAILED);
        }
        super.onDestroy();
    }
}
