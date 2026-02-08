# GBC Emulator Android App

## Prerequisites

1. **Android SDK** - Install via Android Studio
2. **NDK** - Required for native libraries
3. **Rust** - Install from https://rustup.rs
4. **cargo-ndk** - Install with: `cargo install cargo-ndk`
5. **Android Rust targets**:
   ```bash
   rustup target add aarch64-linux-android armv7-linux-androideabi x86_64-linux-android i686-linux-android
   ```

## Building

### 1. Build Native Libraries

```bash
cd rust-bridge
cargo ndk -t arm64-v8a -t armeabi-v7a -t x86_64 -t x86 \
    -o ../app/src/main/jniLibs build --release
```

### 2. Build APK

```bash
# Debug build
./gradlew assembleDebug

# Release build
./gradlew assembleRelease
```

The APK will be at `app/build/outputs/apk/release/app-release.apk`

### 3. Install on Device

```bash
adb install app/build/outputs/apk/release/app-release.apk
```

## Features

- Full GBC emulation via gbc-core
- Touch controls with D-pad and buttons
- Gamepad/controller support
- Link Cable multiplayer via Firebase relay
- Chromecast streaming support
- Save states and battery saves
- Open ROM files directly (.gb, .gbc)

## Project Structure

```
android/
├── app/
│   ├── src/main/
│   │   ├── java/com/insomniacpanda/gbcemu/
│   │   │   ├── MainActivity.kt         # Main activity
│   │   │   ├── EmulatorCore.kt          # JNI wrapper
│   │   │   ├── EmulatorRenderer.kt      # OpenGL ES renderer
│   │   │   ├── AudioPlayer.kt           # AudioTrack output
│   │   │   ├── InputHandler.kt          # Touch/gamepad input
│   │   │   ├── LinkCableManager.kt      # Firebase rooms
│   │   │   ├── CastManager.kt           # Chromecast
│   │   │   └── CastOptionsProvider.kt   # Cast SDK config
│   │   ├── res/                         # Android resources
│   │   └── AndroidManifest.xml
│   └── build.gradle.kts
├── rust-bridge/                         # JNI native library
│   ├── src/lib.rs
│   └── Cargo.toml
├── build.gradle.kts
└── settings.gradle.kts
```
