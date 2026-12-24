# Setu Pro Admin: the page calls the app through window.SA (@JavascriptInterface): keep those methods.
-keepclassmembers class * {
    @android.webkit.JavascriptInterface <methods>;
}
-keepattributes JavascriptInterface
