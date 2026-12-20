package net.kobayashi82.klab;

import android.annotation.SuppressLint;
import android.app.Activity;
import android.app.DownloadManager;
import android.content.ContentValues;
import android.content.Context;
import android.content.Intent;
import android.graphics.Canvas;
import android.graphics.Color;
import android.graphics.Paint;
import android.graphics.RectF;
import android.view.Gravity;
import android.view.HapticFeedbackConstants;
import android.view.MotionEvent;
import android.view.View;
import android.widget.FrameLayout;
import android.net.ConnectivityManager;
import android.net.Network;
import android.net.Uri;
import android.os.Build;
import android.os.Bundle;
import android.os.Environment;
import android.os.SystemClock;
import android.provider.MediaStore;
import android.util.Base64;
import android.view.Window;
import android.webkit.CookieManager;
import android.content.pm.PackageManager;
import android.webkit.JavascriptInterface;
import android.webkit.PermissionRequest;
import android.webkit.URLUtil;
import android.webkit.ValueCallback;
import android.webkit.WebChromeClient;
import android.webkit.WebResourceError;
import android.webkit.WebResourceRequest;
import android.webkit.WebResourceResponse;
import android.webkit.WebSettings;
import android.webkit.WebView;
import android.webkit.WebViewClient;
import android.widget.Toast;

import java.io.File;
import java.io.FileOutputStream;
import java.io.OutputStream;
import java.net.HttpURLConnection;
import java.net.URL;
import java.util.Locale;

/**
 * La web de K-Lab en su propia ventana. Al abrirse prueba la dirección de casa (directa al PC, por HTTPS) y, si no
 * contesta, va por la de fuera (el VPS, con su inicio de sesión). Dentro se quedan el dominio y sus subdominios, donde
 * están las webs de los programas; lo demás, en el navegador. «Atrás» cierra lo que haya abierto en la página.
 */
public class MainActivity extends Activity {
    private static final int FILE_CHOOSER = 1;
    private static final int MICROPHONE = 2;
    private PermissionRequest pendingMic;      // una página pidió el micrófono mientras Android preguntaba
    private static final String OFFLINE = "file:///android_asset/offline.html";

    private WebView web;
    private Puller puller;
    private String casa, fuera;
    /** La que se está usando, una de las dos. */
    private String base;
    private String domain;
    private boolean choosing;
    private long pausedAt;
    private ConnectivityManager.NetworkCallback network;
    private ValueCallback<Uri[]> pendingFiles;
    /** Tras «Reintentar», la página de sin conexión sale del historial: «atrás» no debe volver a ella. */
    private boolean forgetOffline;

    @SuppressLint("SetJavaScriptEnabled")
    @Override
    protected void onCreate(Bundle state) {
        super.onCreate(state);
        casa = getString(R.string.casa);
        fuera = getString(R.string.fuera);
        base = fuera;
        // lab.ejemplo.net → ejemplo.net: ahí están también el inicio de sesión y las webs de los programas.
        domain = host(fuera).replaceFirst("^[^.]+\\.(?=.*\\.)", "");
        paintBars();

        web = new Web(this);
        // Transparente hasta que la página se pinta: mientras, se ve el logo (res/drawable/splash.xml).
        web.setBackgroundColor(Color.TRANSPARENT);
        // Encima de la página, el círculo de «tirar para recargar».
        FrameLayout root = new FrameLayout(this);
        root.addView(web, new FrameLayout.LayoutParams(-1, -1));
        puller = new Puller(this);
        int size = dp(42);
        FrameLayout.LayoutParams at = new FrameLayout.LayoutParams(size, size, Gravity.TOP | Gravity.CENTER_HORIZONTAL);
        root.addView(puller, at);
        setContentView(root);

        WebSettings s = web.getSettings();
        s.setJavaScriptEnabled(true);
        s.setDomStorageEnabled(true);
        s.setDatabaseEnabled(true);
        s.setMediaPlaybackRequiresUserGesture(false);
        s.setAllowFileAccess(false);
        // Así la web sabe que va en la app, y la lista de sesiones lo enseña.
        s.setUserAgentString(s.getUserAgentString() + " KLabApp/" + versionName());
        CookieManager.getInstance().setAcceptCookie(true);
        CookieManager.getInstance().setAcceptThirdPartyCookies(web, false);

        web.addJavascriptInterface(new Bridge(), "KLabApp");
        web.setWebChromeClient(new Chrome());
        web.setWebViewClient(new Client());
        web.setDownloadListener((url, userAgent, disposition, mime, length) -> download(url, disposition, mime));

        watchNetwork();
        choose(state != null ? state.getString("hash", "") : "");
    }

