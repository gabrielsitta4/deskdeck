package com.deskdeck.panel;

import android.app.Notification;
import android.app.NotificationChannel;
import android.app.NotificationManager;
import android.app.Service;
import android.app.admin.DevicePolicyManager;
import android.content.ComponentName;
import android.content.Intent;
import android.os.IBinder;
import android.os.PowerManager;
import android.os.SystemClock;
import java.io.IOException;
import java.net.HttpURLConnection;
import java.net.URL;

public class WatchService extends Service {
    static final String CHANNEL = "watch";
    static final long CHECK_MS = 5000;
    static final long AWAY_MS = 30000;
    static final long WAKE_MS = 3000;
    static final int TIMEOUT_MS = 3000;

    volatile boolean running = true;
    PowerManager.WakeLock keepChecking;

    @Override public void onCreate() {
        super.onCreate();
        NotificationManager notifications = getSystemService(NotificationManager.class);
        notifications.createNotificationChannel(new NotificationChannel(CHANNEL, getString(R.string.app_name), NotificationManager.IMPORTANCE_MIN));
        startForeground(1, new Notification.Builder(this, CHANNEL).setSmallIcon(R.mipmap.ic).setContentTitle(getString(R.string.app_name)).build());
        keepChecking = getSystemService(PowerManager.class).newWakeLock(PowerManager.PARTIAL_WAKE_LOCK, "deskdeck:check");
        keepChecking.setReferenceCounted(false);
        new Thread(this::watch).start();
    }

    @Override public void onDestroy() {
        running = false;
        if (keepChecking.isHeld()) keepChecking.release();
        super.onDestroy();
    }

    @Override public IBinder onBind(Intent intent) {
        return null;
    }

    void watch() {
        PowerManager power = getSystemService(PowerManager.class);
        long seen = SystemClock.uptimeMillis();
        long shown = 0;
        boolean away = false;
        while (running) {
            long now = SystemClock.uptimeMillis();
            if (reachable()) {
                seen = now;
                if (away) {
                    away = false;
                    wake();
                }
            } else if (!away && now - seen >= AWAY_MS) {
                away = true;
                lock();
            }
            if (!away || !power.isInteractive()) {
                shown = 0;
            } else if (shown == 0) {
                shown = now;
            } else if (now - shown >= AWAY_MS) {
                shown = 0;
                lock();
            }
            SystemClock.sleep(CHECK_MS);
        }
    }

    boolean reachable() {
        try {
            HttpURLConnection connection = (HttpURLConnection) new URL(Panel.URL).openConnection();
            connection.setConnectTimeout(TIMEOUT_MS);
            connection.setReadTimeout(TIMEOUT_MS);
            connection.setRequestMethod("HEAD");
            connection.getResponseCode();
            connection.disconnect();
            return true;
        } catch (IOException e) {
            return false;
        }
    }

    void lock() {
        keepChecking.acquire();
        DevicePolicyManager policy = getSystemService(DevicePolicyManager.class);
        if (policy.isAdminActive(new ComponentName(this, AdminReceiver.class))) policy.lockNow();
    }

    void wake() {
        getSystemService(PowerManager.class)
                .newWakeLock(PowerManager.SCREEN_BRIGHT_WAKE_LOCK | PowerManager.ACQUIRE_CAUSES_WAKEUP, "deskdeck:wake")
                .acquire(WAKE_MS);
        PanelActivity.open(this);
        if (keepChecking.isHeld()) keepChecking.release();
    }
}
