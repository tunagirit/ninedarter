package com.renstek.ninedarter;

import android.Manifest;
import android.app.Activity;
import android.content.Intent;
import android.content.pm.PackageManager;
import android.graphics.Color;
import android.graphics.Insets;
import android.net.Uri;
import android.os.Build;
import android.os.Bundle;
import android.speech.tts.TextToSpeech;
import android.speech.tts.Voice;
import android.view.Gravity;
import android.view.View;
import android.view.WindowInsets;
import android.view.WindowManager;
import android.webkit.JavascriptInterface;
import android.webkit.PermissionRequest;
import android.webkit.RenderProcessGoneDetail;
import android.webkit.ValueCallback;
import android.webkit.WebChromeClient;
import android.webkit.WebResourceRequest;
import android.webkit.WebResourceResponse;
import android.webkit.WebSettings;
import android.webkit.WebView;
import android.webkit.WebViewClient;
import android.widget.Button;
import android.widget.FrameLayout;
import android.widget.LinearLayout;
import android.widget.TextView;
import java.io.OutputStream;
import java.util.Locale;
import org.json.JSONArray;
import org.json.JSONObject;

/** The app: a web view that shows the files inside the APK, plus what a browser would do for the page. */
public class MainActivity extends Activity {
  static final String HOST = "tunagirit.github.io", BASE = "/ninedarter/";
  static final int FILE = 1, SAVE = 2, CAMERA = 3;
  static MainActivity now;

  WebView web;
  FrameLayout root;
  Updater updater;
  private Files files;
  private TextToSpeech tts;
  private boolean ttsOk;
  private ValueCallback<Uri[]> picking;
  private PermissionRequest asking;
  private String saving;
  private String code; // from the browser after signing in with Google

  @SuppressWarnings("deprecation")
  @Override protected void onCreate(Bundle state) {
    super.onCreate(state);
    now = this;
    files = new Files(this);
    updater = new Updater(this);
    root = new FrameLayout(this);
    root.setBackgroundColor(getResources().getColor(R.color.bg));
    try { web = new WebView(this); } catch (RuntimeException e) { noEngine(); return; } // it is missing, switched off or being updated
    web.setBackgroundColor(getResources().getColor(R.color.bg));
    root.addView(web, new FrameLayout.LayoutParams(-1, -1));
    setContentView(root);
    root.setOnApplyWindowInsetsListener((v, in) -> {
      if (Build.VERSION.SDK_INT >= 30) {
        Insets i = in.getInsets(WindowInsets.Type.systemBars() | WindowInsets.Type.displayCutout() | WindowInsets.Type.ime());
        v.setPadding(i.left, i.top, i.right, i.bottom);
        return WindowInsets.CONSUMED;
      }
      v.setPadding(in.getSystemWindowInsetLeft(), in.getSystemWindowInsetTop(), in.getSystemWindowInsetRight(), in.getSystemWindowInsetBottom());
      return in.consumeSystemWindowInsets();
    });

    WebSettings s = web.getSettings();
    s.setJavaScriptEnabled(true);
    s.setDomStorageEnabled(true);
    s.setMediaPlaybackRequiresUserGesture(false);
    s.setAllowFileAccess(false);
    s.setAllowContentAccess(false);
    s.setTextZoom(100);
    web.setOverScrollMode(View.OVER_SCROLL_NEVER);
    web.addJavascriptInterface(new Bridge(), "NDApp");
    web.setWebViewClient(new Client());
    web.setWebChromeClient(new Chrome());
    if (state == null && (getIntent().getFlags() & Intent.FLAG_ACTIVITY_LAUNCHED_FROM_HISTORY) == 0) signedIn(getIntent());
    if (state == null || web.restoreState(state) == null) web.loadUrl("https://" + HOST + BASE);

    tts = new TextToSpeech(getApplicationContext(), (r) -> { ttsOk = r == TextToSpeech.SUCCESS; send("voices", null); });
  }