    // ── casa o fuera ─────────────────────────────────────────────────

    private static String host(String url) {
        String h = Uri.parse(url).getHost();
        return h == null ? "" : h.toLowerCase(Locale.ROOT);
    }

    /** Si K-Lab contesta en casa. En otra red esa dirección no lleva a ninguna parte (o su certificado no vale). */
    private boolean answersAtHome() {
        if (casa.isEmpty()) return false;
        HttpURLConnection c = null;
        try {
            c = (HttpURLConnection) new URL(casa + "icono.png").openConnection();
            c.setConnectTimeout(1500);
            c.setReadTimeout(1500);
            c.setInstanceFollowRedirects(false);
            c.setUseCaches(false);
            return c.getResponseCode() == 200 && String.valueOf(c.getContentType()).startsWith("image/");
        } catch (Exception e) {
            return false;
        } finally {
            if (c != null) c.disconnect();
        }
    }

    /** Elige la dirección y la abre, en la página `hash` de K-Lab. */
    private void choose(String hash) {
        if (choosing) return;
        choosing = true;
        new Thread(() -> {
            String better = answersAtHome() ? casa : fuera;
            runOnUiThread(() -> {
                choosing = false;
                if (isDestroyed()) return;
                base = better;
                forgetOffline = OFFLINE.equals(web.getUrl());
                web.loadUrl(base + hash);
            });
        }).start();
    }

    /** Al salir de casa, la dirección de casa deja de contestar: se sigue por la de fuera, en la misma página. */
    private void leaveHome() {
        if (choosing || !base.equals(casa)) return;
        new Thread(() -> {
            if (answersAtHome()) return;
            runOnUiThread(() -> {
                if (!isDestroyed() && base.equals(casa)) choose(hash());
            });
        }).start();
    }

    /** La página de K-Lab en la que se está (`#/modelos`), para no perderla al cambiar de dirección. */
    private String hash() {
        String url = web.getUrl();
        int i = url == null ? -1 : url.indexOf('#');
        String h = url == null ? "" : host(url);
        return i >= 0 && (h.equals(host(casa)) || h.equals(host(fuera))) ? url.substring(i) : "";
    }

    private void watchNetwork() {
        network = new ConnectivityManager.NetworkCallback() {
            @Override
            public void onAvailable(Network n) {
                // Un momento: recién cambiada la red, todavía no contesta nadie.
                web.postDelayed(MainActivity.this::leaveHome, 1500);
            }
        };
        ((ConnectivityManager) getSystemService(CONNECTIVITY_SERVICE)).registerDefaultNetworkCallback(network);
    }

    @Override
    protected void onSaveInstanceState(Bundle out) {
        super.onSaveInstanceState(out);
        out.putString("hash", hash());
    }

    @Override
    protected void onResume() {
        super.onResume();
        web.onResume();
        // Tras un rato fuera de la app puede tocar la otra dirección. Si se vuelve enseguida, no se toca la página.
        if (pausedAt > 0 && SystemClock.elapsedRealtime() - pausedAt > 10 * 60_000 && base.equals(fuera) && host(String.valueOf(web.getUrl())).equals(host(fuera))) choose(hash());
        else leaveHome();
    }

    @Override
    protected void onPause() {
        web.onPause();
        pausedAt = SystemClock.elapsedRealtime();
        // La sesión, al disco ya: Android puede cerrar la app sin avisar.
        CookieManager.getInstance().flush();
        super.onPause();
    }

    @SuppressWarnings("deprecation")
    @Override
    public void onBackPressed() {
        // Primero, lo que la página tenga abierto (ui/src/movil.ts): un menú, un diálogo. Después, la página anterior.
        web.evaluateJavascript("!!(window.klabAtras&&window.klabAtras())", closed -> {
            if ("true".equals(closed)) return;
            if (web.canGoBack() && !OFFLINE.equals(web.getUrl())) web.goBack();
            else finish();
        });
    }

