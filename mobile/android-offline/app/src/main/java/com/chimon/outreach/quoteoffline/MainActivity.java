package com.chimon.outreach.quoteoffline;

import android.app.Activity;
import android.content.ActivityNotFoundException;
import android.content.Intent;
import android.graphics.Insets;
import android.net.Uri;
import android.os.Build;
import android.os.Bundle;
import android.util.AtomicFile;
import android.webkit.JavascriptInterface;
import android.webkit.WebResourceRequest;
import android.webkit.WebResourceResponse;
import android.webkit.WebView;
import android.webkit.WebViewClient;
import android.view.WindowInsets;
import android.widget.Toast;
import java.io.ByteArrayInputStream;
import java.io.ByteArrayOutputStream;
import java.io.File;
import java.io.FileNotFoundException;
import java.io.FileOutputStream;
import java.io.IOException;
import java.io.InputStream;
import java.io.OutputStream;
import java.nio.charset.StandardCharsets;
import java.util.Collections;
import java.util.concurrent.atomic.AtomicReference;

public final class MainActivity extends Activity {
    private static final String HOST = "appassets.androidplatform.net";
    private static final String PAGE = "/offline-quote.html";
    private static final int EXPORT = 1, CHOOSE = 2, LIMIT = 32 * 1024 * 1024;
    private WebView view;
    private AtomicFile ledger;
    private final AtomicReference<String> backupImport = new AtomicReference<>();
    private String exportText;
    private boolean exporting;

    @Override public void onCreate(Bundle state) {
        super.onCreate(state);
        ledger = new AtomicFile(new File(getFilesDir(), "quote-ledger.json"));
        view = new WebView(this);
        view.setBackgroundColor(0xff151318);
        view.getSettings().setJavaScriptEnabled(true);
        view.getSettings().setAllowFileAccess(false);
        view.getSettings().setAllowContentAccess(false);
        view.getSettings().setBlockNetworkLoads(true);
        view.addJavascriptInterface(new QuoteFile(), "ChimonQuoteFile");
        view.setWebViewClient(new WebViewClient() {
            @Override public boolean shouldOverrideUrlLoading(WebView webView, WebResourceRequest request) {
                return !local(request.getUrl()) || !PAGE.equals(request.getUrl().getPath());
            }
            @Override public WebResourceResponse shouldInterceptRequest(WebView webView, WebResourceRequest request) {
                Uri uri = request.getUrl();
                String path = uri.getPath();
                if (local(uri) && path != null && !path.contains("..") && (PAGE.equals(path) || path.matches("/assets/[A-Za-z0-9_.-]+"))) {
                    String mime = PAGE.equals(path) ? "text/html" : path.endsWith(".js") ? "text/javascript"
                        : path.endsWith(".css") ? "text/css" : path.endsWith(".svg") ? "image/svg+xml" : "application/octet-stream";
                    try {
                        return new WebResourceResponse(mime, "UTF-8", 200, "OK",
                            Collections.singletonMap("X-Content-Type-Options", "nosniff"), getAssets().open("quote" + path));
                    } catch (IOException ignored) {}
                }
                return new WebResourceResponse("text/plain","UTF-8",404,"Not found",
                    Collections.emptyMap(),new ByteArrayInputStream(new byte[0]));
            }
        });
        if (Build.VERSION.SDK_INT >= 30) {
            view.setOnApplyWindowInsetsListener((v, insets) -> {
                Insets space = insets.getInsets(WindowInsets.Type.systemBars() | WindowInsets.Type.displayCutout() | WindowInsets.Type.ime());
                v.setPadding(space.left, space.top, space.right, space.bottom);
                return insets;
            });
        }
        setContentView(view);
        view.loadUrl("https://" + HOST + PAGE);
    }

