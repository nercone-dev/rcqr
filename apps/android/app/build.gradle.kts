plugins {
    alias(libs.plugins.android.application)
    alias(libs.plugins.kotlin.compose)
    alias(libs.plugins.kotlin.serialization)
}

val minimumSDK = 26

// -Prcqr.abis=arm64-v8a builds only what a device at hand needs.
val abiNames: List<String> = providers.gradleProperty("rcqr.abis")
    .getOrElse("arm64-v8a,armeabi-v7a,x86_64")
    .split(',')

android {
    namespace = "dev.nercone.rcqr"
    compileSdk {
        version = release(37) { minorApiLevel = 1 }
    }
    ndkVersion = "30.0.16248370"

    defaultConfig {
        applicationId = "dev.nercone.rcqr"
        minSdk = minimumSDK
        targetSdk = 37
        versionCode = 600
        versionName = "0.6.0"
        testInstrumentationRunner = "androidx.test.runner.AndroidJUnitRunner"
        // Libraries bring code for others, too, on which this application would lack its own.
        ndk { abiFilters += abiNames }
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

    buildFeatures {
        compose = true
    }

    androidResources {
        generateLocaleConfig = true
        // Libraries have texts in many more, of which only some would be shown.
        localeFilters += listOf("en", "ja")
    }

    lint {
        warningsAsErrors = true
        // New versions are a matter of Dependabot, not of a build that worked yesterday.
        disable += setOf("AndroidGradlePluginVersion", "GradleDependency", "NewerVersionAvailable")
        // It does not see that abiNames has x86_64.
        disable += "ChromeOsAbiSupport"
    }

    dependenciesInfo {
        // Encrypted for Google Play, and of no use to anybody else.
        includeInApk = false
        includeInBundle = false
    }
}

androidComponents {
    val workspace = layout.projectDirectory.dir("../../..")
    val cargoBuild = tasks.register<CargoBuild>("cargoBuild") {
        description = "Compiles the Rust library."
        this.workspace = workspace
        sources.from(
            workspace.files("Cargo.toml", "Cargo.lock", "build.rs", "crates/rcqr-jni/Cargo.toml"),
            workspace.dir("src").asFileTree.matching { include("**/*.rs") },
            workspace.dir("crates/rcqr-jni/src"),
        )
        packageName = "rcqr-jni"
        abis = abiNames
        minSDK = minimumSDK
        compiler = providers.exec {
            workingDir(workspace)
            commandLine(CargoTools.find("rustc"), "--version", "--verbose")
        }.standardOutput.asText
        encodedFlags = providers.environmentVariable("CARGO_ENCODED_RUSTFLAGS")
        flags = providers.environmentVariable("RUSTFLAGS")
        ndkVersion = android.ndkVersion
        ndkDirectory = sdkComponents.ndkDirectory
        targetDirectory = layout.buildDirectory.dir("cargo")
    }
    onVariants { variant ->
        variant.sources.jniLibs?.addGeneratedSourceDirectory(cargoBuild, CargoBuild::outputDirectory)
    }
}

dependencies {
    implementation(platform(libs.compose.bom))
    implementation(libs.androidx.core)
    implementation(libs.androidx.activity.compose)
    implementation(libs.androidx.lifecycle.runtime.compose)
    implementation(libs.androidx.lifecycle.viewmodel.compose)
    implementation(libs.androidx.exifinterface)
    implementation(libs.compose.ui)
    implementation(libs.compose.foundation)
    implementation(libs.compose.material3)
    implementation(libs.compose.material3.navigation.suite)
    implementation(libs.camera.core)
    implementation(libs.camera.camera2)
    implementation(libs.camera.lifecycle)
    implementation(libs.camera.compose)
    implementation(libs.kotlinx.serialization.json)
    implementation(libs.kotlinx.coroutines.android)

    testImplementation(libs.junit)
    testImplementation(libs.kotlinx.coroutines.test)
    androidTestImplementation(libs.androidx.test.junit)
    androidTestImplementation(libs.androidx.test.runner)
}