    @Override
    protected void onDestroy() {
        if (network != null) ((ConnectivityManager) getSystemService(CONNECTIVITY_SERVICE)).unregisterNetworkCallback(network);
        if (web != null) web.destroy();
        super.onDestroy();
    }

    private void paintBars() {
        Window w = getWindow();
        int bar = Color.rgb(11, 13, 18); // el fondo de la web, #0b0d12
        w.setStatusBarColor(bar);
        w.setNavigationBarColor(bar);
    }

    private String versionName() {
        try {
            return getPackageManager().getPackageInfo(getPackageName(), 0).versionName;
        } catch (Exception e) {
            return "1";
        }
    }

    // ── dónde se abre cada dirección ───────────────────────────────────────

    /** Dentro de la app: el dominio y sus subdominios, y la red de casa. */
    private boolean inside(Uri url) {
        String scheme = url.getScheme();
        if (!"https".equals(scheme) && !"http".equals(scheme)) return false;
        String host = url.getHost();
        if (host == null) return false;
        host = host.toLowerCase(Locale.ROOT);
        if (host.equals(domain) || host.endsWith("." + domain)) return true;
        return host.equals("localhost") || host.startsWith("192.168.") || host.startsWith("10.")
            || host.matches("^172\\.(1[6-9]|2\\d|3[01])\\..*");
    }

    private void openOutside(Uri url) {
        try {
            startActivity(new Intent(Intent.ACTION_VIEW, url));
        } catch (Exception e) {
            Toast.makeText(this, getString(R.string.no_app), Toast.LENGTH_SHORT).show();
        }
    }

    private void offline() {
        web.loadUrl(OFFLINE);
    }

    private int dp(float v) {
        return Math.round(v * getResources().getDisplayMetrics().density);
    }

    /** Se ha tirado lo bastante: la página otra vez o, sin conexión, probar de nuevo. */
    private void refresh() {
        puller.spin();
        if (OFFLINE.equals(web.getUrl())) {
            choose("");
        } else {
            web.reload();
        }
    }

    // ── tirar para recargar ──────────────────────────────────────────

    /**
     * El WebView avisa (overscroll, también desde un marco o una caja que se desliza dentro) cuando el dedo tira hacia
     * abajo sin nada más arriba. Desde ahí el dedo mueve el círculo y, al soltar pasada la marca, se recarga. Una
     * página que se queda el gesto (arrastrar nodos en ComfyUI) no avisa, y no se recarga.
     */
    private class Web extends WebView {
        private boolean touching;
        private float lastY, pullFrom = -1;

        Web(Context c) {
            super(c);
        }

        @Override
        protected boolean overScrollBy(int dx, int dy, int sx, int sy, int rangeX, int rangeY, int maxX, int maxY, boolean touch) {
            if (touching && dy < 0 && sy == 0 && pullFrom < 0 && !puller.busy()) pullFrom = lastY;
            return super.overScrollBy(dx, dy, sx, sy, rangeX, rangeY, maxX, maxY, touch);
        }

        @Override
        public boolean onTouchEvent(MotionEvent e) {
            switch (e.getActionMasked()) {
                case MotionEvent.ACTION_DOWN:
                    touching = true;
                    pullFrom = -1;
                    lastY = e.getY();
                    break;
                case MotionEvent.ACTION_MOVE:
                    lastY = e.getY();
                    if (pullFrom >= 0) {
                        float d = lastY - pullFrom;
                        if (d < 0) {
                            pullFrom = -1;
                            puller.hide();
                        } else {
                            puller.drag(d);
                        }
                    }
                    break;
                case MotionEvent.ACTION_POINTER_DOWN:   // dos dedos: zoom, no tirar
                case MotionEvent.ACTION_CANCEL:
                    touching = false;
                    if (pullFrom >= 0) puller.hide();
                    pullFrom = -1;
                    break;
                case MotionEvent.ACTION_UP:
                    touching = false;
                    if (pullFrom >= 0) {
                        if (puller.ready()) refresh();
                        else puller.hide();
                    }
                    pullFrom = -1;
                    break;
            }
            return super.onTouchEvent(e);
        }
    }

