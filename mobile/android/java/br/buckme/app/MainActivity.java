package br.buckme.app;

import android.app.Activity;
import android.content.Intent;
import android.content.res.Configuration;
import android.graphics.Color;
import android.graphics.Insets;
import android.net.Uri;
import android.os.Build;
import android.os.Bundle;
import android.view.View;
import android.view.Window;
import android.view.WindowInsets;
import android.view.WindowInsetsController;
import android.webkit.JavascriptInterface;
import android.webkit.RenderProcessGoneDetail;
import android.webkit.WebResourceRequest;
import android.webkit.WebResourceResponse;
import android.webkit.WebSettings;
import android.webkit.WebView;
import android.webkit.WebViewClient;
import android.widget.FrameLayout;
import java.io.ByteArrayInputStream;
import java.io.ByteArrayOutputStream;
import java.io.IOException;
import java.io.InputStream;
import java.io.OutputStream;
import java.nio.charset.StandardCharsets;
import java.util.Collections;
import java.util.Locale;
import org.json.JSONObject;

/** A window with the screens of assets/ui. Nothing is loaded from the internet. */
public final class MainActivity extends Activity {
    private static final String ORIGIN = "https://buckme.local/";
    private static final int SAVE_FILE = 1, OPEN_FILE = 2, MAX_FILE_SIZE = 64 << 20;

    private FrameLayout root;
    private WebView screen;
    private String textToSave;

    @Override
    protected void onCreate(Bundle b) {
        super.onCreate(b);
        NativeCore.open(getFilesDir().getPath(), Vault.read(this), Locale.getDefault().toLanguageTag());

        root = new FrameLayout(this);
        root.setOnApplyWindowInsetsListener((v, i) -> {
            if (Build.VERSION.SDK_INT >= 30) {
                Insets s = i.getInsets(WindowInsets.Type.systemBars() | WindowInsets.Type.displayCutout() | WindowInsets.Type.ime());
                v.setPadding(s.left, s.top, s.right, s.bottom);
                return WindowInsets.CONSUMED;
            }
            v.setPadding(i.getSystemWindowInsetLeft(), i.getSystemWindowInsetTop(), i.getSystemWindowInsetRight(), i.getSystemWindowInsetBottom());
            return i.consumeSystemWindowInsets();
        });

        screen = new WebView(this);
        screen.setBackgroundColor(Color.TRANSPARENT);
        screen.setOverScrollMode(View.OVER_SCROLL_NEVER);
        screen.setHorizontalScrollBarEnabled(false);
        screen.setVerticalScrollBarEnabled(false);
        WebSettings s = screen.getSettings();
        s.setJavaScriptEnabled(true);
        s.setAllowFileAccess(false);
        s.setAllowContentAccess(false);
        s.setSupportZoom(false);
        // the layout is always the same, as on the phone of the game
        s.setTextZoom(100);
        screen.setWebViewClient(new Screens());
        screen.addJavascriptInterface(new Bridge(), "Phone");
        root.addView(screen);
        setContentView(root);
        paintBars(phoneIsDark());
        screen.loadUrl(ORIGIN + "index.html");
    }

    private boolean phoneIsDark() {
        return (getResources().getConfiguration().uiMode & Configuration.UI_MODE_NIGHT_MASK) == Configuration.UI_MODE_NIGHT_YES;
    }

    @Override
    public void onConfigurationChanged(Configuration c) {
        super.onConfigurationChanged(c);
        js("onPhoneThemeChange()");
    }

    private void paintBars(boolean dark) {
        int color = Color.parseColor(dark ? "#17131f" : "#fbf9fd");
        Window w = getWindow();
        root.setBackgroundColor(color);
        w.setStatusBarColor(color);
        if (Build.VERSION.SDK_INT >= 29) w.setNavigationBarContrastEnforced(false);
        if (Build.VERSION.SDK_INT >= 30) {
            int lightBars = WindowInsetsController.APPEARANCE_LIGHT_STATUS_BARS | WindowInsetsController.APPEARANCE_LIGHT_NAVIGATION_BARS;
            w.getInsetsController().setSystemBarsAppearance(dark ? 0 : lightBars, lightBars);
            w.setNavigationBarColor(color);
        } else {
            int f = dark ? 0 : View.SYSTEM_UI_FLAG_LIGHT_STATUS_BAR;
            if (Build.VERSION.SDK_INT >= 27) {
                if (!dark) f |= View.SYSTEM_UI_FLAG_LIGHT_NAVIGATION_BAR;
                w.setNavigationBarColor(color);
            }
            w.getDecorView().setSystemUiVisibility(f);
        }
    }

    @Override
    protected void onStart() {
        super.onStart();
        NativeCore.call("{\"cmd\":\"set_visible\",\"visible\":true}");
    }

    @Override
    protected void onStop() {
        NativeCore.call("{\"cmd\":\"set_visible\",\"visible\":false}");
        super.onStop();
    }

    @Override
    protected void onDestroy() {
        root.removeAllViews();
        screen.destroy();
        super.onDestroy();
    }