  /** No web engine on this phone: says what to install. */
  private void noEngine() {
    boolean tr = "tr".equals(Locale.getDefault().getLanguage()), chrome = Build.VERSION.SDK_INT >= 24 && Build.VERSION.SDK_INT < 29;
    String name = chrome ? "Chrome" : "Android System WebView", id = chrome ? "com.android.chrome" : "com.google.android.webview";
    int p = (int) (24 * getResources().getDisplayMetrics().density);
    LinearLayout box = new LinearLayout(this); box.setOrientation(LinearLayout.VERTICAL); box.setGravity(Gravity.CENTER); box.setPadding(p, p, p, p);
    TextView t = new TextView(this); t.setTextSize(18); t.setGravity(Gravity.CENTER);
    t.setText(tr ? "ninedarter için " + name + " gerekli. Play Store'dan yükle ya da etkinleştir, sonra uygulamayı yeniden aç." : "ninedarter needs " + name + ". Install it from the Play Store or switch it on, then open the app again.");
    Button b = new Button(this); b.setText("Play Store"); b.setOnClickListener((v) -> outside(Uri.parse("https://play.google.com/store/apps/details?id=" + id)));
    box.addView(t); box.addView(b, new LinearLayout.LayoutParams(-2, -2)); root.setFitsSystemWindows(true); root.addView(box, new FrameLayout.LayoutParams(-1, -1)); setContentView(root);
  }

  /** A page of the app stays here; others open in the phone's own apps. */
  private boolean outside(Uri u) {
    if (ours(u)) return false;
    String k = u.getScheme();
    if ("https".equals(k) || "http".equals(k) || "mailto".equals(k)) try { startActivity(new Intent(Intent.ACTION_VIEW, u).addCategory(Intent.CATEGORY_BROWSABLE)); } catch (Exception e) { /* no app for it */ }
    return true;
  }

  static boolean ours(Uri u) {
    return u != null && "https".equals(u.getScheme()) && HOST.equals(u.getHost()) && u.getPath() != null && u.getPath().startsWith(BASE);
  }

  private class Client extends WebViewClient {
    @Override public WebResourceResponse shouldInterceptRequest(WebView v, WebResourceRequest r) { return files.answer(r); }
    @Override public boolean shouldOverrideUrlLoading(WebView v, WebResourceRequest r) { return outside(r.getUrl()); }
    @SuppressWarnings("deprecation") @Override public boolean shouldOverrideUrlLoading(WebView v, String u) { return outside(Uri.parse(u)); } // before Android 7
    @Override public boolean onRenderProcessGone(WebView v, RenderProcessGoneDetail d) { root.removeAllViews(); v.destroy(); web = null; recreate(); return true; }
  }

  private class Chrome extends WebChromeClient {
    @Override public void onPermissionRequest(PermissionRequest r) {
      boolean cam = r.getResources().length == 1 && PermissionRequest.RESOURCE_VIDEO_CAPTURE.equals(r.getResources()[0]);
      if (!cam || !HOST.equals(r.getOrigin().getHost())) { r.deny(); return; } // the app never asks for the microphone
      if (Build.VERSION.SDK_INT < 23 || checkSelfPermission(Manifest.permission.CAMERA) == PackageManager.PERMISSION_GRANTED) { r.grant(r.getResources()); return; }
      if (asking != null) asking.deny();
      asking = r;
      requestPermissions(new String[] { Manifest.permission.CAMERA }, CAMERA);
    }
    @Override public void onPermissionRequestCanceled(PermissionRequest r) { if (asking == r) asking = null; }
    @Override public boolean onShowFileChooser(WebView v, ValueCallback<Uri[]> cb, FileChooserParams p) {
      if (picking != null) picking.onReceiveValue(null);
      picking = cb;
      try { startActivityForResult(p.createIntent(), FILE); } catch (Exception e) { picking = null; return false; }
      return true;
    }
  }

  @Override public void onRequestPermissionsResult(int code, String[] p, int[] g) {
    if (code != CAMERA || asking == null) return;
    if (g.length > 0 && g[0] == PackageManager.PERMISSION_GRANTED) asking.grant(asking.getResources()); else asking.deny();
    asking = null;
  }

  @Override protected void onActivityResult(int code, int result, Intent d) {
    if (code == FILE && picking != null) { picking.onReceiveValue(WebChromeClient.FileChooserParams.parseResult(result, d)); picking = null; }
    if (code == SAVE) {
      if (result == RESULT_OK && d != null && d.getData() != null && saving != null) {
        try (OutputStream o = getContentResolver().openOutputStream(d.getData())) { o.write(saving.getBytes("UTF-8")); send("saved", null); } catch (Exception e) { send("saveFail", null); }
      }
      saving = null;
    }
  }

  @Override protected void onNewIntent(Intent i) { super.onNewIntent(i); signedIn(i); }
  /** The browser brings a one-time code; only the page that asked for it can use it. */
  private void signedIn(Intent i) {
    Uri u = i == null ? null : i.getData();
    if (u == null || !u.isHierarchical() || !"com.renstek.ninedarter".equals(u.getScheme())) return;
    String c = u.getQueryParameter("code");
    synchronized (this) { code = c != null && c.matches("[\\w-]{8,200}") ? c : "-"; }
    send("signin", null);
  }

