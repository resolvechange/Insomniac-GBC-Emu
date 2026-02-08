# Add project specific ProGuard rules here.

# Keep JNI methods
-keepclasseswithmembernames class * {
    native <methods>;
}

# Keep EmulatorCore and its native methods
-keep class com.insomniacpanda.gbcemu.EmulatorCore {
    *;
}

# Keep Google Cast classes
-keep class com.google.android.gms.cast.** { *; }
-keep class androidx.mediarouter.** { *; }

# Keep CastOptionsProvider
-keep class com.insomniacpanda.gbcemu.CastOptionsProvider { *; }
