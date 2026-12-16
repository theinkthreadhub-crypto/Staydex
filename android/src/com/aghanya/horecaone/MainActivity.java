package com.aghanya.horecaone;

import android.app.Activity;
import android.content.Context;
import android.content.Intent;
import android.content.SharedPreferences;
import android.graphics.Color;
import android.net.Uri;
import android.net.wifi.WifiManager;
import android.os.Bundle;
import android.webkit.JavascriptInterface;
import android.webkit.WebResourceError;
import android.webkit.WebResourceRequest;
import android.webkit.WebSettings;
import android.webkit.WebView;
import android.webkit.WebViewClient;

// HoReCa One on the phone: one app for the owner and the staff. The shop PC (HoReCa One desktop)
// serves the app at http://<pc>:8787/m on the shop Wi-Fi; the sign-in there decides what each person sees.
// Away from the shop the same app opens through the HoReCa One cloud (https://<cloud>/m/<shop code>), which hands
// every call to the shop PC. assets/start.html picks the way each time: the shop PC on the Wi-Fi if it answers,
// otherwise the cloud. The sign-in token is kept here so it works both ways.
public class MainActivity extends Activity {
    static final String START = "file:///android_asset/start.html";
    WebView web;
    SharedPreferences prefs;

    @Override
    protected void onCreate(Bundle state) {
        super.onCreate(state);
        prefs = getSharedPreferences("horeca", Context.MODE_PRIVATE);
        web = new WebView(this);
        web.setBackgroundColor(Color.parseColor("#F5F5F7"));
        WebSettings s = web.getSettings();
        s.setJavaScriptEnabled(true);
        s.setDomStorageEnabled(true);   // sign-in token and last mobile number
        s.setCacheMode(WebSettings.LOAD_NO_CACHE);
        s.setSupportMultipleWindows(false);
        s.setAllowFileAccess(false);
        s.setUserAgentString(s.getUserAgentString() + " HoReCaOneApp/1.0");
        web.addJavascriptInterface(new Bridge(), "SA");
        web.setWebViewClient(new WebViewClient() {
            @Override
            public boolean shouldOverrideUrlLoading(WebView v, WebResourceRequest r) { return openOutside(r.getUrl()); }
            @SuppressWarnings("deprecation")
            @Override
            public boolean shouldOverrideUrlLoading(WebView v, String url) { return openOutside(Uri.parse(url)); }
            @Override
            public void onReceivedError(WebView v, WebResourceRequest r, WebResourceError e) {
                if (r.isForMainFrame() && !r.getUrl().toString().startsWith(START)) showOffline();
            }
        });
        setContentView(web);
        if (state != null) web.restoreState(state);
        else web.loadUrl(START);
    }

    String host(String key) {
        try { String a = Uri.parse(prefs.getString(key, "")).getAuthority(); return a == null ? "" : a; } catch (Exception e) { return ""; }
    }

    // The shop PC's pages stay inside the app; WhatsApp, calls and other sites open in their own apps
    boolean openOutside(Uri u) {
        String scheme = u.getScheme() == null ? "" : u.getScheme();
        if (scheme.equals("file")) return false;
        String a = u.getAuthority() == null ? "" : u.getAuthority();
        if (scheme.equals("http") && !a.isEmpty() && a.equals(host("url"))) return false;
        // the shop's own page through the cloud stays in the app (the owner's read-only page opens in the browser)
        if (scheme.equals("https") && !a.isEmpty() && a.equals(host("cloud")) && u.getPath() != null && u.getPath().startsWith("/m/")) return false;
        try { startActivity(new Intent(Intent.ACTION_VIEW, u)); } catch (Exception e) { }
        return true;
    }

    void showOffline() {
        String html = "<html><head><meta name='viewport' content='width=device-width,initial-scale=1'></head>"
            + "<body style='font-family:sans-serif;background:#F5F5F7;color:#1D1D1F;text-align:center;padding:70px 24px'>"
            + "<h2 style='font-size:24px'>Shop PC not reachable</h2>"
            + "<p style='color:#6E6E73;font-size:16px;line-height:1.5'>Is HoReCa One open on the shop PC?<br>Is this phone on the shop Wi-Fi or on the internet?</p>"
            + "<button onclick=\"location.href='" + START + "'\" style='width:100%;max-width:320px;height:52px;background:#0071E3;color:#fff;border:0;border-radius:16px;font-size:16px;font-weight:700;margin:10px'>Try again</button><br>"
            + "<button onclick='SA.change()' style='width:100%;max-width:320px;height:52px;background:#fff;color:#1D1D1F;border:0;border-radius:16px;font-size:16px;font-weight:700;margin:6px;box-shadow:0 1px 2px rgba(0,0,0,.08)'>Find the shop PC again</button>"
            + "<p style='margin-top:40px;color:#6E6E73;font-size:13px'>HoReCa One &middot; Help 92772 08955</p></body></html>";
        web.loadDataWithBaseURL(START, html, "text/html", "utf-8", null);
    }

