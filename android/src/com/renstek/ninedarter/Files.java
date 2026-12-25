package com.renstek.ninedarter;

import android.content.Context;
import android.net.Uri;
import android.webkit.WebResourceRequest;
import android.webkit.WebResourceResponse;
import java.io.ByteArrayInputStream;
import java.io.ByteArrayOutputStream;
import java.io.File;
import java.io.FileInputStream;
import java.io.FileOutputStream;
import java.io.InputStream;
import java.io.OutputStream;
import java.net.HttpURLConnection;
import java.net.URL;
import java.util.HashMap;
import java.util.Map;

/** Answers the page's requests: the app's own files from the APK, the fonts from the network once and from the phone afterwards. */
class Files {
  private final Context ctx;
  Files(Context c) { ctx = c; }

  WebResourceResponse answer(WebResourceRequest r) {
    Uri u = r.getUrl(); String h = u.getHost();
    if (h == null || !"GET".equals(r.getMethod())) return null;
    if (h.equals(MainActivity.HOST)) return own(u);
    if (h.equals("fonts.googleapis.com") || h.equals("fonts.gstatic.com")) return font(r);
    return null;
  }

  private static WebResourceResponse reply(int code, String type, InputStream in) {
    Map<String, String> m = new HashMap<>(); m.put("Access-Control-Allow-Origin", "*"); m.put("Cache-Control", "no-cache");
    boolean text = type.startsWith("text/") || type.contains("json") || type.contains("svg");
    return new WebResourceResponse(type, text ? "utf-8" : null, code, code == 200 ? "OK" : "Not Found", m, in);
  }

  private WebResourceResponse own(Uri u) {
    String p = u.getPath() == null ? "" : u.getPath();
    if (p.startsWith(MainActivity.BASE)) {
      p = p.substring(MainActivity.BASE.length()); if (p.isEmpty()) p = "index.html";
      if (!p.contains("..")) try { return reply(200, type(p), ctx.getAssets().open("www/" + p)); } catch (Exception e) { /* not there */ }
    }
    return reply(404, "text/plain", new ByteArrayInputStream(new byte[0]));
  }

  private static String type(String p) {
    if (p.endsWith(".html")) return "text/html";
    if (p.endsWith(".js")) return "text/javascript";
    if (p.endsWith(".css")) return "text/css";
    if (p.endsWith(".svg")) return "image/svg+xml";
    if (p.endsWith(".png")) return "image/png";
    if (p.endsWith(".webmanifest") || p.endsWith(".json")) return "application/json";
    return "application/octet-stream";
  }

  private WebResourceResponse font(WebResourceRequest r) {
    String url = r.getUrl().toString(), type = url.contains("googleapis") ? "text/css" : "font/woff2";
    try {
      File dir = new File(ctx.getFilesDir(), "fonts"), f = new File(dir, Updater.hex(Updater.sha().digest(url.getBytes("UTF-8"))));
      if (!f.exists()) {
        HttpURLConnection c = (HttpURLConnection) new URL(url).openConnection();
        c.setConnectTimeout(8000); c.setReadTimeout(15000);
        String ua = r.getRequestHeaders().get("User-Agent"); if (ua != null) c.setRequestProperty("User-Agent", ua); // decides which kind of font is sent
        if (c.getResponseCode() != 200) return null;
        ByteArrayOutputStream b = new ByteArrayOutputStream(); try (InputStream in = c.getInputStream()) { copy(in, b); }
        dir.mkdirs(); File t = File.createTempFile("f", null, dir);
        try (OutputStream o = new FileOutputStream(t)) { b.writeTo(o); }
        if (!t.renameTo(f)) t.delete();
        return reply(200, type, new ByteArrayInputStream(b.toByteArray()));
      }
      return reply(200, type, new FileInputStream(f));
    } catch (Exception e) { return null; } // offline and never loaded: the web view shows its own font
  }

  static void copy(InputStream in, OutputStream out) throws java.io.IOException { byte[] b = new byte[65536]; int n; while ((n = in.read(b)) > 0) out.write(b, 0, n); }
}
