from __future__ import annotations

import argparse
import os
import stat
import sys
from abc import ABC, abstractmethod
from typing import IO, BinaryIO, ClassVar, Dict, Iterator, List, NoReturn, Optional, Sequence, Tuple, Type

try:
    import fcntl
except ImportError:
    # Windows has none.
    fcntl = None  # type: ignore[assignment]

from .helpers import QRCode, QRErrorCorrection, Raster
from .helpers.raster import RGB
from .versions import RCQR1, RCQR1Palette, RCQR1Reading, RCQRReading

class CLIParser(argparse.ArgumentParser):
    """A parser whose exit status does not depend on whether anybody reads what it prints.

    Python 3.9 and 3.10 raise the failure of writing it, and later versions
    ignore it. Subcommands get parsers of the same class.
    """

    def error(self, message: str) -> NoReturn:
        try:
            super().error(message)
        except OSError:
            CLI.silence(sys.stderr)
            sys.exit(2)

    def print_help(self, file: Optional[IO[str]] = None) -> None:
        try:
            super().print_help(file)
        except OSError:
            CLI.silence(sys.stdout if file is None else file)

class CLIVersion(ABC):
    """What the command line needs from one RCQR version.

    The options shared by every version (--spec, --format, --output,
    --error-correction, --qr-version, --quiet-zone, --module-size) belong to
    CLI. A version adds only what is its own: its generate options, and the
    lines inspect prints for it.
    """

    VERSION: ClassVar[int]

    @classmethod
    @abstractmethod
    def add_generate_arguments(cls, parser: argparse.ArgumentParser) -> List[argparse.Action]:
        """Adds this version's generate options and returns them.

        Each option's dest must start with "v<VERSION>_" so that versions
        never share a dest.
        """

    @classmethod
    @abstractmethod
    def generate(cls, args: argparse.Namespace, text: str, format: str) -> Tuple[bytes, Optional[str]]:
        """The image of a symbol for text, and a warning about it if there is
        one; raises ValueError on failure."""

    @classmethod
    @abstractmethod
    def readings(cls, raster: Raster, multiple: bool) -> Sequence[RCQRReading]:
        """One or all the symbols in an image. Raises ValueError if none were read."""

    @classmethod
    @abstractmethod
    def describe(cls, reading: RCQRReading) -> List[Tuple[str, str]]:
        """Returns (label, value) lines for one symbol."""

class CLIVersion1(CLIVersion):
    VERSION: ClassVar[int] = RCQR1.VERSION
    PALETTES: ClassVar[Dict[str, RCQR1Palette]] = {
        "dark": RCQR1Palette.DARK,
        "light": RCQR1Palette.LIGHT,
        "vivid": RCQR1Palette.VIVID,
    }

    @classmethod
    def add_generate_arguments(cls, parser: argparse.ArgumentParser) -> List[argparse.Action]:
        group = parser.add_argument_group("RCQR v1 options")
        # A mutually exclusive group cannot have a title, so it goes in a titled group.
        colors = group.add_mutually_exclusive_group()
        return [
            colors.add_argument("-p", "--palette", dest="v1_palette", choices=tuple(cls.PALETTES), default=None,
                                help="named colors (default: dark)"),
            colors.add_argument("--colors", dest="v1_colors", nargs=5, type=CLI.color, default=None,
                                metavar=("FRONT", "BACKGROUND", "RED", "GREEN", "BLUE"),
                                help="colors as six hexadecimal digits each, with or without #"),
        ]

    @classmethod
    def palette(cls, args: argparse.Namespace) -> RCQR1Palette:
        if args.v1_colors is not None:
            front, background, *layers = args.v1_colors
            return RCQR1Palette(front, background, layers)
        return cls.PALETTES[args.v1_palette or "dark"]

    @classmethod
    def generate(cls, args: argparse.Namespace, text: str, format: str) -> Tuple[bytes, Optional[str]]:
        palette = cls.palette(args)
        symbol = RCQR1.from_text(text, palette, QRErrorCorrection[args.error_correction], args.qr_version)
        if format == "png":
            size = args.module_size if args.module_size is not None else RCQR1.DEFAULT_MODULE_SIZE
            image = symbol.to_raster(size, args.quiet_zone).to_png()
        else:
            image = symbol.to_svg(args.quiet_zone).encode("ascii")
        warning = None if palette.compatible else "the contrast of these colors is too low for some QR code readers"
        return image, warning

    @classmethod
    def readings(cls, raster: Raster, multiple: bool) -> List[RCQR1Reading]:
        readings = RCQR1.read_all(raster) if multiple else [RCQR1.read(raster)]
        if not readings:
            raise ValueError("No symbol found")
        return readings

    @classmethod
    def describe(cls, reading: RCQRReading) -> List[Tuple[str, str]]:
        assert isinstance(reading, RCQR1Reading)
        code = reading.code
        # A symbol that was read is shown even if its text does not decode.
        try:
            text = CLI.printable(reading.text)
        except ValueError as e:
            text = f"{e} ({code.data.hex()})"
        return [
            ("Layers", "read" if reading.layered else "not read"),
            ("QR version", f"{code.version} ({code.size}x{code.size})"),
            ("Correction", code.error_correction.name),
            ("Mask", str(code.mask)),
            ("Restored", f"{reading.restored} of {code.size * code.size} modules"),
            ("Text", text),
        ]

