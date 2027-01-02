//! The command line tool, run as a process.

use std::io::Write;
use std::path::PathBuf;
use std::process::{Command, Output, Stdio};

use rcqr::{QRSegment, RCQR1, RCQR1Options, RCQR1Palette, Raster};

fn rcqr(args: &[&str], stdin: &[u8]) -> Output {
    let mut child = Command::new(env!("CARGO_BIN_EXE_rcqr")).args(args).stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::piped()).spawn().unwrap();
    // A process that fails early may not read its input.
    let _ = child.stdin.take().unwrap().write_all(stdin);
    child.wait_with_output().unwrap()
}

fn text(bytes: &[u8]) -> String {
    String::from_utf8(bytes.to_vec()).unwrap()
}

fn png(text: &str, mask: Option<u8>) -> Vec<u8> {
    let options = RCQR1Options { mask, ..RCQR1Options::default() };
    let symbol = RCQR1::from_text_with(text, &options).unwrap();
    symbol.to_raster(8, 4).unwrap().to_png().unwrap()
}

fn file(name: &str) -> PathBuf {
    PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(name)
}

const INSPECTED: &str = "Version:     1\n\
    Layers:      read\n\
    QR version:  2 (25x25)\n\
    Correction:  M\n\
    Mask:        0\n\
    Restored:    0 of 625 modules\n\
    Text:        https://nercone.dev/\n";

#[test]
fn generate_svg_and_png() {
    let symbol = RCQR1::from_text("https://nercone.dev/").unwrap();
    let output = rcqr(&["generate", "https://nercone.dev/"], b"");
    assert_eq!(output.status.code(), Some(0));
    assert_eq!(text(&output.stdout), symbol.to_svg(4));
    assert_eq!(rcqr(&["g"], b"https://nercone.dev/\n").stdout, output.stdout);
    let path = file("generate.PNG");
    let path = path.to_str().unwrap();
    let args = ["g", "text", "-o", path, "-m", "2", "-q", "5", "-e", "H", "--qr-version", "3"];
    assert_eq!(rcqr(&args, b"").status.code(), Some(0));
    let raster = Raster::from_png(&std::fs::read(path).unwrap()).unwrap();
    assert_eq!(raster.width(), (29 + 10) * 2);
    assert_eq!(rcqr(&["read", path], b"").stdout, b"text\n");
}

#[test]
fn palettes() {
    let options = RCQR1Options { palette: RCQR1Palette::LIGHT, ..RCQR1Options::default() };
    let light = RCQR1::from_text_with("a", &options).unwrap().to_svg(4);
    assert_eq!(text(&rcqr(&["g", "a", "-p", "light"], b"").stdout), light);
    let vivid = rcqr(&["g", "a", "-p", "vivid"], b"");
    assert_eq!(vivid.status.code(), Some(0));
    assert!(text(&vivid.stdout).contains("#ff4f54"));
    assert!(text(&vivid.stderr).starts_with("rcqr: warning: "));
    let args = ["g", "--colors", "#ffffff", "181818", "D23337", "4b8f5c", "4c71ae", "--", "a"];
    assert_eq!(rcqr(&args, b"").stdout, rcqr(&["g", "a"], b"").stdout);
}

#[test]
fn inspect() {
    let path = file("inspect.png");
    std::fs::write(&path, png("https://nercone.dev/", Some(0))).unwrap();
    let path = path.to_str().unwrap();
    let output = rcqr(&["inspect", path, "missing.png", path], b"");
    assert_eq!(output.status.code(), Some(1));
    assert_eq!(text(&output.stdout), format!("{INSPECTED}\n\n{INSPECTED}"));
    assert_eq!(text(&output.stderr), "rcqr: missing.png: cannot read the file\n");
    let stdin = std::fs::read(path).unwrap();
    assert_eq!(text(&rcqr(&["i"], &stdin).stdout), INSPECTED);
}

