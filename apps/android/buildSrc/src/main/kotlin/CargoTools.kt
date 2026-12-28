import java.io.File

/** The programs that come with Rust. */
object CargoTools {
    private val isWindows: Boolean = System.getProperty("os.name").startsWith("Windows")

    /** Where Cargo keeps programs and the sources of crates. */
    val home: File = System.getenv("CARGO_HOME")?.let(::File) ?: File(System.getProperty("user.home"), ".cargo")

    /** Programs that are not started from a shell often lack Cargo's directory in PATH. */
    fun find(program: String): String {
        val name: String = if (isWindows) "$program.exe" else program
        val installed: File = home.resolve("bin").resolve(name)
        return if (installed.canExecute()) installed.path else name
    }

    /** The name of a script of the NDK. */
    fun script(name: String): String = if (isWindows) "$name.cmd" else name
}