class CLI:
    # Every supported version, oldest first. The last one is the default.
    VERSIONS: ClassVar[Tuple[Type[CLIVersion], ...]] = (CLIVersion1,)
    FORMATS: ClassVar[Tuple[str, ...]] = ("svg", "png")
    LABEL_WIDTH: ClassVar[int] = 13
    # No QR code holds more bytes (7089 digits); a line break may follow them.
    MAX_TEXT: ClassVar[int] = 7089 + 2
    # Pixels take 8 bytes at most; the rest is for the structure of the file.
    MAX_FILE_SIZE: ClassVar[int] = Raster.MAX_PIXELS * 9
    READ_SIZE: ClassVar[int] = 1 << 20
    # Marks that change the direction of text, and separators of lines and paragraphs.
    LAYOUT_CHARACTERS: ClassVar[str] = "\u061c\u200e\u200f\u2028\u2029\u202a\u202b\u202c\u202d\u202e\u2066\u2067\u2068\u2069"

    @staticmethod
    def latest() -> Type[CLIVersion]:
        return CLI.VERSIONS[-1]

    @staticmethod
    def version(number: int) -> Type[CLIVersion]:
        for version in CLI.VERSIONS:
            if version.VERSION == number:
                return version
        raise ValueError(f"unknown RCQR version: {number}")

    @staticmethod
    def integer(text: str) -> int:
        # ASCII digits after an optional plus sign only: int() would also take
        # "3_2", surrounding spaces and non-ASCII digits, which the Rust tool refuses.
        digits = (text[1:] if text.startswith("+") else text).lstrip("0") or text[-1:]
        if not (digits.isascii() and digits.isdigit() and len(digits) <= 9):
            raise argparse.ArgumentTypeError(f"invalid integer: {text!r}")
        return int(digits)

    @staticmethod
    def positive_integer(text: str) -> int:
        value = CLI.integer(text)
        if value < 1:
            raise argparse.ArgumentTypeError("must be 1 or greater")
        return value

    @staticmethod
    def qr_version(text: str) -> int:
        value = CLI.integer(text)
        if not QRCode.MIN_VERSION <= value <= QRCode.MAX_VERSION:
            raise argparse.ArgumentTypeError("must be 1 to 40")
        return value

    @staticmethod
    def color(text: str) -> RGB:
        digits = text[1:] if text.startswith("#") else text
        if len(digits) != 6 or any(c not in "0123456789abcdefABCDEF" for c in digits):
            raise argparse.ArgumentTypeError(f"invalid color: {text!r}")
        r, g, b = bytes.fromhex(digits)
        return r, g, b

    @staticmethod
    def printable(text: str) -> str:
        """text with the characters escaped that control the terminal, or the
        lines and the order in which text is shown."""
        out = []
        for c in text:
            if ord(c) < 0x20 or 0x7F <= ord(c) < 0xA0:
                out.append(f"\\x{ord(c):02x}")
            elif c in CLI.LAYOUT_CHARACTERS:
                out.append(f"\\u{ord(c):04x}")
            else:
                out.append(c)
        return "".join(out)

    @staticmethod
    def add_spec_argument(parser: argparse.ArgumentParser) -> None:
        numbers = [version.VERSION for version in CLI.VERSIONS]
        parser.add_argument("-s", "--spec", type=CLI.integer, choices=numbers, default=CLI.latest().VERSION, metavar="VERSION",
                            help="RCQR specification version: %s (default: %d, the latest)"
                                 % (", ".join(map(str, numbers)), CLI.latest().VERSION))

    @staticmethod
    def parser() -> Tuple[argparse.ArgumentParser, Dict[int, List[argparse.Action]]]:
        """Returns the parser and, for each version, the generate options it added."""
        parser = CLIParser(prog="rcqr", description="Generate and read RCQRs (QR codes with colored layers).")
        sub = parser.add_subparsers(dest="command", metavar="COMMAND")
        sub.required = True

        gen = sub.add_parser("generate", aliases=("g",), help="generate an RCQR")
        CLI.add_spec_argument(gen)
        gen.add_argument("text", nargs="?", default="-", metavar="TEXT",
                         help="the text to encode; read from standard input, without its last line break, if omitted or '-'")
        gen.add_argument("-f", "--format", choices=CLI.FORMATS, default=None,
                         help="image format (default: png if the output file ends in .png, otherwise svg)")
        gen.add_argument("-o", "--output", default=None, metavar="FILE", help="file to write (default: standard output)")
        gen.add_argument("-e", "--error-correction", choices=[level.name for level in QRErrorCorrection], default="M",
                         help="error correction level of the QR code (default: M)")
        gen.add_argument("--qr-version", type=CLI.qr_version, default=None, metavar="NUMBER",
                         help="QR code version, 1 to 40 (default: the smallest that fits)")
        gen.add_argument("-q", "--quiet-zone", type=CLI.integer, default=4, metavar="MODULES",
                         help="width of the margin in modules (default: 4)")
        gen.add_argument("-m", "--module-size", type=CLI.positive_integer, default=None, metavar="PIXELS",
                         help="size of a module in a png image (default: 8)")
        options = {version.VERSION: version.add_generate_arguments(gen) for version in CLI.VERSIONS}
        gen.set_defaults(run=CLI.generate, command_parser=gen)

        for name, alias, run, description in (
                ("read", "r", CLI.read, "print the text of RCQRs and QR codes"),
                ("inspect", "i", CLI.inspect, "show the contents of RCQRs and QR codes")):
            command = sub.add_parser(name, aliases=(alias,), help=description)
            CLI.add_spec_argument(command)
            command.add_argument("--all", action="store_true", help="report every readable code in each image")
            command.add_argument("files", nargs="*", metavar="FILE",
                                 help="PNG images; one is read from standard input if omitted or '-'")
            command.set_defaults(run=run, command_parser=command)
        return parser, options

    @staticmethod
    def standard_input() -> BinaryIO:
        if sys.stdin is None:
            raise ValueError("standard input is closed")
        return sys.stdin.buffer

    @staticmethod
    def write(data: bytes) -> None:
        if sys.stdout is None:
            raise ValueError("standard output is closed")
        sys.stdout.buffer.write(data)

    @staticmethod
    def report(message: str) -> None:
        """Prints a message to standard error, or nowhere if that is closed.

        print would write to standard output then, into the image. That nobody
        reads the messages is no reason to do anything else than without them.
        """
        if sys.stderr is None:
            return
        try:
            # Up to Python 3.8, it would only be written at exit.
            print(f"rcqr: {message}", file=sys.stderr, flush=True)
        except OSError:
            CLI.silence(sys.stderr)

    @staticmethod
    def silence(stream: IO[str]) -> None:
        """Sends the rest of the output to a stream nowhere, so that the flush at
        exit does not fail again. The Python documentation (signal module, "Note
        on SIGPIPE") advises so."""
        devnull = os.open(os.devnull, os.O_WRONLY)
        os.dup2(devnull, stream.fileno())
        os.close(devnull)

    @staticmethod
    def write_file(name: str, data: bytes) -> None:
        """Writes a file, or replaces it as a whole, so that the old one is left as it was if that fails.

        It is only overwritten in place in a folder without write permission,
        or if the new one could not get the owner, group and permissions of the
        old one.
        """
        # Without its last separator, this would be the name of a file.
        if name.endswith((os.sep, os.altsep or os.sep)):
            raise IsADirectoryError(name)
        old: Optional[os.stat_result] = None
        try:
            status = os.stat(name)
        except FileNotFoundError:
            pass
        else:
            # A device or a pipe has no content that could be lost.
            if not stat.S_ISREG(status.st_mode):
                return CLI.overwrite_file(name, data)
            # Opened without a change, to see whether it may be written.
            os.close(os.open(name, os.O_WRONLY))
            old = status
        # The file that a symbolic link leads to is replaced, not the link. Any
        # other new file is made where the system says that it is.
        target = os.path.realpath(name) if old is not None or os.path.islink(name) else name
        try:
            temporary, output = CLI.temporary_file(os.path.dirname(target), old is not None)
        except (PermissionError, FileNotFoundError):
            # /dev/fd, where /dev/stdout can lead, has files but takes none.
            if old is None:
                raise
            return CLI.overwrite_file(name, data)
        try:
            with output:
                # Before there is anything in it that others may not read.
                same = old is None or CLI.take_over(temporary, output, old)
                if same:
                    output.write(data)
                    output.flush()
                    CLI.sync(output.fileno())
            if same:
                os.replace(temporary, target)
        except BaseException:
            os.remove(temporary)
            raise
        if same:
            CLI.sync_folder(os.path.dirname(target))
            return
        os.remove(temporary)
        CLI.overwrite_file(name, data)

    @staticmethod
    def sync(file: int) -> None:
        """Waits until a file is on the disk."""
        if fcntl is not None and hasattr(fcntl, "F_FULLFSYNC"):
            # On macOS, fsync leaves it in the memory of the disk.
            try:
                fcntl.fcntl(file, fcntl.F_FULLFSYNC)
                return
            except OSError:
                # Not every file system can.
                pass
        os.fsync(file)

    @staticmethod
    def sync_folder(folder: str) -> None:
        """The same for the names in a folder, as far as the system can. The file is complete without it."""
        try:
            descriptor = os.open(folder or os.curdir, os.O_RDONLY)
        except OSError:
            return
        try:
            CLI.sync(descriptor)
        except OSError:
            pass
        finally:
            os.close(descriptor)

    @staticmethod
    def take_over(name: str, file: BinaryIO, old: os.stat_result) -> bool:
        """Gives a new file the owner, the group and the permissions of an old
        one; False if that is not possible."""
        mode = stat.S_IMODE(old.st_mode)
        try:
            if not hasattr(os, "fchown"):
                os.chmod(name, mode)
                return True
            new = os.fstat(file.fileno())
            if (new.st_uid, new.st_gid) != (old.st_uid, old.st_gid):
                os.fchown(file.fileno(), old.st_uid, old.st_gid)
            os.fchmod(file.fileno(), mode)
        except OSError:
            return False
        return True

    @staticmethod
    def overwrite_file(name: str, data: bytes) -> None:
        with open(name, "wb") as file:
            file.write(data)

    @staticmethod
    def temporary_file(folder: str, private: bool) -> Tuple[str, BinaryIO]:
        """A new file in folder, with the usual permissions or, if it is private, for nobody else."""
        flags = os.O_WRONLY | os.O_CREAT | os.O_EXCL | getattr(os, "O_BINARY", 0)
        number = 0
        while True:
            name = os.path.join(folder, f".rcqr-{os.getpid()}-{number}.tmp")
            try:
                return name, os.fdopen(os.open(name, flags, 0o600 if private else 0o666), "wb")
            except FileExistsError:
                number += 1

    @staticmethod
    def format_of(args: argparse.Namespace) -> str:
        if args.format is not None:
            return args.format
        return "png" if args.output is not None and args.output.lower().endswith(".png") else "svg"

    @staticmethod
    def check_generate(args: argparse.Namespace, options: Dict[int, List[argparse.Action]]) -> Optional[str]:
        """Returns why the generate options do not fit together, or None if they do."""
        version = CLI.version(args.spec)
        if args.output == "":
            return "-o/--output needs the name of a file"
        if args.module_size is not None and CLI.format_of(args) != "png":
            return "-m/--module-size is only for png images"
        for number, actions in options.items():
            if number == version.VERSION:
                continue
            for action in actions:
                if getattr(args, action.dest) != action.default:
                    return f"{'/'.join(action.option_strings)} is not available in RCQR v{version.VERSION}"
        return None

    @staticmethod
    def generate(args: argparse.Namespace) -> int:
        text = args.text
        if text == "-":
            try:
                data = CLI.standard_input().read(CLI.MAX_TEXT + 1)
                if len(data) > CLI.MAX_TEXT:
                    raise ValueError("Data does not fit in the symbol")
                text = data.decode("utf-8")
            except UnicodeDecodeError:
                raise ValueError("standard input is not UTF-8") from None
            except OSError:
                raise ValueError("cannot read standard input") from None
            if text.endswith("\n"):
                text = text[:-2] if text.endswith("\r\n") else text[:-1]
        image, warning = CLI.version(args.spec).generate(args, text, CLI.format_of(args))
        if warning is not None:
            CLI.report(f"warning: {warning}")
        if args.output is None:
            CLI.write(image)
            return 0
        try:
            CLI.write_file(args.output, image)
        except OSError:
            raise ValueError(f"{CLI.printable(args.output)}: cannot write the file") from None
        return 0

    @staticmethod
    def rasters(files: Sequence[str]) -> Iterator[Tuple[str, Optional[Raster]]]:
        """The images in files; None for one that cannot be read, after reporting it."""
        for name in files or ["-"]:
            try:
                if name == "-":
                    raster = CLI.read_raster(CLI.standard_input())
                else:
                    with open(name, "rb") as file:
                        raster = CLI.read_raster(file)
            except OSError:
                CLI.report(f"{CLI.printable(name)}: cannot read the file")
                yield name, None
            except ValueError as e:
                CLI.report(f"{CLI.printable(name)}: {e}")
                yield name, None
            else:
                yield name, raster

    @staticmethod
    def read_raster(file: BinaryIO) -> Raster:
        """The PNG image in a file, of which no more is read than needed to refuse it."""
        data = file.read(len(Raster.PNG_SIGNATURE))
        if data == Raster.PNG_SIGNATURE:
            # In parts, as reading reserves memory for all that is asked for.
            parts = [data]
            size = len(data)
            while parts[-1]:
                if size > CLI.MAX_FILE_SIZE:
                    raise ValueError("image is too large")
                parts.append(file.read(CLI.READ_SIZE))
                size += len(parts[-1])
            data = b"".join(parts)
        return Raster.from_png(data)

    @staticmethod
    def read(args: argparse.Namespace) -> int:
        version = CLI.version(args.spec)
        status = 0
        for name, raster in CLI.rasters(args.files):
            if raster is None:
                status = 1
                continue
            try:
                readings = version.readings(raster, args.all)
            except ValueError as e:
                CLI.report(f"{CLI.printable(name)}: {e}")
                status = 1
                continue
            for reading in readings:
                try:
                    text = reading.text
                except ValueError as e:
                    CLI.report(f"{CLI.printable(name)}: {e}")
                    status = 1
                    continue
                CLI.write(text.encode("utf-8") + b"\n")
        return status

    @staticmethod
    def inspect(args: argparse.Namespace) -> int:
        version = CLI.version(args.spec)
        status = 0
        for i, (name, raster) in enumerate(CLI.rasters(args.files)):
            if i > 0:
                CLI.write(b"\n")
            if raster is None:
                status = 1
                continue
            try:
                readings = version.readings(raster, args.all)
            except ValueError as e:
                CLI.report(f"{CLI.printable(name)}: {e}")
                status = 1
                continue
            for index, reading in enumerate(readings):
                if index:
                    CLI.write(b"\n")
                lines = [("Version", str(version.VERSION))] + version.describe(reading)
                for label, value in lines:
                    CLI.write(f"{label + ':':<{CLI.LABEL_WIDTH}}{value}\n".encode("utf-8"))
        return status

    @staticmethod
    def main(argv: Optional[Sequence[str]] = None) -> None:
        parser, options = CLI.parser()
        try:
            args = parser.parse_args(argv)
            if args.run is CLI.generate:
                problem = CLI.check_generate(args, options)
                if problem is not None:
                    args.command_parser.error(problem)
        except SystemExit:
            # After the help or a usage error, whose reader may not have wanted all of it.
            for stream in (sys.stdout, sys.stderr):
                try:
                    if stream is not None:
                        stream.flush()
                except OSError:
                    CLI.silence(stream)
            raise
        try:
            code = args.run(args)
            # Flushed here, so that a closed pipe is seen here and not at exit.
            if sys.stdout is not None:
                sys.stdout.flush()
        except ValueError as e:
            CLI.report(str(e))
            code = 1
        except OSError as e:
            if sys.stdout is not None:
                CLI.silence(sys.stdout)
            # The reader of a closed pipe does not want more, but any other failure is news.
            if not isinstance(e, BrokenPipeError):
                CLI.report("cannot write the output")
            code = 1
        sys.exit(code)

def main(argv: Optional[Sequence[str]] = None) -> None:
    CLI.main(argv)
