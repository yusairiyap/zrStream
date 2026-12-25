import java.util.Properties

plugins {
    id("com.android.application")
    id("org.jetbrains.kotlin.plugin.compose")
    id("org.jetbrains.kotlin.plugin.serialization")
}

// Release signing. CI writes key.properties from the repository's secrets, so every build is
// signed with the same key and installs over the last one. Without it the debug key is used.
val keyFile = rootProject.file("key.properties")
val keys = Properties().apply { if (keyFile.exists()) keyFile.inputStream().use(::load) }

// One version for everything, from the workspace's Cargo.toml.
val cargo = rootProject.file("../Cargo.toml").readText()
val appVersion = Regex("""^version = "(\d+)\.(\d+)\.(\d+)"""", RegexOption.MULTILINE).find(cargo)!!
val (major, minor, patch) = appVersion.destructured

/** Phones, old phones, and emulators. `-Pabis=x86_64` builds just one. */
val abis = (findProperty("abis") as String? ?: "arm64-v8a,armeabi-v7a,x86_64").split(",")

android {
    namespace = "com.zr.zrstream"
    compileSdk {
        version = release(37) { minorApiLevel = 2 }
    }
    ndkVersion = "29.0.14206865"

    defaultConfig {
        applicationId = "com.zr.zrstream"
        // Android 10: the first that lets an app hear what others play.
        minSdk = 29
        targetSdk = 36
        versionCode = major.toInt() * 10000 + minor.toInt() * 100 + patch.toInt()
        versionName = "$major.$minor.$patch"
        ndk { abiFilters += abis }
    }

    signingConfigs {
        if (keyFile.exists()) create("release") {
            storeFile = rootProject.file(keys.getProperty("storeFile"))
            storePassword = keys.getProperty("storePassword")
            keyAlias = keys.getProperty("keyAlias")
            keyPassword = keys.getProperty("keyPassword")
        }
    }

    buildTypes {
        release {
            isMinifyEnabled = true
            isShrinkResources = true
            proguardFiles(getDefaultProguardFile("proguard-android-optimize.txt"), "proguard-rules.pro")
            signingConfig = signingConfigs.findByName("release") ?: signingConfigs.getByName("debug")
        }
    }

    buildFeatures {
        compose = true
        buildConfig = true
    }

    packaging {
        // Smaller to download. Android unpacks them once.
        jniLibs.useLegacyPackaging = true
        resources.excludes += "/META-INF/{AL2.0,LGPL2.1,versions/**}"
    }

    testOptions.unitTests.isIncludeAndroidResources = true
}

kotlin {
    compilerOptions {
        freeCompilerArgs.addAll(
            listOf(
                "androidx.compose.material3.ExperimentalMaterial3Api",
                "androidx.compose.material3.ExperimentalMaterial3ExpressiveApi",
                "androidx.compose.foundation.layout.ExperimentalLayoutApi",
                "kotlinx.serialization.ExperimentalSerializationApi",
            ).map { "-opt-in=$it" },
        )
    }
}

// The core, in Rust. tools/setup.sh installs what this needs.
val ndkHome = androidComponents.sdkComponents.ndkDirectory
val buildCore = tasks.register<Exec>("buildCore") {
    val out = layout.buildDirectory.dir("core").get().asFile
    val root = rootProject.file("..")
    inputs.files(
        fileTree(root.resolve("crates/core/src")), fileTree(root.resolve("crates/android/src")),
        root.resolve("Cargo.lock"), root.resolve("crates/core/Cargo.toml"), root.resolve("crates/android/Cargo.toml"),
    )
    inputs.property("abis", abis)
    outputs.dir(out)
    workingDir = root
    environment("ANDROID_NDK_HOME", ndkHome.get().asFile.path)
    commandLine(
        listOf("cargo", "ndk", "--platform", "29", "-o", out.path) + abis.flatMap { listOf("-t", it) } +
            listOf("build", "--release", "--locked", "-p", "zrstream-android"),
    )
}

if (findProperty("noCore") == null) {
    android.sourceSets["main"].jniLibs.directories.add(layout.buildDirectory.dir("core").get().asFile.path)
    tasks.named("preBuild") { dependsOn(buildCore) }
}

dependencies {
    implementation(platform("androidx.compose:compose-bom:2026.11.01"))
    implementation("androidx.compose.material3:material3")
    implementation("androidx.compose.ui:ui")
    implementation("androidx.compose.material:material-icons-extended:1.7.8")
    implementation("androidx.activity:activity-compose:1.12.2")
    implementation("androidx.core:core-ktx:1.17.0")
    implementation("org.jetbrains.kotlinx:kotlinx-serialization-json:1.9.0")
    // Scans the code on the computer's screen without asking for the camera.
    implementation("com.google.android.gms:play-services-code-scanner:16.1.0")
    // The scanner brings one too old for asking permissions.
    implementation("androidx.fragment:fragment:1.8.9")

    testImplementation("junit:junit:4.13.2")
    testImplementation("org.robolectric:robolectric:4.16")
    testImplementation(platform("androidx.compose:compose-bom:2026.11.01"))
    testImplementation("androidx.compose.ui:ui-test-junit4")
    debugImplementation("androidx.compose.ui:ui-test-manifest")
}
