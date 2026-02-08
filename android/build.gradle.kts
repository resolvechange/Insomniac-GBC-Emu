// Top-level build file where you can add configuration options common to all sub-projects/modules.
plugins {
    id("com.android.application") version "8.2.0" apply false
    id("org.jetbrains.kotlin.android") version "1.9.20" apply false
}

tasks.register("clean", Delete::class) {
    delete(rootProject.layout.buildDirectory)
}

// Task to build native libraries with cargo-ndk
tasks.register("buildRustLibraries") {
    doLast {
        exec {
            workingDir = file("rust-bridge")
            commandLine(
                "cargo", "ndk",
                "-t", "arm64-v8a",
                "-t", "armeabi-v7a",
                "-t", "x86_64",
                "-t", "x86",
                "-o", "../app/src/main/jniLibs",
                "build", "--release"
            )
        }
    }
}
