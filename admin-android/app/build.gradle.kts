plugins {
    id("com.android.application")
}

// Setu Pro Admin: the one Super Admin for the vendor. A small native shell (Java, no extra libraries) around the
// Setu cloud's /admin page, the same page as the Windows app. Native: app lock, Admin Key in the Keystore,
// offline screen, file save / share, haptics.
android {
    namespace = "com.aghanya.setuadmin"
    compileSdk = 35
    defaultConfig {
        applicationId = "com.aghanya.setuadmin"
        minSdk = 24
        targetSdk = 35
        versionCode = 4
        versionName = "2.1.0"
    }
    buildTypes {
        release {
            isMinifyEnabled = true
            isShrinkResources = true
            proguardFiles(getDefaultProguardFile("proguard-android-optimize.txt"), "proguard-rules.pro")
        }
    }
    compileOptions {
        sourceCompatibility = JavaVersion.VERSION_17
        targetCompatibility = JavaVersion.VERSION_17
    }
}
