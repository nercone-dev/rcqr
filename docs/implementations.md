# Implementations

RCQR has two implementations, Python and Rust. Both follow the specification ([spec/v1.md](../spec/v1.md)), produce the same symbols, and ship the same command line tool.

| Language | Sources | Library | Command |
|---|---|---|---|
| Python | `src` (`*.py`, `pyproject.toml` at the root) | `from rcqr import RCQR` | `rcqr` |
| Rust | `src` (`Cargo.toml` at the root) | `rcqr` crate | `cargo run --release --` |

Python needs no package besides its standard library. Rust uses `mibri` (parallel computation), `clap` (command line), `png` (images) and `encoding_rs` (Shift JIS), and needs Rust 1.98 or later.

The Rust implementation can also be used from C ([below](#c)), and is what the [applications for iOS and Android](applications.md) use.

## Versions

Each version of the specification is a file `spec/v<N>.md` and has its own types in both libraries: `RCQR1` and `RCQR1Palette` implement `spec/v1.md`. Version 1 is the only version so far.

`RCQR` and `RCQRPalette` are aliases of the latest version. Code that must keep one version's behaviour when a later version is released should name that version (`RCQR1`) instead of the alias.

Every version implements a common interface, `RCQRBase` (an abstract base class in Python, a trait in Rust): making a symbol from text, drawing it, and reading one. What it reads is an `RCQRReading`.

## Command line

```
rcqr generate [-s VERSION] [-f svg|png] [-o FILE] [-e L|M|Q|H] [--qr-version NUMBER]
              [-q MODULES] [-m PIXELS] [VERSION OPTIONS] [TEXT]
rcqr read     [-s VERSION] [--all] [FILE ...]
rcqr inspect  [-s VERSION] [--all] [FILE ...]
```

`g`, `r` and `i` are short for `generate`, `read` and `inspect`. `-s`/`--spec` selects the specification version; the default is the latest. Exit status: 0 on success, 1 if any operation failed, 2 for a malformed command line.

`generate` makes a symbol for TEXT. If TEXT is omitted or `-`, it is read from standard input as UTF-8, without its last line break. Options of every version:

- `-f`, `--format`: `svg` or `png` (default: `png` if the output file ends in `.png`, otherwise `svg`).
- `-o`, `--output`: the file to write (default: standard output). An existing file is replaced as a whole and keeps its owner, group and permissions; if writing fails, it stays as it was. If the program is ended from outside in that very moment, a file `.rcqr-NUMBER-NUMBER.tmp` can be left beside it. Access control lists and other names of the file (hard links) do not go over to the new one. In a folder without write permission, or if the new file could not get the owner, group and permissions of the old one, it is overwritten in place instead.
- `-e`, `--error-correction`: error correction level of the QR code (default `M`).
- `--qr-version`: QR code version, 1 to 40 (default: the smallest that fits).
- `-q`, `--quiet-zone`: width of the margin in modules (default 4).
- `-m`, `--module-size`: pixels per module of a PNG image (default 8). An SVG image has no size of its own, so there it is a malformed command line.

Options of version 1:

- `-p`, `--palette`: `dark` (default), `light` or `vivid`.
- `--colors FRONT BACKGROUND RED GREEN BLUE`: any other colors, as six hexadecimal digits each. It cannot be combined with `-p`.

If the colors do not have compatible contrast (section 4 of the specification), as with `vivid`, the symbol is made and a warning is printed to standard error.

`read` prints the text of the symbol in each PNG image, followed by a line break. `inspect` prints what it found:

```
Version:     1
Layers:      read
QR version:  2 (25x25)
Correction:  M
Mask:        6
Restored:    0 of 625 modules
Text:        https://nercone.dev/
```

- By default both commands stop after the first successful reading. With `--all`, `read` prints each text followed by a line break and `inspect` separates reports with a blank line. An image with no readable code still gives exit status 1. If a code contains unsupported text, `read --all` reports the error and continues with the other codes.
- Both read ordinary QR codes too; `inspect` then prints `Layers: not read`. A damaged RCQR whose layers could not be used is shown the same way. Under strongly uneven light, an ordinary QR code may be shown with `Layers: read`; its content is still right.
- `Restored` counts the modules whose own color said something else than the corrected symbol has there. It can be above 0 for an undamaged symbol with the palette `vivid`, whose brightest composite is nearer to the front than to the background.
- `inspect` prints control characters in the text as `\x1b`, and characters that change the direction or the lines of text as `\u202e`. `read` prints the text as it is; take care with symbols from untrusted sources on a terminal.
- If no FILE is given, or it is `-`, the image is read from standard input. Only PNG is supported; convert other formats first, or use the library. Files of more than 9 × 2^26 bytes (604 MB) are refused.

## Library

| Operation | Python | Rust |
|---|---|---|
| Make a symbol from text | `RCQR1.from_text(text)` | `RCQR1::from_text(text)` |
| … with options | `RCQR1.from_text(text, palette, error_correction, version, mask)` | `RCQR1::from_text_with(text, &RCQR1Options { .. })` |
| … from bytes | `RCQR1.from_bytes(data, ...)` | `RCQR1::from_bytes(data, &options)` |
| … from segments | `RCQR1.from_segments(segments, ...)` | `RCQR1::from_segments(segments, &options)` |
| … from a QR code | `RCQR1(code, palette)` | `RCQR1::new(code, palette)` |
| Draw as SVG | `to_svg(quiet_zone)` | `to_svg(quiet_zone)` |
| Draw as pixels | `to_raster(module_size, quiet_zone)` | `to_raster(module_size, quiet_zone)` |
| Colors of the modules | `colors()` | `colors()` |
| Read an image | `RCQR1.read(raster)` | `RCQR1::read(&raster)` |
| Read all codes in an image | `RCQR1.read_all(raster)` | `RCQR1::read_all(&raster)` |
| … looking less thoroughly | `read_in(raster, views)`, `read_all_in(raster, views)` | `read_in(&raster, &views)`, `read_all_in(&raster, &views)` |
| Follow symbols through images | `RCQRTracker(RCQR1)`, `update(raster)` | `RCQRTracker::<RCQR1>::default()`, `update(&raster)` |
| Read module colors | `RCQR1.read_colors(colors)` | `RCQR1::read_colors(&colors)` |
| What was read | `text`, `code`, `layered`, `restored`, `location` | `text()`, `code()`, `layered()`, `restored()`, `location()` |
| Image from pixels | `Raster(width, height, rgb)` | `Raster::new(width, height, rgb)` |
| … with other formats | | `Raster::from_pixels(width, height, stride, format, data)` |
| Part of an image | `raster.part(x, y, width, height)` | `raster.part(x, y, width, height)` |
| PNG | `Raster.from_png(data)`, `to_png()` | `Raster::from_png(data)`, `to_png()` |

An SVG image has one `path` for each layer and one for the front. In each, modules that share edges are merged into one shape; modules that only touch at a corner stay apart.

To read an image that is not PNG, decode it with any library and pass its pixels as 8-bit RGB. With Pillow, for example:

```python
image = Image.open("photo.jpg").convert("RGB")
reading = RCQR.read(Raster(image.width, image.height, image.tobytes()))
```

An application that finds symbols by itself can pass the color of each module to `read_colors`.

Python reports input it cannot use (images, colors, text, options) as `ValueError`; Rust returns `rcqr::Error`. The messages are the same, except for failures that only one implementation has. Wrong use of the API, such as a place outside the symbol or a value of the wrong type, raises Python's usual exceptions (`IndexError`, `TypeError`) and panics in Rust where its documentation says so.

The QR code implementation (`QRCode`, `QRSegment`, `QRLocator` in `helpers`) and the codecs it uses know nothing about RCQR and can be used on their own. `QRCode.decode` takes a confidence for each module, for readers with other sources of reliability information.

`read_all` returns a list in Python and a `Result<Vec<RCQR1Reading>, Error>` in Rust. The collection is empty if no symbol could be decoded. A symbol found more than once at the same place appears once. Copies at different places appear separately, even with identical contents. Results are grouped into rows from top to bottom and ordered from left to right within each row, in the coordinates of the input pixels.

`location.corners()` gives the four corners in pixels. On a bent surface these describe the outline. The local sampling positions used to decode the interior can differ from the projective map through those corners.

### Codes that are hard to see

Both first read what they find in the pixels as they are. Then they look at the image in other ways, for codes that are small, blurred, dark or unevenly lit: softened against noise, and sharpened and enlarged, each at several sizes. These are the views in `QRView.ALL` (`QRView::ALL`). `read` does so only if it has found nothing yet, and `read_all` always, as there may be more codes.

That takes several times as long as the pixels alone. Pass fewer views to save time, or none if all codes are large and sharp, as in images that a program has made:

```python
RCQR.read_all_in(raster, [])
```

### Following symbols

`RCQRTracker` is for images that come one after another, as from a camera. `update` gives the symbols in the next image, each with an `id` that stays the same for the same symbol. The whole image is only searched from time to time, and each known symbol is read where it is expected, which takes a fraction of the time of `read_all`. Each of these searches uses another view, so a code that is hard to see can take six of them to be found.

| Option | Default | |
|---|---:|---|
| `interval` | 5 | While symbols are in sight, the whole image is searched for others once in so many images |
| `patience` | 30 | A symbol that was missing in more images than this is forgotten, and a new one if it comes back |
| `margin` | 0.3 | How far around the expected place a symbol is looked for, in lengths of its side |
| `burst` | 8 | While no symbol is in sight, so many images are added up, in which symbols are found that are too dark in each of them. 0 and 1 stand for none |

In Python these are arguments of `RCQRTracker`, and in Rust fields of `RCQRTrackerOptions` for `RCQRTracker::new`. `forget()` starts anew. The C interface has `rcqr_tracker_new`, `rcqr_tracker_update` and `rcqr_readings_id`.

In Rust, a `Raster` from `from_pixels` or `part` borrows its pixels and copies nothing. One that is stored has the type `Raster<'static>`, as `Raster::new`, `Raster::from_png` and `into_owned()` give it.

### The device that computes (Rust)

The Rust implementation computes with [Mibri](https://github.com/nercone-dev/mibri), on one thread of the processor. That is the fastest device for images of any size that was measured ([.docs/design.md](../.docs/design.md#computing-with-mibri)). To use a GPU all the same, set the environment variable `MIBRI_BACKEND` to `metal`, `vulkan`, `cuda` or `hip`, or choose a device before anything else is done with the library. The program needs the crate `mibri`, too, in the major version that `rcqr` uses (3):

```rust
use mibri::BackendKind;
use rcqr::helpers::Processor;

Processor::open(BackendKind::Metal)?.share().ok();
```

`Processor::options` has the options for a device of your own, such as one with more threads where only the time for a single image counts. Threads of your program that share a device take turns with it. The features `metal`, `vulkan`, `cuda` and `hip` bring the backends for GPUs, and are on by default; none needs anything installed to build. Leave them out with `default-features = false`.

The device stays the same until the program ends, also if it is a GPU that is lost. If the device fails or has too little memory, functions return `Error::Device` or `Error::OutOfMemory`, and `Error::Backend` if `MIBRI_BACKEND` has another value. A GPU that computes only with `f32`, as Apple's do, can give another result than the processor for an image that can barely be read.

The kernels are compiled as a part of the crate. In a build without optimization they are slow, so programs that use the library should optimize it in debug builds, too:

```toml
[profile.dev.package.rcqr]
opt-level = 2
```

### Text and character sets

- `from_text` stores the whole text in one segment, in the most compact of the numeric, alphanumeric and byte modes. It does not use Kanji mode or split the text; build segments with `QRSegment` for that.
- Text beyond ASCII is stored as UTF-8 and announced with ECI 26, as the default character set of ISO/IEC 18004 is ISO 8859-1.
- When reading, bytes without an ECI are taken as UTF-8 if they are valid UTF-8, and as ISO 8859-1 otherwise. Many generators store UTF-8 without an ECI.
- ECI 1, 3 (ISO 8859-1), 20 (Shift JIS), 26 (UTF-8) and 27 (ASCII) are supported. For any other, `text` fails and `code` still has the bytes.
- FNC1 and Structured Append are read and available in `code.segments`. A symbol of a Structured Append sequence is read by itself.

### Limits of image reading

- `read` returns one symbol in detection order. Use `read_all` for the whole image. The search limits how many finder patterns it combines per pass, so crowded images or many false patterns may hide some symbols.
- Two of the three finder patterns have to be visible. The third may be covered, even entirely, but the timing patterns beside it may not.
- Modules should be at least 2 pixels large in pictures of a camera, and 1.5 in images that were shrunk by averaging. In measurements, all symbols of that size were read, except for 10% of those with the palette Light in pictures. With 1.7 and 1.2 pixels it was most of them, except with Light, and hardly any with less. The smaller the modules, the less certain it is that the layers can be read; the front alone is then read.
- Blur may reach over half a module (as a standard deviation), and noise may be half as strong as the difference between dark and light if modules are large. Dark codes on a bright background with layers (Light) need more light and sharper pictures than the others.
- The reader handles rotation, mirroring and perspective. For curved packaging or folds it can also follow local changes in row and column spacing. This recovery needs all three finder patterns, and the lower right alignment pattern for QR versions above 1. A fold can still hide too much of the code, or compress modules below the resolution of the image.
- The colors are measured once for the whole symbol. If the color of the light changes strongly across it, the layers may not be usable, and the front alone is read.
- `Raster.from_png` refuses images of more than 2^26 pixels before decompressing them. The limit can be changed (`max_pixels`, `from_png_within`).
- The time grows with the number of pixels, and with the number of patterns that look like a symbol but cannot be read. Python takes 3 to 10 seconds per megapixel for most images, and up to a minute for the worst images made to be slow that were found, files of a few KB. With `read_all_in(raster, [])`, which leaves out what is hard to see, it is a fraction of a second to 3 seconds per megapixel. It needs about 50 bytes of memory per pixel. Decompressing a large PNG image can take it even longer: one of half a megabyte with 64 megapixels of 16 bits kept it busy for more than three minutes. Rust takes less than a tenth of a second for an image of a camera, about half a second for 12 megapixels, and up to about three seconds for 64 megapixels. It needs up to 28 bytes of memory per pixel. Scale large images down first; 4 pixels per module are enough. Applications that read untrusted images should lower the limit on pixels and set a time limit.

## C

`crates/rcqr-ffi` is a C interface to the Rust implementation, for programs in C and languages that can call it. [`include/rcqr.h`](../crates/rcqr-ffi/include/rcqr.h) describes every function, and [`tests/ffi.c`](../crates/rcqr-ffi/tests/ffi.c) uses each of them.

`rcqr_read_all` accepts the same pixels as `rcqr_read`. Iterate with `for (size_t i = 0; i < rcqr_readings_count(list); i++)` and `rcqr_readings_get(list, i)`. The list owns these readings. Release it once with `rcqr_readings_free(list)` after use, including when it is empty. A tracker (`rcqr_tracker_new`, `rcqr_tracker_update`, `rcqr_tracker_free`) gives such lists for images that come one after another.

```
cargo build --release -p rcqr-ffi
cc -Icrates/rcqr-ffi/include program.c target/release/librcqr_ffi.a -lm -lpthread -ldl
```

On Apple's systems, the last three can be left out.

## Changes in the Rust library since 0.2

- Rust 1.98 or later is needed.
- These return a `Result` now: `colors`, `Raster::to_luma`, `QRCode::penalty`, `QRLocator::{new, from_luma, locate}` and the items of its iterators, `RCQR1References::with_noise` and `RCQR1::reconcile`.
- `Error` has new variants, and further ones can come (`#[non_exhaustive]`).
- `RCQRBase::colors` and the new `RCQRReading::location` have to be implemented accordingly. `RCQRBase::{read_in, read_all_in}` can be, and otherwise read as `read` and `read_all` do.
- `QRCode::correct` became `correct_all`, for all blocks at once.
- `QRCode::mask_bit`, `QRLocator::{dark, module_of}`, `ReedSolomon::{divide, evaluate, syndromes, berlekamp_massey}` and `RCQR1References::costs` are gone: kernels or private functions do their work.

## Differences between the implementations

- Rust has a separate `RCQR1Options`; Python has keyword arguments.
- Rust holds modules in a `Grid`, indexed by `(row, column)`; Python in nested sequences.
- The PNG files have the same pixels, but not the same bytes.
- Rust functions that compute return a `Result` where Python has nothing to report, as `colors` and `to_luma`: the device can fail.
- `Raster::from_pixels`, for pixels with opacity, blue first or with bytes between rows, is in Rust only.
- Python's argparse accepts abbreviated long options (`--pal`), a repeated option (the last one counts) and a TEXT such as `-5`; Rust refuses them. Put `--` before a TEXT that starts with `-`. An argument that is not UTF-8 gives exit status 1 in Python and 2 in Rust.
- Without an open standard input or output (`<&-`, `>&-`), Python reports it. In Rust the first is empty, and what is written to the second is lost, as its standard library puts `/dev/null` in their place.
- Both refuse PNG images that violate the format, but not in every case the same ones. Pixels whose number the palette does not have are black in Rust, for example, and refused by Python. Valid images give the same pixels, except that Rust ignores the transparent color of a grayscale image of less than 8 bits if its unused bits are set.

## Tests

Shared test vectors live in `testdata/` (section 9 of the specification). They were produced with the `qrcode` Python package and array flips in NumPy, not with any RCQR implementation.

```
uv run --with pytest pytest tests     # Python: tests/test_*.py
cargo test                            # Rust: tests/*.rs
MIBRI_BACKEND=metal cargo test        # The same on a GPU
```
