package com.deskdeck.panel;

import android.app.Activity;
import android.content.BroadcastReceiver;
import android.content.Context;
import android.content.Intent;
import android.content.IntentFilter;
import android.media.AudioAttributes;
import android.media.Ringtone;
import android.media.RingtoneManager;
import android.net.Uri;
import android.os.BatteryManager;
import android.os.Bundle;
import android.os.Handler;
import android.os.VibrationEffect;
import android.os.Vibrator;
import android.view.MotionEvent;
import android.view.View;
import android.view.WindowManager;
import android.webkit.JavascriptInterface;
import android.webkit.WebResourceError;
import android.webkit.WebResourceRequest;
import android.webkit.WebResourceResponse;
import android.webkit.WebSettings;
import android.webkit.WebView;
import android.webkit.WebViewClient;

public class PanelActivity extends Activity {
    static final long RETRY_MS = 5000;
    static final long BUZZ_MS = 120;
    static final float DIM_BRIGHTNESS = 0.03f;
    static final int FULLSCREEN = View.SYSTEM_UI_FLAG_IMMERSIVE_STICKY | View.SYSTEM_UI_FLAG_FULLSCREEN
            | View.SYSTEM_UI_FLAG_HIDE_NAVIGATION | View.SYSTEM_UI_FLAG_LAYOUT_FULLSCREEN
            | View.SYSTEM_UI_FLAG_LAYOUT_HIDE_NAVIGATION | View.SYSTEM_UI_FLAG_LAYOUT_STABLE;

    final Handler handler = new Handler();
    WebView web;
    final BatteryReceiver batteryReceiver = new BatteryReceiver(this);
    final Runnable retry = () -> web.loadUrl(Panel.URL);

    @Override protected void onCreate(Bundle state) {
        super.onCreate(state);
        getWindow().addFlags(WindowManager.LayoutParams.FLAG_KEEP_SCREEN_ON);
        WebView.setWebContentsDebuggingEnabled(true);
        web = new WebView(this);
        web.setBackgroundColor(0xff000000);
        WebSettings settings = web.getSettings();
        settings.setJavaScriptEnabled(true);
        settings.setDomStorageEnabled(true);
        settings.setTextZoom(100);
        settings.setMediaPlaybackRequiresUserGesture(false);
        web.addJavascriptInterface(this, "DeskDeck");
        web.setWebViewClient(new PanelClient(this));
        setContentView(web);
        web.loadUrl(Panel.URL);
        registerReceiver(batteryReceiver, new IntentFilter(Intent.ACTION_BATTERY_CHANGED));
        startForegroundService(new Intent(this, WatchService.class));
    }

    @Override protected void onDestroy() {
        unregisterReceiver(batteryReceiver);
        super.onDestroy();
    }

    @Override public void onWindowFocusChanged(boolean focused) {
        super.onWindowFocusChanged(focused);
        if (focused) getWindow().getDecorView().setSystemUiVisibility(FULLSCREEN);
    }

    @Override public boolean dispatchTouchEvent(MotionEvent event) {
        if (event.getActionMasked() == MotionEvent.ACTION_DOWN) callPage("deskdeckTouch");
        return super.dispatchTouchEvent(event);
    }

    @Override public void onBackPressed() {}

    @JavascriptInterface public void notify(String title) {
        Ringtone tone = RingtoneManager.getRingtone(this, Uri.parse("android.resource://" + getPackageName() + "/" + R.raw.notice));
        if (tone != null) {
            tone.setAudioAttributes(new AudioAttributes.Builder().setUsage(AudioAttributes.USAGE_NOTIFICATION).build());
            tone.play();
        }
        Vibrator vibrator = (Vibrator) getSystemService(VIBRATOR_SERVICE);
        if (vibrator != null) vibrator.vibrate(VibrationEffect.createOneShot(BUZZ_MS, VibrationEffect.DEFAULT_AMPLITUDE));
    }

    @JavascriptInterface public int batteryLevel() {
        return ((BatteryManager) getSystemService(BATTERY_SERVICE)).getIntProperty(BatteryManager.BATTERY_PROPERTY_CAPACITY);
    }

    @JavascriptInterface public boolean plugged() {
        Intent state = registerReceiver(null, new IntentFilter(Intent.ACTION_BATTERY_CHANGED));
        return state != null && state.getIntExtra(BatteryManager.EXTRA_PLUGGED, 0) != 0;
    }

    @JavascriptInterface public void dim(boolean on) {
        runOnUiThread(() -> {
            WindowManager.LayoutParams attributes = getWindow().getAttributes();
            attributes.screenBrightness = on ? DIM_BRIGHTNESS : WindowManager.LayoutParams.BRIGHTNESS_OVERRIDE_NONE;
            getWindow().setAttributes(attributes);
        });
    }

    void callPage(String function) {
        web.evaluateJavascript("window." + function + " && " + function + "()", null);
    }

    static void open(Context context) {
        context.startActivity(new Intent(context, PanelActivity.class).addFlags(Intent.FLAG_ACTIVITY_NEW_TASK));
    }

    void retryLater() {
        handler.removeCallbacks(retry);
        handler.postDelayed(retry, RETRY_MS);
    }

    static class BatteryReceiver extends BroadcastReceiver {
        final PanelActivity panel;

        BatteryReceiver(PanelActivity panel) {
            this.panel = panel;
        }

        @Override public void onReceive(Context context, Intent intent) {
            panel.callPage("deskdeckBattery");
        }
    }

    static class PanelClient extends WebViewClient {
        final PanelActivity panel;

        PanelClient(PanelActivity panel) {
            this.panel = panel;
        }

        @Override public void onReceivedError(WebView view, WebResourceRequest request, WebResourceError error) {
            if (request.isForMainFrame()) panel.retryLater();
        }

        @Override public void onReceivedHttpError(WebView view, WebResourceRequest request, WebResourceResponse response) {
            if (request.isForMainFrame()) panel.retryLater();
        }
    }
}
