/** A processor architecture of Android, as Android and as Rust call it. */
enum class ABI(val directory: String, val target: String, private val linkerPrefix: String) {
    ARM64("arm64-v8a", "aarch64-linux-android", "aarch64-linux-android"),
    ARM("armeabi-v7a", "armv7-linux-androideabi", "armv7a-linux-androideabi"),
    X86_64("x86_64", "x86_64-linux-android", "x86_64-linux-android");

    /** The environment variable with which Cargo is told the linker. */
    val linkerVariable: String
        get() = "CARGO_TARGET_${target.uppercase().replace('-', '_')}_LINKER"

    /** The name of the NDK's linker for programs from `minSDK` on. */
    fun linker(minSDK: Int): String = "$linkerPrefix$minSDK-clang"

    companion object {
        fun of(directory: String): ABI =
            entries.firstOrNull { it.directory == directory }
                ?: throw IllegalArgumentException("Unknown ABI: $directory")
    }
}
