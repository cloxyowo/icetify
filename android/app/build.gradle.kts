plugins {
    id("com.android.application")
    id("org.jetbrains.kotlin.plugin.compose")
}
// Discord's SDK is not redistributable, so presence is built only when you add its AAR here
val discordSdk = file("libs/discord_partner_sdk.aar").exists()

android {
    namespace = "com.icetify"
    compileSdk = 37
    defaultConfig {
        applicationId = "com.icetify"
        minSdk = 29
        targetSdk = 37
        versionCode = 13
        versionName = "0.13.0"
        if (discordSdk) externalNativeBuild { cmake { arguments += "-DANDROID_STL=c++_shared" } }
    }
    // The key is the one in ~/.android; release.yml puts the real one there
    buildTypes { release { signingConfig = signingConfigs.getByName("debug") } }
    buildFeatures { compose = true; prefab = discordSdk }
    if (discordSdk) externalNativeBuild { cmake { path = file("src/main/cpp/CMakeLists.txt") } }
    compileOptions {
        isCoreLibraryDesugaringEnabled = true
        sourceCompatibility = JavaVersion.VERSION_17
        targetCompatibility = JavaVersion.VERSION_17
    }
}
dependencies {
    if (discordSdk) {
        implementation(files("libs/discord_partner_sdk.aar"))
        implementation("androidx.browser:browser:1.8.0")
    }
    coreLibraryDesugaring("com.android.tools:desugar_jdk_libs_nio:2.1.5")
    implementation("com.github.teamnewpipe:NewPipeExtractor:v0.27.2")
    implementation("androidx.media3:media3-datasource:1.9.0")
    implementation(platform("androidx.compose:compose-bom:2026.03.00"))
    implementation("androidx.compose.material3:material3")
    implementation("androidx.activity:activity-compose:1.12.0")
    implementation("androidx.media3:media3-exoplayer:1.9.0")
    implementation("androidx.media3:media3-session:1.9.0")
    implementation("io.coil-kt.coil3:coil-compose:3.3.0")
    implementation("io.coil-kt.coil3:coil-network-okhttp:3.3.0")
    implementation("com.google.android.gms:play-services-cast-framework:22.3.1")
    implementation("androidx.mediarouter:mediarouter:1.7.0")
    implementation("com.google.guava:guava:33.5.0-android")
}
