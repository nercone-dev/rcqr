"""The command line tool, run as a process."""

import subprocess
import sys
from pathlib import Path
from typing import List, Tuple

from rcqr import RCQR1, QRSegment, Raster, RCQR1Palette

INSPECTED = (
    "Version:     1\n"
    "Layers:      read\n"
    "QR version:  2 (25x25)\n"
    "Correction:  M\n"
    "Mask:        0\n"
    "Restored:    0 of 625 modules\n"
    "Text:        https://nercone.dev/\n"
)

def rcqr(args: List[str], stdin: bytes = b"") -> Tuple[int, bytes, str]:
    result = subprocess.run([sys.executable, "-m", "rcqr"] + args, input=stdin,
                            stdout=subprocess.PIPE, stderr=subprocess.PIPE)
    return result.returncode, result.stdout, result.stderr.decode("utf-8").replace("\r\n", "\n")

def test_generate_svg_and_png(tmp_path: Path) -> None:
    code, out, err = rcqr(["generate", "https://nercone.dev/"])
    assert (code, err) == (0, "") and out.decode() == RCQR1.from_text("https://nercone.dev/").to_svg()
    assert rcqr(["g"], b"https://nercone.dev/\n")[1] == out
    path = tmp_path / "code.PNG"
    assert rcqr(["g", "text", "-o", str(path), "-m", "2", "-q", "5", "-e", "H", "--qr-version", "3"])[0] == 0
    raster = Raster.from_png(path.read_bytes())
    assert raster.width == (29 + 10) * 2
    assert rcqr(["read", str(path)])[:2] == (0, b"text\n")

def test_palettes() -> None:
    assert rcqr(["g", "a", "-p", "light"])[1].decode() == RCQR1.from_text("a", RCQR1Palette.LIGHT).to_svg()
    code, out, err = rcqr(["g", "a", "-p", "vivid"])
    assert code == 0 and b"#ff4f54" in out and err.startswith("rcqr: warning: ")
    custom = rcqr(["g", "--colors", "#ffffff", "181818", "D23337", "4b8f5c", "4c71ae", "--", "a"])
    assert custom == rcqr(["g", "a"])

def test_inspect(tmp_path: Path) -> None:
    path = tmp_path / "a.png"
    path.write_bytes(RCQR1.from_text("https://nercone.dev/", mask=0).to_raster().to_png())
    code, out, err = rcqr(["inspect", str(path), str(tmp_path / "missing"), str(path)])
    assert code == 1 and out.decode() == INSPECTED + "\n\n" + INSPECTED
    assert err == f"rcqr: {tmp_path / 'missing'}: cannot read the file\n"
    assert rcqr(["i"], path.read_bytes())[1].decode() == INSPECTED

def test_inspect_escapes_control_characters() -> None:
    png = RCQR1.from_text("a\x1b[31m\u009b").to_raster().to_png()
    assert rcqr(["inspect"], png)[1].endswith(b"Text:        a\\x1b[31m\\x9b\n")
    undecodable = RCQR1.from_segments([QRSegment.eci(26), QRSegment.byte(b"\xff")]).to_raster().to_png()
    code, out, _ = rcqr(["inspect"], undecodable)
    assert code == 0 and out.endswith(b"Text:        Invalid text (ff)\n")
    assert rcqr(["read"], undecodable)[0] == 1

def test_malformed_command_lines_exit_with_2() -> None:
    for args in ([], ["generate", "a", "--spec", "2"], ["generate", "a", "-e", "X"], ["generate", "a", "-m", "4"],
                 ["generate", "a", "-f", "png", "-m", "0"], ["generate", "a", "--qr-version", "41"], ["generate", "a", "-q", "-1"],
                 ["generate", "a", "-q", "1_0"], ["generate", "a", "-p", "x"], ["generate", "a", "--colors", "fff"],
                 ["generate", "a", "-p", "dark", "--colors", "ffffff", "181818", "d23337", "4b8f5c", "4c71ae"]):
        assert rcqr(args)[0] == 2, args

def test_failures_exit_with_1(tmp_path: Path) -> None:
    blank = Raster(50, 50, b"\xff" * 7500).to_png()
    for args, stdin, message in (
            (["g", "a" * 100, "--qr-version", "1"], b"", "rcqr: Data does not fit in the symbol\n"),
            (["g"], b"\xff", "rcqr: standard input is not UTF-8\n"),
            (["r"], b"no image", "rcqr: -: not a PNG image\n"),
            (["r"], blank, "rcqr: -: No symbol found\n"),
            (["g", "a", "-o", str(tmp_path)], b"", f"rcqr: {tmp_path}: cannot write the file\n")):
        assert rcqr(args, stdin) == (1, b"", message)
