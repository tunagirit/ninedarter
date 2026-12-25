package com.renstek.ninedarter;

import android.content.Context;
import android.net.Uri;
import android.webkit.WebResourceRequest;
import android.webkit.WebResourceResponse;
import java.io.ByteArrayInputStream;
import java.io.InputStream;
import java.io.OutputStream;
import java.util.HashMap;
import java.util.Map;

/** Answers the page's requests: the app's own files from the APK. */
class Files {
  static final String LATEST = "https://api.github.com/repos/tunagirit/ninedarter/releases/latest";
  private final Context ctx;
  Files(Context c) { ctx = c; }

  WebResourceResponse answer(WebResourceRequest r) {
    Uri u = r.getUrl(); String h = u.getHost();
    if (h == null || !"GET".equals(r.getMethod())) return null;
    if (h.equals(MainActivity.HOST)) return own(u);
    if (Roots.needed() && LATEST.equals(u.toString())) try { // the web view of these phones cannot reach it by itself
      java.net.HttpURLConnection c = Roots.open(LATEST, ctx.getResources().openRawResource(R.raw.roots));
      if (c.getResponseCode() == 200) return reply(200, "application/json", c.getInputStream());
    } catch (Exception e) { android.util.Log.w("ninedarter", "latest", e); }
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
    if (p.endsWith(".woff2")) return "font/woff2";
    if (p.endsWith(".wasm")) return "application/wasm";
    if (p.endsWith(".webmanifest") || p.endsWith(".json")) return "application/json";
    return "application/octet-stream";
  }

  static void copy(InputStream in, OutputStream out) throws java.io.IOException { byte[] b = new byte[65536]; int n; while ((n = in.read(b)) > 0) out.write(b, 0, n); }
}