  @Override protected void onResume() { super.onResume(); updater.resume(); }
  @Override public void onBackPressed() { if (web != null && web.canGoBack()) web.goBack(); else moveTaskToBack(true); }
  @Override protected void onSaveInstanceState(Bundle b) { super.onSaveInstanceState(b); if (web != null) web.saveState(b); }
  @Override protected void onDestroy() { if (now == this) now = null; if (tts != null) tts.shutdown(); if (web != null) { root.removeAllViews(); web.destroy(); web = null; } super.onDestroy(); }

  /** Tells the page something: event "nd-native" with { type, ...more }. */
  void send(String type, JSONObject more) {
    JSONObject o = more == null ? new JSONObject() : more;
    try { o.put("type", type); } catch (Exception e) { return; }
    String js = "dispatchEvent(new CustomEvent('nd-native',{detail:" + o.toString().replace("\u2028", "").replace("\u2029", "") + "}))";
    runOnUiThread(() -> { if (web != null) web.evaluateJavascript(js, null); });
  }

  /** What the page can call as window.NDApp. */
  private class Bridge {
    @JavascriptInterface public String version() { return Updater.version(MainActivity.this); }

    /** The code from the browser, once; "-" when it came back without one. */
    @JavascriptInterface public String signIn() { synchronized (MainActivity.this) { String c = code; code = null; return c; } }

    @JavascriptInterface public void keepAwake(boolean on) {
      runOnUiThread(() -> { if (on) getWindow().addFlags(WindowManager.LayoutParams.FLAG_KEEP_SCREEN_ON); else getWindow().clearFlags(WindowManager.LayoutParams.FLAG_KEEP_SCREEN_ON); });
    }

    /** The colour behind the status and navigation bar. */
    @SuppressWarnings("deprecation")
    @JavascriptInterface public void bars(String hex) {
      final int c; try { c = Color.parseColor(hex); } catch (Exception e) { return; }
      runOnUiThread(() -> {
        root.setBackgroundColor(c); getWindow().setStatusBarColor(c); getWindow().setNavigationBarColor(c);
        View d = getWindow().getDecorView(); int f = View.SYSTEM_UI_FLAG_LIGHT_STATUS_BAR | View.SYSTEM_UI_FLAG_LIGHT_NAVIGATION_BAR;
        boolean light = 0.299 * Color.red(c) + 0.587 * Color.green(c) + 0.114 * Color.blue(c) > 160;
        if (light && Build.VERSION.SDK_INT < 23) getWindow().setStatusBarColor(0xFF000000); // white signs only
        if (light && Build.VERSION.SDK_INT < 26) getWindow().setNavigationBarColor(0xFF000000);
        d.setSystemUiVisibility(light ? d.getSystemUiVisibility() | f : d.getSystemUiVisibility() & ~f);
      });
    }

    @JavascriptInterface public String voices() {
      JSONArray a = new JSONArray();
      try { if (ttsOk) for (Voice v : tts.getVoices()) if (!v.isNetworkConnectionRequired() && !v.getFeatures().contains(TextToSpeech.Engine.KEY_FEATURE_NOT_INSTALLED)) a.put(new JSONObject().put("name", v.getName()).put("lang", v.getLocale().toLanguageTag())); } catch (Exception e) { /* some engines have no list */ }
      return a.toString();
    }
    @JavascriptInterface public void speak(String text, String lang, String voice) {
      if (!ttsOk) return;
      try {
        tts.setLanguage(Locale.forLanguageTag(lang));
        if (voice != null && !voice.isEmpty()) for (Voice v : tts.getVoices()) if (v.getName().equals(voice)) { tts.setVoice(v); break; }
        tts.speak(text, TextToSpeech.QUEUE_FLUSH, null, "nd");
      } catch (Exception e) { /* no voice for this language */ }
    }

    /** Lets the player choose where to keep the backup. */
    @JavascriptInterface public void save(String name, String text) {
      runOnUiThread(() -> { saving = text; try { startActivityForResult(new Intent(Intent.ACTION_CREATE_DOCUMENT).addCategory(Intent.CATEGORY_OPENABLE).setType("application/json").putExtra(Intent.EXTRA_TITLE, name), SAVE); } catch (Exception e) { saving = null; send("saveFail", null); } });
    }

    @JavascriptInterface public void update(String url, String sha256) { updater.start(url, sha256); }
  }
}