    /** El círculo que baja: un arco que se llena al tirar, violeta cuando soltar recarga, y que gira mientras carga. */
    private class Puller extends View {
        private final Paint disc = new Paint(Paint.ANTI_ALIAS_FLAG);
        private final Paint rim = new Paint(Paint.ANTI_ALIAS_FLAG);
        private final Paint arc = new Paint(Paint.ANTI_ALIAS_FLAG);
        private final RectF box = new RectF();
        private final float mark = dp(76);        // lo que baja hasta que soltar recarga
        private final float most = dp(110);
        private float progress;
        private boolean armed, spinning;
        private float angle;
        private final Runnable giveUp = this::done;

        Puller(Context c) {
            super(c);
            disc.setColor(Color.rgb(26, 31, 42));
            rim.setStyle(Paint.Style.STROKE);
            rim.setStrokeWidth(dp(1));
            rim.setColor(Color.rgb(47, 55, 72));
            arc.setStyle(Paint.Style.STROKE);
            arc.setStrokeWidth(dp(2.6f));
            arc.setStrokeCap(Paint.Cap.ROUND);
            setTranslationY(-dp(60));
            setAlpha(0);
            setElevation(dp(6));
        }

        boolean busy() {
            return spinning;
        }

        boolean ready() {
            return armed;
        }

        void drag(float finger) {
            if (spinning) return;
            // Con resistencia: va a la mitad de velocidad que el dedo.
            float y = Math.min(most, finger * 0.5f);
            progress = Math.min(1f, y / mark);
            boolean nowArmed = y >= mark;
            if (nowArmed && !armed) performHapticFeedback(HapticFeedbackConstants.CLOCK_TICK);
            armed = nowArmed;
            animate().cancel();
            setTranslationY(y - getHeight() + dp(8));
            setAlpha(Math.min(1f, progress * 1.6f));
            setRotation(progress * 270);
            invalidate();
        }

        void spin() {
            spinning = true;
            armed = false;
            progress = 1;
            animate().translationY(mark - getHeight() + dp(8)).alpha(1).setDuration(150).start();
            removeCallbacks(giveUp);
            postDelayed(giveUp, 20000);           // una página que no acaba nunca: no para siempre
            invalidate();
        }

        /** La página ha acabado, o no: fuera. */
        void done() {
            if (!spinning) return;
            spinning = false;
            removeCallbacks(giveUp);
            hide();
        }

        void hide() {
            armed = false;
            animate().translationY(-dp(60)).alpha(0).setDuration(200).withEndAction(() -> setRotation(0)).start();
        }

        @Override
        protected void onDraw(Canvas c) {
            float w = getWidth(), h = getHeight(), r = w / 2f;
            c.drawCircle(r, h / 2f, r - dp(1), disc);
            c.drawCircle(r, h / 2f, r - dp(1), rim);
            float inset = w * 0.3f;
            box.set(inset, inset, w - inset, h - inset);
            arc.setColor(spinning || armed ? Color.rgb(139, 124, 246) : Color.rgb(139, 150, 165));
            if (spinning) {
                angle = (angle + 9) % 360;
                c.drawArc(box, angle, 280, false, arc);
                postInvalidateOnAnimation();
            } else {
                c.drawArc(box, -90, Math.max(8, progress * 300), false, arc);
            }
        }
    }

    // ── descargas ────────────────────────────────────────────────────

