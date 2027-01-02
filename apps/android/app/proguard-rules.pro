# The Rust library finds these by name (crates/rcqr-jni).
-keep class dev.nercone.rcqr.core.RCQRNative {
    native <methods>;
}
-keep class dev.nercone.rcqr.core.Reading {
    <init>(long, java.lang.String, byte[], boolean, int, int, int, double[]);
}
