"""The command line tool, run as a process."""

import os
import subprocess
import sys
from pathlib import Path
from typing import List, Tuple

import pytest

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

def test_inspect_escapes_characters_that_change_the_layout() -> None:
    png = RCQR1.from_text("a\u202eb\u2028c\u2066").to_raster().to_png()
    assert rcqr(["inspect"], png)[1].endswith(b"Text:        a\\u202eb\\u2028c\\u2066\n")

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

def test_too_long_input_is_refused() -> None:
    assert rcqr(["g", "-e", "L"], b"1" * 7089 + b"\r\n")[0] == 0
    for text in (b"1" * 7090, b"\0" * 1000000):
        assert rcqr(["g", "-e", "L"], text) == (1, b"", "rcqr: Data does not fit in the symbol\n")

def test_files_are_replaced_as_a_whole(tmp_path: Path) -> None:
    path = tmp_path / "a.svg"
    for text in ("first", "second"):
        assert rcqr(["g", text, "-o", str(path)])[0] == 0
        assert path.read_text() == RCQR1.from_text(text).to_svg()
        assert os.listdir(tmp_path) == ["a.svg"]

@pytest.mark.skipif(os.name != "posix", reason="needs POSIX permissions, links and limits")
def test_replaced_files_keep_what_they_are(tmp_path: Path) -> None:
    path, link = tmp_path / "a.svg", tmp_path / "b.svg"
    path.write_text("old")
    path.chmod(0o640)
    link.symlink_to(path)
    assert rcqr(["g", "a", "-o", str(link)])[0] == 0
    assert link.is_symlink() and path.read_text() == RCQR1.from_text("a").to_svg()
    assert path.stat().st_mode & 0o777 == 0o640
    # New files get another group than this one in some folders, and members of that could read them.
    for group in os.getgroups():
        try:
            os.chown(path, -1, group)
        except OSError:
            continue
        assert rcqr(["g", "a", "-o", str(path)])[0] == 0
        assert (path.stat().st_gid, path.stat().st_mode & 0o777) == (group, 0o640)
    # Files are limited to one block of 512 or 1024 bytes, so that writing fails in the middle.
    command = f'trap "" XFSZ; ulimit -f 1; exec "{sys.executable}" -m rcqr g "$1" -o "$2"'
    before = path.read_text()
    result = subprocess.run(["sh", "-c", command, "sh", "b" * 500, str(path)], stderr=subprocess.PIPE)
    assert (result.returncode, result.stderr.decode()) == (1, f"rcqr: {path}: cannot write the file\n")
    assert path.read_text() == before and sorted(os.listdir(tmp_path)) == ["a.svg", "b.svg"]

def test_folders_that_do_not_exist_are_no_files(tmp_path: Path) -> None:
    assert rcqr(["g", "a", "-o", str(tmp_path / "new") + os.sep])[0] == 1
    assert os.listdir(tmp_path) == []

@pytest.mark.skipif(os.name != "posix", reason="needs a POSIX shell")
def test_messages_stay_out_of_the_image() -> None:
    result = subprocess.run(["sh", "-c", f'exec "{sys.executable}" -m rcqr g a -p vivid 2>&-'], stdout=subprocess.PIPE)
    assert result.returncode == 0 and result.stdout.decode() == RCQR1.from_text("a", RCQR1Palette.VIVID).to_svg()

@pytest.mark.skipif(os.name != "posix", reason="needs POSIX pipes")
def test_unread_messages_change_nothing(tmp_path: Path) -> None:
    path = tmp_path / "a.svg"
    for args, expected in ((["g", "a", "-p", "vivid", "-o", str(path)], 0), (["r", "missing"], 1), (["--help"], 0),
                           (["bogus"], 2), (["g", "a", "-o", ""], 2)):
        # Without buffers, each write fails at once, and otherwise some only at exit.
        for options in ([], ["-u"]):
            reader, writer = os.pipe()
            os.close(reader)
            try:
                result = subprocess.run([sys.executable, *options, "-m", "rcqr"] + args, stdout=writer, stderr=writer)
            finally:
                os.close(writer)
            assert result.returncode == expected, (options, args)
    assert path.read_text() == RCQR1.from_text("a", RCQR1Palette.VIVID).to_svg()

def test_new_files_are_made_where_the_name_says(tmp_path: Path) -> None:
    for name in ("new/.", "missing/../a.svg"):
        assert rcqr(["g", "a", "-o", f"{tmp_path}/{name}"])[0] == 1
    assert rcqr(["g", "a", "-o", ""])[0] == 2
    assert os.listdir(tmp_path) == []

def test_messages_escape_names() -> None:
    assert rcqr(["r", "no\x1b[31m\nfile"]) == (1, b"", "rcqr: no\\x1b[31m\\x0afile: cannot read the file\n")

def test_all_symbols_in_one_file() -> None:
    image = RCQR1.from_text("again").to_raster(4, 4)
    pair = Raster(image.width, 2 * image.height, image.data * 2).to_png()
    assert rcqr(["read"], pair)[:2] == (0, b"again\n")
    assert rcqr(["read", "--all"], pair)[:2] == (0, b"again\nagain\n")
    assert rcqr(["inspect", "--all"], pair)[1].count(b"Text:        again") == 2