    private static boolean local(Uri uri) {
        return "https".equals(uri.getScheme()) && HOST.equals(uri.getHost()) && uri.getPort() == -1 && uri.getUserInfo() == null;
    }
    private void toast(String text) { Toast.makeText(this, text, Toast.LENGTH_LONG).show(); }
    private void selectExport(String title, String mime, String text) {
        if (exporting || isFinishing()) return;
        exporting = true;
        exportText = text;
        try {
            startActivityForResult(new Intent(Intent.ACTION_CREATE_DOCUMENT).addCategory(Intent.CATEGORY_OPENABLE)
                .setType(mime).putExtra(Intent.EXTRA_TITLE, title), EXPORT);
        } catch (ActivityNotFoundException failure) { exporting = false; exportText = null; toast("找不到系统文件选择器。"); }
    }
    @Override protected void onActivityResult(int request, int result, Intent data) {
        super.onActivityResult(request, result, data);
        if (request == CHOOSE) {
            if (result != RESULT_OK || data == null || data.getData() == null) return;
            final Uri source = data.getData();
            new Thread(() -> {
                try (InputStream in = getContentResolver().openInputStream(source)) {
                    if (in == null) throw new IOException("No input stream");
                    ByteArrayOutputStream contents = new ByteArrayOutputStream();
                    byte[] buffer = new byte[8192];
                    for (int n; (n = in.read(buffer)) != -1; ) {
                        if (contents.size() + n > LIMIT) throw new IOException("Backup exceeds limit");
                        contents.write(buffer, 0, n);
                    }
                    backupImport.set(new String(contents.toByteArray(), StandardCharsets.UTF_8));
                    runOnUiThread(() -> {
                        if (view != null) view.evaluateJavascript("window.dispatchEvent(new Event('chimon-quote-backup-ready'))", null);
                    });
                } catch (IOException | SecurityException failure) {
                    runOnUiThread(() -> toast("无法读取备份，或备份超过 32 MB。原台账未修改。"));
                }
            }).start();
        } else if (request == EXPORT) {
            final String text = exportText;
            exporting = false;
            exportText = null;
            if (result != RESULT_OK || data == null || data.getData() == null) return;
            final Uri destination = data.getData();
            new Thread(() -> {
                String message;
                try (OutputStream output = getContentResolver().openOutputStream(destination, "wt")) {
                    if (output == null) throw new IOException("No output stream");
                    if (text != null) output.write(text.getBytes(StandardCharsets.UTF_8));
                    else {
                        byte[] backup = ledgerBytes();
                        if (backup.length == 0) backup = "{\"schema\":1,\"nextId\":1,\"entries\":[],\"prefs\":{}}".getBytes(StandardCharsets.UTF_8);
                        output.write(backup);
                    }
                    message = "已导出。请妥善保管文件。";
                } catch (IOException | SecurityException failure) { message = "导出失败，手机台账没有修改。"; }
                final String resultMessage = message;
                runOnUiThread(() -> toast(resultMessage));
            }).start();
        }
    }

    private synchronized byte[] ledgerBytes() throws IOException {
        try { return ledger.readFully(); }
        catch (FileNotFoundException failure) {
            File base = ledger.getBaseFile();
            if (base.exists() || new File(base.getPath() + ".bak").exists()) throw failure;
            // A new phone has no saved ledger yet.
            return new byte[0];
        }
    }
    private synchronized boolean store(String raw) {
        byte[] bytes = raw.getBytes(StandardCharsets.UTF_8);
        if (bytes.length > LIMIT) return false;
        FileOutputStream output = null;
        try {
            output = ledger.startWrite();
            output.write(bytes);
            output.getFD().sync();
            ledger.finishWrite(output);
            return true;
        } catch (IOException failure) { if (output != null) ledger.failWrite(output); return false; }
    }
    private final class QuoteFile {
        @JavascriptInterface public String read() {
            try {
                byte[] saved = ledgerBytes();
                return saved.length == 0 ? null : new String(saved, StandardCharsets.UTF_8);
            } catch (IOException failure) { return "!unreadable-ledger"; }
        }
        @JavascriptInterface public boolean write(String raw) { return store(raw); }
        @JavascriptInterface public void exportFile() {
            runOnUiThread(() -> selectExport("CHIMON-询盘备份.json", "application/json", null));
        }
        @JavascriptInterface public void exportText(String title, String text) {
            runOnUiThread(() -> selectExport(title, "text/plain", text));
        }
        @JavascriptInterface public void pickBackup() {
            runOnUiThread(() -> {
                Intent intent = new Intent(Intent.ACTION_OPEN_DOCUMENT).addCategory(Intent.CATEGORY_OPENABLE).setType("application/json");
                try { startActivityForResult(intent, CHOOSE); }
                catch (ActivityNotFoundException failure) { toast("找不到系统文件选择器。"); }
            });
        }
        @JavascriptInterface public String takeBackup() { return backupImport.getAndSet(null); }
    }
    @Override public void onDestroy() {
        if (view != null) { view.removeJavascriptInterface("ChimonQuoteFile"); view.destroy(); view = null; }
        super.onDestroy();
    }
}