#[test]
fn inspect_escapes_control_characters() {
    let output = rcqr(&["inspect"], &png("a\x1b[31m\u{9b}", None));
    assert!(text(&output.stdout).ends_with("Text:        a\\x1b[31m\\x9b\n"));
    let segments = [QRSegment::eci(26).unwrap(), QRSegment::byte([0xFF])];
    let symbol = RCQR1::from_segments(&segments, &RCQR1Options::default()).unwrap();
    let undecodable = symbol.to_raster(8, 4).unwrap().to_png().unwrap();
    let output = rcqr(&["inspect"], &undecodable);
    assert_eq!(output.status.code(), Some(0));
    assert!(text(&output.stdout).ends_with("Text:        Invalid text (ff)\n"));
    assert_eq!(rcqr(&["read"], &undecodable).status.code(), Some(1));
}

#[test]
fn inspect_escapes_characters_that_change_the_layout() {
    let output = rcqr(&["inspect"], &png("a\u{202e}b\u{2028}c\u{2066}", None));
    assert!(text(&output.stdout).ends_with("Text:        a\\u202eb\\u2028c\\u2066\n"));
}

#[test]
fn too_long_input_is_refused() {
    let digits = [&[b'1'; 7089][..], b"\r\n"].concat();
    assert_eq!(rcqr(&["g", "-e", "L"], &digits).status.code(), Some(0));
    for input in [vec![b'1'; 7090], vec![0; 1_000_000]] {
        let output = rcqr(&["g", "-e", "L"], &input);
        assert_eq!(output.status.code(), Some(1));
        assert_eq!(text(&output.stderr), "rcqr: Data does not fit in the symbol\n");
    }
}

#[test]
fn files_are_replaced_as_a_whole() {
    let folder = file("replaced");
    let _ = std::fs::remove_dir_all(&folder);
    std::fs::create_dir(&folder).unwrap();
    let path = folder.join("a.svg");
    for content in ["first", "second"] {
        let output = rcqr(&["g", content, "-o", path.to_str().unwrap()], b"");
        assert_eq!(output.status.code(), Some(0));
        let expected = RCQR1::from_text(content).unwrap().to_svg(4);
        assert_eq!(std::fs::read_to_string(&path).unwrap(), expected);
        assert_eq!(std::fs::read_dir(&folder).unwrap().count(), 1);
    }
}