    /** Un archivo de la web: las descargas de Android, con la sesión. Uno que hace la propia página (blob:): se lee aquí. */
    private void download(String url, String disposition, String mime) {
        if (url.startsWith("blob:")) {
            // Su nombre lo pone <a download>: lo coge el guion que se añade a cada página (ver Client).
            web.evaluateJavascript("(function(){fetch(" + quote(url) + ").then(function(r){return r.blob()}).then(function(b){"
                + "var f=new FileReader();f.onload=function(){KLabApp.save(f.result,window.__knName||'',b.type||'')};f.readAsDataURL(b)})"
                + ".catch(function(e){KLabApp.failed(String(e))})})()", null);
            return;
        }
        if (url.startsWith("data:")) {
            save(url, "", mime);
            return;
        }
        try {
            String name = URLUtil.guessFileName(url, disposition, mime);
            DownloadManager.Request request = new DownloadManager.Request(Uri.parse(url));
            String cookie = CookieManager.getInstance().getCookie(url);
            if (cookie != null) request.addRequestHeader("Cookie", cookie);
            request.setTitle(name);
            request.setMimeType(mime);
            request.setNotificationVisibility(DownloadManager.Request.VISIBILITY_VISIBLE_NOTIFY_COMPLETED);
            request.setDestinationInExternalPublicDir(Environment.DIRECTORY_DOWNLOADS, name);
            ((DownloadManager) getSystemService(DOWNLOAD_SERVICE)).enqueue(request);
            Toast.makeText(this, getString(R.string.downloading, name), Toast.LENGTH_SHORT).show();
        } catch (Exception e) {
            Toast.makeText(this, String.valueOf(e.getMessage()), Toast.LENGTH_LONG).show();
        }
    }

    /** Una dirección data: a Descargas (MediaStore desde Android 10; antes, la carpeta de la app). */
    private void save(String dataUrl, String name, String mime) {
        try {
            int comma = dataUrl.indexOf(',');
            String head = dataUrl.substring(0, comma);
            if (mime == null || mime.isEmpty()) mime = head.substring(5).split(";")[0];
            if (mime.isEmpty()) mime = "application/octet-stream";
            byte[] bytes = head.endsWith(";base64")
                ? Base64.decode(dataUrl.substring(comma + 1), Base64.DEFAULT)
                : Uri.decode(dataUrl.substring(comma + 1)).getBytes("UTF-8");
            if (name == null || name.isEmpty()) name = URLUtil.guessFileName("", null, mime);
            if (Build.VERSION.SDK_INT >= 29) {
                ContentValues v = new ContentValues();
                v.put(MediaStore.Downloads.DISPLAY_NAME, name);
                v.put(MediaStore.Downloads.MIME_TYPE, mime);
                Uri uri = getContentResolver().insert(MediaStore.Downloads.EXTERNAL_CONTENT_URI, v);
                try (OutputStream out = getContentResolver().openOutputStream(uri)) { out.write(bytes); }
            } else {
                File dir = getExternalFilesDir(Environment.DIRECTORY_DOWNLOADS);
                try (OutputStream out = new FileOutputStream(new File(dir, name))) { out.write(bytes); }
            }
            Toast.makeText(this, getString(R.string.saved, name), Toast.LENGTH_LONG).show();
        } catch (Exception e) {
            Toast.makeText(this, String.valueOf(e.getMessage()), Toast.LENGTH_LONG).show();
        }
    }

    private static String quote(String s) {
        return "'" + s.replace("\\", "\\\\").replace("'", "\\'") + "'";
    }

    // ── elegir un archivo (imágenes y audios del Sandbox) ─

    @Override
    protected void onActivityResult(int requestCode, int resultCode, Intent data) {
        if (requestCode != FILE_CHOOSER) {
            super.onActivityResult(requestCode, resultCode, data);
            return;
        }
        ValueCallback<Uri[]> callback = pendingFiles;
        pendingFiles = null;
        if (callback != null) callback.onReceiveValue(WebChromeClient.FileChooserParams.parseResult(resultCode, data));
    }

    @Override
    public void onRequestPermissionsResult(int requestCode, String[] permissions, int[] results) {
        if (requestCode != MICROPHONE || pendingMic == null) {
            super.onRequestPermissionsResult(requestCode, permissions, results);
            return;
        }
        if (results.length > 0 && results[0] == PackageManager.PERMISSION_GRANTED)
            pendingMic.grant(new String[] { PermissionRequest.RESOURCE_AUDIO_CAPTURE });
        else
            pendingMic.deny();
        pendingMic = null;
    }

