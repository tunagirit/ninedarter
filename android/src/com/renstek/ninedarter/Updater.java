package com.renstek.ninedarter;

import android.app.PendingIntent;
import android.content.Intent;
import android.content.pm.PackageInfo;
import android.content.pm.PackageInstaller;
import android.net.Uri;
import android.os.Build;
import android.provider.Settings;
import java.io.File;
import java.io.FileInputStream;
import java.io.FileOutputStream;
import java.io.InputStream;
import java.io.OutputStream;
import java.net.HttpURLConnection;
import java.net.URL;
import java.security.MessageDigest;
import org.json.JSONObject;

/** Loads a new APK from this project's releases and hands it to Android. Android itself only accepts it with the same signature. */
class Updater {
  static final String FROM = "https://github.com/tunagirit/ninedarter/releases/download/";
  private final MainActivity a;
  private volatile boolean busy;
  private File ready; // loaded, waits until the player allows this app to install

  Updater(MainActivity x) { a = x; }

  /** Before Android 8 one switch in the settings covers all apps; Android itself asks for it. */
  private boolean allowed() { return Build.VERSION.SDK_INT < 26 || a.getPackageManager().canRequestPackageInstalls(); }

  static MessageDigest sha() throws Exception { return MessageDigest.getInstance("SHA-256"); }
  static String hex(byte[] b) { StringBuilder s = new StringBuilder(); for (byte x : b) s.append(String.format("%02x", x)); return s.toString(); }
  static String version(android.content.Context c) { try { return c.getPackageManager().getPackageInfo(c.getPackageName(), 0).versionName; } catch (Exception e) { return ""; } }

  private void say(String state, int pct) { try { a.send("update", new JSONObject().put("state", state).put("pct", pct)); } catch (Exception e) { /* cannot happen */ } }

  void start(String url, String sha256) {
    if (busy || url == null || !url.startsWith(FROM) || url.contains("..") || sha256 == null || !sha256.matches("[0-9a-f]{64}")) { if (!busy) say("fail", 0); return; }
    busy = true;
    new Thread(() -> {
      try {
        File f = new File(a.getCacheDir(), "update.apk"); MessageDigest d = sha();
        HttpURLConnection c = (HttpURLConnection) new URL(url).openConnection(); c.setConnectTimeout(15000); c.setReadTimeout(30000);
        if (c.getResponseCode() != 200) throw new Exception("http " + c.getResponseCode());
        long all = c.getContentLengthLong(), got = 0; int shown = -1;
        try (InputStream in = c.getInputStream(); OutputStream out = new FileOutputStream(f)) {
          byte[] b = new byte[65536]; int n;
          while ((n = in.read(b)) > 0) { out.write(b, 0, n); d.update(b, 0, n); got += n; int p = all > 0 ? (int) (got * 100 / all) : 0; if (p != shown) say("load", shown = p); }
        }
        PackageInfo p = a.getPackageManager().getPackageArchiveInfo(f.getPath(), 0);
        if (!hex(d.digest()).equals(sha256) || p == null || !a.getPackageName().equals(p.packageName)) { f.delete(); throw new Exception("wrong file"); }
        if (allowed()) install(f);
        else { ready = f; say("allow", 100); a.startActivity(new Intent(Settings.ACTION_MANAGE_UNKNOWN_APP_SOURCES, Uri.parse("package:" + a.getPackageName()))); }
      } catch (Exception e) { android.util.Log.w("ninedarter", "update", e); say("fail", 0); }
      busy = false;
    }).start();
  }

  /** Back from the settings page: go on if it was allowed. */
  void resume() {
    if (ready == null || busy) return;
    File f = ready; ready = null;
    if (!allowed()) { say("denied", 0); return; }
    busy = true; new Thread(() -> { try { install(f); } catch (Exception e) { say("fail", 0); } busy = false; }).start();
  }

  private void install(File f) throws Exception {
    PackageInstaller pi = a.getPackageManager().getPackageInstaller();
    PackageInstaller.SessionParams q = new PackageInstaller.SessionParams(PackageInstaller.SessionParams.MODE_FULL_INSTALL);
    q.setAppPackageName(a.getPackageName()); q.setSize(f.length());
    int id = pi.createSession(q);
    try (PackageInstaller.Session s = pi.openSession(id)) {
      try (InputStream in = new FileInputStream(f); OutputStream out = s.openWrite("apk", 0, f.length())) { Files.copy(in, out); s.fsync(out); }
      int fl = PendingIntent.FLAG_UPDATE_CURRENT | (Build.VERSION.SDK_INT >= 31 ? PendingIntent.FLAG_MUTABLE : 0);
      s.commit(PendingIntent.getBroadcast(a, id, new Intent(a, InstallReceiver.class), fl).getIntentSender());
    }
    say("install", 100);
  }
}