#[cfg(unix)]
#[test]
fn replaced_files_keep_what_they_are() {
    use std::os::unix::fs::{MetadataExt, PermissionsExt, symlink};
    let folder = file("kept");
    let _ = std::fs::remove_dir_all(&folder);
    std::fs::create_dir(&folder).unwrap();
    let (path, link) = (folder.join("a.svg"), folder.join("b.svg"));
    std::fs::write(&path, "old").unwrap();
    std::fs::set_permissions(&path, PermissionsExt::from_mode(0o640)).unwrap();
    symlink(&path, &link).unwrap();
    let output = rcqr(&["g", "a", "-o", link.to_str().unwrap()], b"");
    assert_eq!(output.status.code(), Some(0));
    assert!(link.is_symlink());
    let before = std::fs::read_to_string(&path).unwrap();
    assert_eq!(before, RCQR1::from_text("a").unwrap().to_svg(4));
    let mode = std::fs::metadata(&path).unwrap().permissions().mode();
    assert_eq!(mode & 0o777, 0o640);
    // New files get another group than this one in some folders, and members of that could read them.
    let groups = Command::new("id").arg("-G").output().unwrap();
    for group in text(&groups.stdout).split_whitespace() {
        let group = group.parse().unwrap();
        // A volume that ignores ownership reports success, but the group stays what it was.
        let changed = std::os::unix::fs::chown(&path, None, Some(group)).is_ok();
        if changed && std::fs::metadata(&path).unwrap().gid() == group {
            let output = rcqr(&["g", "a", "-o", path.to_str().unwrap()], b"");
            assert_eq!(output.status.code(), Some(0));
            let new = std::fs::metadata(&path).unwrap();
            assert_eq!((new.gid(), new.mode() & 0o777), (group, 0o640));
        }
    }
    // Files are limited to one block of 512 or 1024 bytes, so that writing fails in the middle.
    let output = Command::new("sh")
        .args(["-c", r#"trap "" XFSZ; ulimit -f 1; exec "$0" g "$1" -o "$2""#])
        .args([env!("CARGO_BIN_EXE_rcqr"), &"b".repeat(500)])
        .arg(&path)
        .output()
        .unwrap();
    assert_eq!(output.status.code(), Some(1));
    assert!(text(&output.stderr).ends_with(": cannot write the file\n"));
    assert_eq!(std::fs::read_to_string(&path).unwrap(), before);
    assert_eq!(std::fs::read_dir(&folder).unwrap().count(), 2);
}

#[test]
fn malformed_command_lines_exit_with_2() {
    for args in [
        &[][..],
        &["generate", "a", "--spec", "2"],
        &["generate", "a", "-e", "X"],
        &["generate", "a", "-m", "4"],
        &["generate", "a", "-f", "png", "-m", "0"],
        &["generate", "a", "--qr-version", "41"],
        &["generate", "a", "-q", "-1"],
        &["generate", "a", "-q", "1_0"],
        &["generate", "a", "-p", "x"],
        &["generate", "a", "--colors", "fff"],
        &["generate", "a", "-p", "dark", "--colors", "ffffff", "181818", "d23337", "4b8f5c", "4c71ae"],
    ] {
        assert_eq!(rcqr(args, b"").status.code(), Some(2), "{args:?}");
    }
}

#[test]
fn failures_exit_with_1() {
    let blank = Raster::new(50, 50, vec![255; 7500]).unwrap().to_png().unwrap();
    let long = "a".repeat(100);
    let cases: [(&[&str], &[u8], &str); 4] = [
        (&["g", &long, "--qr-version", "1"], b"", "rcqr: Data does not fit in the symbol\n"),
        (&["g"], b"\xff", "rcqr: standard input is not UTF-8\n"),
        (&["r"], b"no image", "rcqr: -: not a PNG image\n"),
        (&["r"], &blank, "rcqr: -: No symbol found\n"),
    ];
    for (args, stdin, message) in cases {
        let output = rcqr(args, stdin);
        assert_eq!(output.status.code(), Some(1), "{args:?}");
        assert!(output.stdout.is_empty());
        assert_eq!(text(&output.stderr), message);
    }
}

#[test]
fn unread_messages_change_nothing() {
    let path = file("unread.svg");
    let _ = std::fs::remove_file(&path);
    for (args, expected) in
        [(&["g", "a", "-p", "vivid", "-o", path.to_str().unwrap()][..], 0), (&["r", "missing"], 1), (&["bogus"], 2), (&["g", "a", "-o", ""], 2)]
    {
        let (reader, writer) = std::io::pipe().unwrap();
        drop(reader);
        let status = Command::new(env!("CARGO_BIN_EXE_rcqr")).args(args).stdin(Stdio::null()).stderr(writer).status().unwrap();
        assert_eq!(status.code(), Some(expected), "{args:?}");
    }
    let options = RCQR1Options { palette: RCQR1Palette::VIVID, ..RCQR1Options::default() };
    assert_eq!(std::fs::read_to_string(&path).unwrap(), RCQR1::from_text_with("a", &options).unwrap().to_svg(4));
}

#[test]
fn new_files_are_made_where_the_name_says() {
    let folder = file("names");
    let _ = std::fs::remove_dir_all(&folder);
    std::fs::create_dir(&folder).unwrap();
    for (name, expected) in [("new/.", 1), ("missing/../a.svg", 1)] {
        let path = format!("{}/{name}", folder.display());
        assert_eq!(rcqr(&["g", "a", "-o", &path], b"").status.code(), Some(expected), "{name}");
    }
    assert_eq!(rcqr(&["g", "a", "-o", ""], b"").status.code(), Some(2));
    assert_eq!(std::fs::read_dir(&folder).unwrap().count(), 0);
}

#[test]
fn messages_escape_names() {
    let output = rcqr(&["r", "no\x1b[31m\nfile"], b"");
    assert_eq!(text(&output.stderr), "rcqr: no\\x1b[31m\\x0afile: cannot read the file\n");
}

#[test]
fn all_symbols_in_one_file() {
    let image = RCQR1::from_text("again").unwrap().to_raster(4, 4).unwrap();
    let pair = Raster::new(image.width(), 2 * image.height(), image.data().repeat(2)).unwrap().to_png().unwrap();
    assert_eq!(rcqr(&["read"], &pair).stdout, b"again\n");
    assert_eq!(rcqr(&["read", "--all"], &pair).stdout, b"again\nagain\n");
    assert_eq!(text(&rcqr(&["inspect", "--all"], &pair).stdout).matches("Text:        again").count(), 2);
}