    private class Chrome extends WebChromeClient {
        /** El micrófono, solo para las páginas del dominio; la cámara y lo demás, nunca. */
        @Override
        public void onPermissionRequest(PermissionRequest request) {
            runOnUiThread(() -> {
                boolean audio = false;
                for (String r : request.getResources()) if (PermissionRequest.RESOURCE_AUDIO_CAPTURE.equals(r)) audio = true;
                if (!audio || !inside(request.getOrigin())) {
                    request.deny();
                    return;
                }
                if (Build.VERSION.SDK_INT < 23 || checkSelfPermission(android.Manifest.permission.RECORD_AUDIO) == PackageManager.PERMISSION_GRANTED) {
                    request.grant(new String[] { PermissionRequest.RESOURCE_AUDIO_CAPTURE });
                    return;
                }
                if (pendingMic != null) pendingMic.deny();
                pendingMic = request;
                requestPermissions(new String[] { android.Manifest.permission.RECORD_AUDIO }, MICROPHONE);
            });
        }

        @Override
        public boolean onShowFileChooser(WebView view, ValueCallback<Uri[]> callback, FileChooserParams params) {
            if (pendingFiles != null) pendingFiles.onReceiveValue(null);
            pendingFiles = callback;
            try {
                startActivityForResult(params.createIntent(), FILE_CHOOSER);
            } catch (Exception e) {
                pendingFiles = null;
                callback.onReceiveValue(null);
            }
            return true;
        }
    }

    private class Client extends WebViewClient {
        @Override
        public boolean shouldOverrideUrlLoading(WebView view, WebResourceRequest request) {
            Uri url = request.getUrl();
            if ("file".equals(url.getScheme())) return false;
            if (inside(url)) return false;
            openOutside(url);
            return true;
        }

        @Override
        public void onPageFinished(WebView view, String url) {
            puller.done();
            if (forgetOffline && !url.startsWith("file:")) {
                forgetOffline = false;
                view.clearHistory();
            }
            // El nombre de un archivo que hace la página (<a download="…">), para download().
            view.evaluateJavascript("(function(){if(window.__knHook)return;window.__knHook=1;"
                + "var c=HTMLAnchorElement.prototype.click;HTMLAnchorElement.prototype.click=function(){if(this.download)window.__knName=this.download;return c.apply(this,arguments)};"
                + "document.addEventListener('click',function(e){var a=e.target&&e.target.closest&&e.target.closest('a[download]');if(a)window.__knName=a.download},true)})()", null);
        }

        @Override
        public void onReceivedError(WebView view, WebResourceRequest request, WebResourceError error) {
            // Solo la página, no una imagen suelta.
            if (!request.isForMainFrame()) return;
            String url = request.getUrl().toString();
            if (url.startsWith("file:")) return;
            // En casa pero sin contestar (se acaba de salir): se prueba la otra antes de darse por vencido.
            if (host(url).equals(host(casa)) && !host(casa).equals(host(fuera))) choose("");
            else offline();
        }

        @Override
        public void onReceivedHttpError(WebView view, WebResourceRequest request, WebResourceResponse response) {
            // El PC apagado: el VPS contesta 502, 503 o 504 en la dirección de K-Lab.
            if (!request.isForMainFrame() || response.getStatusCode() < 502 || response.getStatusCode() > 504) return;
            Uri url = request.getUrl();
            if (host(url.toString()).equals(host(fuera))) offline();
        }
    }

    /** Lo que la web puede pedirle a la app: window.KLabApp. */
    private class Bridge {
        @JavascriptInterface
        public String version() {
            return versionName();
        }

        @JavascriptInterface
        public void retry() {
            runOnUiThread(() -> choose(""));
        }

        /** «Abrir en el navegador»: el del móvil, nunca esta app. */
        @JavascriptInterface
        public void openOutside(String url) {
            Uri u = Uri.parse(url);
            if (!"https".equals(u.getScheme()) && !"http".equals(u.getScheme())) return;
            runOnUiThread(() -> MainActivity.this.openOutside(u));
        }

        @JavascriptInterface
        public void save(String dataUrl, String name, String mime) {
            runOnUiThread(() -> MainActivity.this.save(dataUrl, name, mime));
        }

        @JavascriptInterface
        public void failed(String why) {
            runOnUiThread(() -> Toast.makeText(MainActivity.this, why, Toast.LENGTH_LONG).show());
        }
    }
}
