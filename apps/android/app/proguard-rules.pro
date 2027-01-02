# The Rust library finds these by name (crates/rcqr-jni).
-keep class dev.nercone.rcqr.core.RCQRNative {
    native <methods>;
}
-keep class dev.nercone.rcqr.core.Reading {
    <init>(long, java.lang.String, byte[], boolean, int, int, int, double[]);
}
# The system keeps these by name for the time that it stops the application, also over an update.
-keepnames enum dev.nercone.rcqr.** { *; }