    @Override
    public void onBackPressed() {
        String u = web.getUrl();
        if (u == null || u.startsWith(START) || !web.canGoBack()) super.onBackPressed();
        else if (web.canGoBack()) web.goBack();
        else super.onBackPressed();
    }

    @Override
    protected void onSaveInstanceState(Bundle out) { super.onSaveInstanceState(out); web.saveState(out); }

    @Override
    protected void onResume() { super.onResume(); web.onResume(); }

    @Override
    protected void onPause() { web.onPause(); super.onPause(); }

    class Bridge {
        // start.html: this phone's Wi-Fi address, to look for the shop PC on the same network
        @JavascriptInterface
        @SuppressWarnings("deprecation")
        public String wifiIp() {
            try {
                WifiManager w = (WifiManager) getApplicationContext().getSystemService(Context.WIFI_SERVICE);
                int ip = w.getConnectionInfo().getIpAddress();
                if (ip == 0) return "";
                return (ip & 0xff) + "." + (ip >> 8 & 0xff) + "." + (ip >> 16 & 0xff) + "." + (ip >> 24 & 0xff);
            } catch (Exception e) { return ""; }
        }
        @JavascriptInterface
        public String saved() { return prefs.getString("url", ""); }
        @JavascriptInterface
        public void open(final String address) {
            runOnUiThread(new Runnable() { @Override public void run() {
                String a = address.trim().replaceAll("^https?://", "").replaceAll("/.*$", "");
                if (!a.contains(":")) a = a + ":8787";
                String url = "http://" + a + "/m";
                prefs.edit().putString("url", url).apply();
                web.clearHistory();
                web.loadUrl(url);
            } });
        }
        // the shop's cloud address, learned on the Wi-Fi (or typed as a shop code)
        @JavascriptInterface
        public void saveCloud(String url, String hotel) {
            String u = url.trim().replaceAll("/+$", "");
            String h = hotel.trim().toUpperCase().replaceAll("[^A-Z0-9]", "");
            if (!u.startsWith("https://") || h.length() < 4 || h.length() > 12) return;
            prefs.edit().putString("cloud", u + "/m/" + h).apply();
        }
        @JavascriptInterface
        public String cloud() { return prefs.getString("cloud", ""); }
        @JavascriptInterface
        public void openCloud() {
            runOnUiThread(new Runnable() { @Override public void run() {
                String c = prefs.getString("cloud", "");
                if (c.isEmpty()) return;
                web.clearHistory();
                web.loadUrl(c);
            } });
        }
        // open the shop over the internet with the mobile number already filled in on the sign-in screen
        @JavascriptInterface
        public void openCloudAs(String phone) {
            final String p = phone == null ? "" : phone.replaceAll("[^0-9]", "");
            runOnUiThread(new Runnable() { @Override public void run() {
                String c = prefs.getString("cloud", "");
                if (c.isEmpty()) return;
                web.clearHistory();
                web.loadUrl(p.length() == 10 ? c + "?ph=" + p : c);
            } });
        }
        @JavascriptInterface
        public void openLan() {
            runOnUiThread(new Runnable() { @Override public void run() {
                String u = prefs.getString("url", "");
                if (u.isEmpty()) return;
                web.clearHistory();
                web.loadUrl(u);
            } });
        }
        // the sign-in, shared by the Wi-Fi and the internet way
        @JavascriptInterface
        public String getToken() { return prefs.getString("token", ""); }
        @JavascriptInterface
        public String getMe() { return prefs.getString("me", ""); }
        @JavascriptInterface
        public void setToken(String token, String me) { prefs.edit().putString("token", token).putString("me", me).apply(); }
        @JavascriptInterface
        public void change() {
            runOnUiThread(new Runnable() { @Override public void run() { web.loadUrl(START + "#find"); } });
        }
    }
}
