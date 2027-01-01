plugins {
  alias(libs.plugins.android.application)
  alias(libs.plugins.kotlin.compose)
}

val releaseKeystorePath = System.getenv("ANIMECIX_KEYSTORE_PATH")
val releaseKeystorePassword = System.getenv("ANIMECIX_KEYSTORE_PASSWORD")
val releaseKeyAlias = System.getenv("ANIMECIX_KEY_ALIAS")
val releaseKeyPassword = System.getenv("ANIMECIX_KEY_PASSWORD")
val hasReleaseKeystore =
  !releaseKeystorePath.isNullOrBlank() &&
    !releaseKeystorePassword.isNullOrBlank() &&
    !releaseKeyAlias.isNullOrBlank() &&
    !releaseKeyPassword.isNullOrBlank() &&
    file(releaseKeystorePath).isFile

android {
  namespace = "com.veilzon.animecix"
  compileSdk {
    version =
      release(37) {
        minorApiLevel = 1
      }
  }

  defaultConfig {
    applicationId = "com.veilzon.animecix"
    minSdk = 26
    targetSdk = 36
    versionCode = 12
    versionName = "1.5.0.0027-mobile"
    ndk {
      abiFilters += listOf("arm64-v8a")
    }
  }

  signingConfigs {
    if (hasReleaseKeystore) {
      create("release") {
        storeFile = file(releaseKeystorePath!!)
        storePassword = releaseKeystorePassword
        keyAlias = releaseKeyAlias
        keyPassword = releaseKeyPassword
      }
    }
  }

  buildTypes {
    release {
      isMinifyEnabled = false
      signingConfig = signingConfigs.findByName("release") ?: signingConfigs.getByName("debug")
    }
  }

  compileOptions {
    sourceCompatibility = JavaVersion.VERSION_17
    targetCompatibility = JavaVersion.VERSION_17
  }

  buildFeatures {
    compose = true
  }

  packaging {
    resources {
      excludes += "/META-INF/{AL2.0,LGPL2.1}"
    }
  }
}

dependencies {
  val composeBom = platform(libs.androidx.compose.bom)
  implementation(composeBom)
  implementation(libs.androidx.compose.ui)
  implementation(libs.androidx.compose.foundation)
  implementation(libs.androidx.compose.material3)
  implementation(libs.androidx.activity.compose)
  implementation(libs.material.kolor)
  implementation(libs.coil.compose)
  implementation(libs.kotlinx.coroutines.android)
  implementation(libs.libmpvkt.compose)
  implementation(libs.okhttp)
  implementation("com.journeyapps:zxing-android-embedded:4.3.0")
}