    @Override
    @SuppressWarnings("deprecation")
    public void onBackPressed() {
        screen.evaluateJavascript("goBack()", r -> {
            if (!"true".equals(r)) moveTaskToBack(true);
        });
    }

    @Override
    protected void onActivityResult(int request, int result, Intent i) {
        Uri u = result == RESULT_OK && i != null ? i.getData() : null;
        if (u == null) return;
        try {
            if (request == SAVE_FILE) {
                if (textToSave == null) {
                    // Android closed the app while the picker was open
                    js("phoneSays('export_again')");
                    return;
                }
                try (OutputStream o = getContentResolver().openOutputStream(u, "wt")) {
                    o.write(textToSave.getBytes(StandardCharsets.UTF_8));
                }
                textToSave = null;
                js("phoneSays('saved')");
            } else if (request == OPEN_FILE) {
                String text = readFile(u);
                js(text == null ? "phoneSays('too_big')" : "onFileRead(" + JSONObject.quote(text) + ")");
            }
        } catch (Exception e) {
            js("phoneSays('file_failed'," + JSONObject.quote(e.getMessage() == null ? "" : e.getMessage()) + ")");
        }
    }

    /** Null when the file is too big. */
    private String readFile(Uri u) throws IOException {
        try (InputStream e = getContentResolver().openInputStream(u)) {
            ByteArrayOutputStream o = new ByteArrayOutputStream();
            byte[] b = new byte[16384];
            int n;
            while ((n = e.read(b)) > 0) {
                o.write(b, 0, n);
                if (o.size() > MAX_FILE_SIZE) return null;
            }
            return new String(o.toByteArray(), StandardCharsets.UTF_8);
        }
    }

    private void js(String c) {
        screen.evaluateJavascript(c, null);
    }

    /** What the screens may ask from Android. */
    private final class Bridge {
        @JavascriptInterface
        public String call(String request) {
            String r = NativeCore.call(request);
            // the connection may change later, when the database answers: checks on every request
            String connection = NativeCore.vaultChanged();
            if (connection != null) Vault.save(MainActivity.this, connection);
            return r;
        }

        @JavascriptInterface
        public void setBars(boolean dark) {
            runOnUiThread(() -> paintBars(dark));
        }

        @JavascriptInterface
        public boolean isDark() {
            return phoneIsDark();
        }

        /** Opens the app page in the browser. Nothing is downloaded here. */
        @JavascriptInterface
        public void openUrl(String url) {
            if (!url.startsWith("https://github.com/")) return;
            runOnUiThread(() -> {
                try {
                    startActivity(new Intent(Intent.ACTION_VIEW, Uri.parse(url)));
                } catch (Exception e) {
                    js("phoneSays('no_browser')");
                }
            });
        }

        @JavascriptInterface
        public void saveFile(String name, String text) {
            runOnUiThread(() -> {
                textToSave = text;
                startPicker(new Intent(Intent.ACTION_CREATE_DOCUMENT).setType("application/json").putExtra(Intent.EXTRA_TITLE, name), SAVE_FILE);
            });
        }

        @JavascriptInterface
        public void openFile() {
            // many file managers do not know .json: shows every file
            runOnUiThread(() -> startPicker(new Intent(Intent.ACTION_OPEN_DOCUMENT).setType("*/*"), OPEN_FILE));
        }
    }

    private void startPicker(Intent i, int request) {
        try {
            startActivityForResult(i.addCategory(Intent.CATEGORY_OPENABLE), request);
        } catch (Exception e) {
            js("phoneSays('no_files_app')");
        }
    }

    /** Serves the screens from inside the APK and refuses any other address. */
    private final class Screens extends WebViewClient {
        @Override
        public WebResourceResponse shouldInterceptRequest(WebView v, WebResourceRequest p) {
            String u = p.getUrl().toString();
            if (u.startsWith(ORIGIN) && !u.contains("..")) {
                String name = u.substring(ORIGIN.length());
                try {
                    return new WebResourceResponse(mimeType(name), name.endsWith("ml") || name.endsWith("s") ? "utf-8" : null, getAssets().open("ui/" + name));
                } catch (IOException e) {
                    // falls through to the 404
                }
            }
            return new WebResourceResponse("text/plain", "utf-8", 404, "Not Found", Collections.emptyMap(), new ByteArrayInputStream(new byte[0]));
        }

        private String mimeType(String n) {
            if (n.endsWith(".html")) return "text/html";
            if (n.endsWith(".js")) return "text/javascript";
            if (n.endsWith(".css")) return "text/css";
            if (n.endsWith(".webp")) return "image/webp";
            return n.endsWith(".ttf") ? "font/ttf" : "application/octet-stream";
        }

        @Override
        public boolean shouldOverrideUrlLoading(WebView v, WebResourceRequest p) {
            return true;
        }

        @Override
        public boolean onRenderProcessGone(WebView v, RenderProcessGoneDetail d) {
            // Android closed the page for lack of memory: builds it again, the data is saved
            recreate();
            return true;
        }
    }
}
