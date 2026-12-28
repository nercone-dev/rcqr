import java.io.ByteArrayOutputStream
import java.io.File
import javax.inject.Inject
import org.gradle.api.DefaultTask
import org.gradle.api.GradleException
import org.gradle.api.file.ConfigurableFileCollection
import org.gradle.api.file.DirectoryProperty
import org.gradle.api.file.FileSystemOperations
import org.gradle.api.provider.ListProperty
import org.gradle.api.provider.Property
import org.gradle.api.tasks.CacheableTask
import org.gradle.api.tasks.Input
import org.gradle.api.tasks.InputFiles
import org.gradle.api.tasks.Internal
import org.gradle.api.tasks.Optional
import org.gradle.api.tasks.OutputDirectory
import org.gradle.api.tasks.PathSensitive
import org.gradle.api.tasks.PathSensitivity
import org.gradle.api.tasks.TaskAction
import org.gradle.process.ExecOperations

/**
 * Compiles a Rust library for every ABI, into a directory for each.
 *
 * All of them are built by one call of Cargo, which divides the work among the
 * processors and compiles build scripts only once.
 */
@CacheableTask
abstract class CargoBuild : DefaultTask() {
    /** The directory of the Cargo workspace. */
    @get:Internal
    abstract val workspace: DirectoryProperty

    /** Everything in the workspace that the library is made of. */
    @get:InputFiles
    @get:PathSensitive(PathSensitivity.RELATIVE)
    abstract val sources: ConfigurableFileCollection

    @get:Input
    abstract val packageName: Property<String>

    /** The names of the ABIs, as Android calls them. */
    @get:Input
    abstract val abis: ListProperty<String>

    @get:Input
    abstract val minSDK: Property<Int>

    @get:Input
    abstract val ndkVersion: Property<String>

    /** What the compiler says about itself. */
    @get:Input
    abstract val compiler: Property<String>

    /** Flags for the compiler from the environment, separated by the character 0x1F. */
    @get:Input
    @get:Optional
    abstract val encodedFlags: Property<String>

    /** The same, separated by spaces. Cargo only looks at them without the others. */
    @get:Input
    @get:Optional
    abstract val flags: Property<String>

    @get:Internal
    abstract val ndkDirectory: DirectoryProperty

    /** Where Cargo keeps what it can use again. */
    @get:Internal
    abstract val targetDirectory: DirectoryProperty

    @get:OutputDirectory
    abstract val outputDirectory: DirectoryProperty

    @get:Inject
    abstract val exec: ExecOperations

    @get:Inject
    abstract val files: FileSystemOperations

    @TaskAction
    fun build() {
        val targets: List<ABI> = abis.get().map(ABI::of)
        val tools: File = toolchain()
        val ownFlags: List<String>? = encodedFlags.orNull?.split(SEPARATOR) ?: flags.orNull?.split(' ')
        exec.exec {
            workingDir(workspace)
            executable(CargoTools.find("cargo"))
            args("build", "--release", "--locked", "--package", packageName.get())
            args("--target-dir", targetDirectory.get().asFile.path)
            if (ownFlags != null) {
                val all: List<String> = ownFlags.filter(String::isNotEmpty) + pathFlags()
                environment("CARGO_ENCODED_RUSTFLAGS", all.joinToString(SEPARATOR))
            }
            for (abi in targets) {
                args("--target", abi.target)
                environment(abi.linkerVariable, tools.resolve(CargoTools.script(abi.linker(minSDK.get()))).path)
                if (ownFlags == null) {
                    // The environment would replace what the configuration of Cargo says; this is added to it.
                    val list: String = pathFlags().joinToString { "'$it'" }
                    args("--config", "target.${abi.target}.rustflags=[$list]")
                }
            }
        }
        val library = "lib${packageName.get().replace('-', '_')}.so"
        files.sync {
            for (abi in targets) {
                from(targetDirectory.file("${abi.target}/release/$library")) { into(abi.directory) }
            }
            into(outputDirectory)
        }
    }

    private fun toolchain(): File {
        val hosts: File = ndkDirectory.get().asFile.resolve("toolchains/llvm/prebuilt")
        val host: File = hosts.listFiles()?.firstOrNull(File::isDirectory)
            ?: throw GradleException("The NDK in $hosts has no compiler")
        return host.resolve("bin")
    }

    /** Messages of the library name files. Those must not tell where on this computer they are. */
    private fun pathFlags(): List<String> {
        val sysroot = ByteArrayOutputStream()
        exec.exec {
            workingDir(workspace)
            commandLine(CargoTools.find("rustc"), "--print", "sysroot")
            standardOutput = sysroot
        }
        return listOf(
            CargoTools.home.path to "/cargo",
            sysroot.toString().trim() to "/rust",
            workspace.get().asFile.canonicalPath to "/rcqr",
        ).map { (from, to) -> "--remap-path-prefix=$from=$to" }
    }

    private companion object {
        /** What Cargo separates flags with, as they can contain spaces. */
        const val SEPARATOR = "\u001F"
    }
}
