package org.ruistudio.mobile;

import android.app.Activity;
import android.content.Intent;
import android.content.pm.ApplicationInfo;
import android.net.Uri;
import android.os.Bundle;
import android.util.Base64;
import android.util.Log;
import android.webkit.JavascriptInterface;
import android.webkit.ValueCallback;
import android.webkit.WebChromeClient;
import android.webkit.WebResourceRequest;
import android.webkit.WebResourceResponse;
import android.webkit.WebSettings;
import android.webkit.WebView;
import android.webkit.WebViewClient;
import android.widget.Toast;
import java.io.ByteArrayInputStream;
import java.io.InputStream;
import java.io.OutputStream;
import java.util.HashMap;
import java.util.Map;

public final class MainActivity extends Activity {
    private static final String HOST = "appassets.androidplatform.net";
    private static final int OPEN = 10, SAVE = 11;
    private WebView web;
    private ValueCallback<Uri[]> chooser;
    private byte[] pendingSave;

    @Override public void onCreate(Bundle state) {
        super.onCreate(state);
        web = new WebView(this);
        WebSettings settings = web.getSettings();
        settings.setJavaScriptEnabled(true);
        settings.setDomStorageEnabled(true);
        settings.setAllowFileAccess(false);
        settings.setAllowContentAccess(true);
        settings.setMixedContentMode(WebSettings.MIXED_CONTENT_NEVER_ALLOW);
        settings.setSupportMultipleWindows(false);
        web.addJavascriptInterface(new FilesBridge(), "RuiAndroid");
        web.setWebViewClient(new WebViewClient() {
            @Override public void onPageFinished(WebView view, String url) {
                if (url.equals("https://" + HOST + "/assets/index.html")
                    && (getApplicationInfo().flags & ApplicationInfo.FLAG_DEBUGGABLE) != 0
                    && getIntent().getBooleanExtra("rui_smoke", false)) {
                    view.postDelayed(() -> smoke(view, 60), 1000);
                }
            }
            @Override public boolean shouldOverrideUrlLoading(WebView view, WebResourceRequest request) {
                return !local(request.getUrl());
            }
            @Override public WebResourceResponse shouldInterceptRequest(WebView view, WebResourceRequest request) {
                Uri uri = request.getUrl();
                if (!local(uri)) return null;
                String name = uri.getPath().substring("/assets/".length());
                if (!name.equals("editor.bundle.js") && !name.matches("(?:[a-zA-Z0-9_-]+\\.(?:html|js|svg|png|webmanifest)|wasm/rui_mobile_core(?:_bg\\.wasm|\\.js))"))
                    return missing();
                try {
                    InputStream stream = getAssets().open(name);
                    Map<String,String> headers = new HashMap<>();
                    headers.put("X-Content-Type-Options", "nosniff");
                    headers.put("Content-Security-Policy", "default-src 'self'; script-src 'self' 'wasm-unsafe-eval'; style-src 'self' 'unsafe-inline'; connect-src 'self' https:; img-src 'self' data: blob:; frame-src 'none'; object-src 'none'; base-uri 'none'");
                    return new WebResourceResponse(mime(name), name.endsWith(".wasm") ? null : "UTF-8", 200, "OK", headers, stream);
                } catch (Exception e) { return missing(); }
            }
        });
        web.setWebChromeClient(new WebChromeClient() {
            @Override public boolean onShowFileChooser(WebView view, ValueCallback<Uri[]> callback, FileChooserParams params) {
                if (chooser != null) chooser.onReceiveValue(null);
                chooser = callback;
                Intent intent = new Intent(Intent.ACTION_OPEN_DOCUMENT);
                intent.setType("application/json");
                intent.addCategory(Intent.CATEGORY_OPENABLE);
                try { startActivityForResult(intent, OPEN); }
                catch (Exception e) { chooser.onReceiveValue(null); chooser = null; }
                return true;
            }
        });
        setContentView(web);
        web.loadUrl("https://" + HOST + "/assets/index.html");
    }
    // Debug-only, explicitly requested by the emulator CI launch.
    private void smoke(WebView view, int attempts) {
        String check = "(function(){try{"
            + "if(document.querySelectorAll('.cm-content').length!==2 || "
            + "document.querySelector('#diagnostic').textContent!=='' || !window.RuiAndroid)return false;"
            + "var nodes=document.querySelectorAll('#nodes button'); if(nodes.length<2)return false;"
            + "nodes[1].click(); document.querySelectorAll('#palette button')[5].click();"
            + "var ok=document.querySelector('#rui').value.indexOf('Row {')>=0;"
            + "document.querySelector('#undo').click(); return ok;"
            + "}catch(e){return false;}})()";
        view.evaluateJavascript(check, result -> {
            if ("true".equals(result)) Log.i("RUI_SMOKE", "RUI_SMOKE_OK");
            else if (attempts > 0) view.postDelayed(() -> smoke(view, attempts - 1), 1000);
            else Log.e("RUI_SMOKE", "RUI_SMOKE_FAILED");
        });
    }
    private static boolean local(Uri uri) {
        return "https".equals(uri.getScheme()) && HOST.equals(uri.getHost())
            && uri.getPath() != null && uri.getPath().startsWith("/assets/");
    }
    private static String mime(String name) {
        if (name.endsWith(".html")) return "text/html";
        if (name.endsWith(".js")) return "text/javascript";
        if (name.endsWith(".wasm")) return "application/wasm";
        if (name.endsWith(".svg")) return "image/svg+xml";
        if (name.endsWith(".png")) return "image/png";
        return "application/manifest+json";
    }
    private static WebResourceResponse missing() {
        return new WebResourceResponse("text/plain", "UTF-8", 404, "Not Found",
            new HashMap<>(), new ByteArrayInputStream(new byte[0]));
    }
    public final class FilesBridge {
        @JavascriptInterface public void saveFile(String name, String base64, String mime) {
            if (name == null || !name.matches("[a-zA-Z0-9_.-]{1,100}") || base64 == null || base64.length() > 12000000) return;
            final byte[] bytes;
            try { bytes = Base64.decode(base64, Base64.DEFAULT); } catch (Exception e) { return; }
            runOnUiThread(() -> {
                if (pendingSave != null) return;
                pendingSave = bytes;
                Intent intent = new Intent(Intent.ACTION_CREATE_DOCUMENT);
                intent.addCategory(Intent.CATEGORY_OPENABLE);
                intent.setType("application/zip".equals(mime) ? "application/zip" :
                    "application/json".equals(mime) ? "application/json" : "application/octet-stream");
                intent.putExtra(Intent.EXTRA_TITLE, name);
                try { startActivityForResult(intent, SAVE); }
                catch (Exception e) { pendingSave = null; toast("Не удалось открыть сохранение"); }
            });
        }
    }
    private void toast(String message) { Toast.makeText(this, message, Toast.LENGTH_LONG).show(); }
    @Override protected void onActivityResult(int request, int result, Intent data) {
        super.onActivityResult(request, result, data);
        if (request == OPEN && chooser != null) {
            chooser.onReceiveValue(result == RESULT_OK && data != null && data.getData() != null ? new Uri[]{data.getData()} : null);
            chooser = null;
        }
        if (request == SAVE) {
            byte[] bytes = pendingSave; pendingSave = null;
            if (result == RESULT_OK && data != null && data.getData() != null && bytes != null) {
                try (OutputStream out = getContentResolver().openOutputStream(data.getData())) {
                    if (out == null) throw new IllegalStateException();
                    out.write(bytes); toast("Файл сохранён");
                } catch (Exception e) { toast("Не удалось сохранить файл"); }
            }
        }
    }
    @Override protected void onDestroy() {
        if (chooser != null) { chooser.onReceiveValue(null); chooser = null; }
        if (web != null) { web.removeJavascriptInterface("RuiAndroid"); web.destroy(); }
        super.onDestroy();
    }
}
