plugins {
    id("com.android.application")
}

android {
    namespace = "org.lunaruav.gcs"
    compileSdk = 35

    defaultConfig {
        applicationId = "org.lunaruav.gcs"
        minSdk = 26
        targetSdk = 35
        versionCode = 7
        versionName = "0.3.0-usbtest2"

        ndk {
            abiFilters += listOf("arm64-v8a")
        }
    }

    buildTypes {
        debug {
            isMinifyEnabled = false
        }
        release {
            isMinifyEnabled = false
            signingConfig = signingConfigs.getByName("debug")
        }
    }

    sourceSets {
        getByName("main") {
            jniLibs.srcDirs("src/main/jniLibs")
        }
    }

    compileOptions {
        sourceCompatibility = JavaVersion.VERSION_11
        targetCompatibility = JavaVersion.VERSION_11
    }
}

dependencies {
    implementation("com.github.mik3y:usb-serial-for-android:3.8.1")
}
