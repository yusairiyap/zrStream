// Plays a tone, for tools/phone-test.sh: is what another app plays really heard? Never released.
plugins { id("com.android.application") }

android {
    namespace = "com.zr.tone"
    compileSdk {
        version = release(37) { minorApiLevel = 2 }
    }
    defaultConfig {
        minSdk = 29
        targetSdk = 36
        versionCode = 1
        versionName = "1"
    }
}
