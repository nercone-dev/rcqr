# Design notes

Decisions about the format and the implementations, with the reasons and the alternatives that were not taken.

## Format

### Opacity and order are fixed

The reader derives the four mixed colors from the three primaries and the background (spec/v1.md section 5). That only works if it knows the opacity and the order of the layers. They could have been free, with the reader estimating them, but the three finder corners show single layers only, so there would be nothing certain to estimate them from.

### Contrast is measured as gamma-encoded luma, at most 1/3

The first example of an RCQR (now the palette Vivid) was read by Apple's Vision framework, but not by ZXing-C++ or OpenCV. The composite of all three layers has a luma of 143, while the middle between its background and its front is 139.5, so readers that split there see dark modules where there are none.

Scaling the layers down in steps showed that the largest ratio `t` in gamma-encoded luma predicts whether a reader works, for light and dark backgrounds alike. The ratio in linear light, which print quality standards use, does not: 0.28 failed on a dark background while 0.58 worked on a light one. Software readers work on gamma-encoded pixels.

| Level (dark background) | Largest `t` | ZXing-C++ | OpenCV | jsQR | Smallest distance between composites |
|---:|---:|---:|---:|---:|---:|
| 100 (Vivid) | 0.518 | 18/36 | 12/36 | 27/36 | 30.6 |
| 90 | 0.442 | 33/36 | 26/36 | 34/36 | 30.0 |
| 80 | 0.364 | 36/36 | 29/36 | 36/36 | 26.3 |
| 75 (Dark) | 0.325 | 36/36 | 30/36 | 36/36 | 23.8 |
| 60 | 0.211 | 36/36 | 36/36 | 36/36 | 16.5 |

Lower contrast of the layers helps ordinary readers and hurts RCQR readers, which have to tell the composites apart. 1/3 is where ZXing-C++ and jsQR read everything with some margin.

### No composite may exceed 2/3

At first any `t` below 1 was allowed. A reader has to drop calibration modules that damage has turned into the front, and with a composite close to the front it cannot tell the two apart: of random palettes, some with `t` above 1/2 were not read even without damage. With the limit of 2/3, the reader drops what is within 1/6 of the way from the front, and all of 390 random palettes were read.

### The default colors

The palettes follow the author's design system, where each color has levels from 0 (black) over 100 (the base color) to 200 (white), mixed in OKLab. All three layers have the same level, and only the level differs between palettes. Level 75 is the design system's "normal" brightness. Level 110 is the first in steps of 5 whose `t` is below 1/3 on white.

Colors chosen only for the largest distance between composites reach a distance of 40 at the same contrast, but the red becomes pink and the green turquoise. The names of the layers would no longer describe them.

### At least four dark and four light calibration modules

One of each would be enough in theory, but a single damaged module would then make the colors unmeasurable. Version 2 and up always have 4 dark and 6 light ones because of the alignment pattern, so 4 is the largest number that restricts only version 1.

### No version marker

The symbol does not say that it is an RCQR, or which version. Any marker would take data capacity or change the QR code, and a reader can tell from the calibration modules whether there are layers.

## Reading

### Groups are decided as a whole

Voting (each module's own value, plus one vote per light partner) was the first idea. It fails when damage looks like a valid color: a spot in the background color claims that three other modules are light. Comparing whole combinations of values also uses the fact that a front or a composite in one place has to fit the others.

### The cap on the distance follows the noise

With the cap at the distance of the two closest references, every wrong module costs the same, which suits clean images with spots. In a noisy photograph it is harmful: the front is still clearly different from the rest, but counts no more than the faint difference between two composites, and reconciliation made things worse than the front alone (0 wrong modules became 49 in one test image). The cap is therefore at least 16 times the median of the squared distances of all modules to their nearest reference.

The median matters: with the 80th percentile, foreign spots over more than 20% of the area counted as noise, and the rate of symbols read fell from 100% to 1% between 18% and 24% of the area.

### Generalized minimum distance decoding

A module that reconciliation is unsure of is worth more as an erasure than as an error. There is no threshold for "unsure" that suits every symbol, so each block is tried with 0, 2, 4, ... of its least certain codewords erased, and the result that changes the least certainty is used. This is Forney's generalized minimum distance decoding.

With as many erasures as check symbols, any block decodes to something. Two check symbols are therefore always kept (`ERASURE_RESERVE`), or more where ISO/IEC 18004 reserves more. In the 1,800 damaged symbols of the measurements, none was read with wrong content; in an audit with 15 to 45% of the area damaged, far beyond the capacity, it was 3 of 2.84 million.

### Finding the symbol

- A pixel counts as dark from `t = 0.6`, not 0.5, as composites may lie at the middle. 0.75 and 0.45 are tried afterwards.
- Version 1 has no alignment pattern, and the fourth corner guessed from three finder patterns is wrong under perspective. It is then moved to where the modules are most uniform, which needs no pattern and also serves symbols whose alignment pattern is damaged.
- One finder pattern may be missing. In a drawing that places a symbol behind a figure, a covered corner is common, and requiring all three read none of 420 test symbols with one covered. Two finder patterns and the timing pattern between them (or, on the diagonal, the two beside the missing one) leave few places for the third. It is searched for there by comparing all of its modules, and where it should be is kept as a candidate too: a corner covered in the color of the front looks like a finder pattern in the wrong place. These symbols are only tried after all with three finder patterns, at every threshold, so they cost nothing where those are read.
- Edges are placed between pixels, by where the interpolated brightness passes the threshold. With whole pixels, modules of 1.6 pixels are 1 or 2 pixels wide, and neither the proportions of a finder pattern nor its center can be told. Enlarging the image would do the same, but costs its square in time and memory.
- When a place cannot be read, its corners are moved to where the modules with known values, and the quiet zone, contrast the most, and it is tried again. It is not done at first because it makes modules below 1.5 pixels slightly worse (26 instead of 30 of 40 read at 1.2 pixels), while it helps where a finder pattern is covered under perspective (58 instead of 51 of 60). Modules that do not look as they should are left out, as the search would be drawn to the edges of whatever covers them.
- Different thresholds, and two finder patterns instead of three, often lead to the same place again. Places whose corners all lie within a tenth of a module of an earlier one are skipped; with a quarter, two of 80 symbols with modules of 1.6 pixels were lost.
- An image full of false finder patterns must not take excessive time. A finder pattern is found by its proportions along two lines, which noise often has too, so all of its modules are compared before anything that takes long. A missing finder pattern is only searched for when its turn comes, for at most 10 pairs, and no symbol larger than 200 modules is assumed: the search area grows with the square of the size, and two finder patterns 6,400 modules apart in a file of 2 KB kept Rust busy for 17 seconds. Candidates are looked up by cells of 32 pixels while scanning (comparing with all of them made the time grow with the square of the number of pixels), up to 36 of the most frequently crossed candidates are combined, and at most 36 triples are tried per threshold and polarity. Each successful reading takes its finder patterns out of the remaining search. This lets later passes consider smaller symbols and avoids counting alternate thresholds or mirror images twice.
- Perspective changes the scale along the line between two finder centers. On a projected line, scale varies as the inverse square of the denominator. The geometric mean of the two measured pitches gives the average pitch over the line, and the square root of their ratio gives the relative denominator at the other finder. Together the two axes predict the fourth corner. Measuring the centers again in module coordinates corrects the bias of taking midpoints in the image.
- A bag can bend between corners. After projective sampling fails, a bilinear map anchors the grid at three finder centers and the bottom right alignment pattern where present. In strips five modules wide, dynamic programming finds a sequence of strong brightness changes near the expected boundaries. It favors even spacing and uses the alternating brightness on the timing pattern to resolve whole-module offsets. Each strip guides the next, and interpolation between strips gives the sampling position of each module. The same color, format and error correction checks still apply. The reader limits unsuccessful local fits to six per image.
- The distance of two finder patterns has to be 9 modules, not the 14 of version 1: the module size is measured along the axes of the image, which makes it look larger by a factor of 1.41 at 45 degrees.

### Modules of less than two pixels

Each pixel then shows several modules, and the color at the center of a module is that of a mixture. The colors are found that explain the pixels best: every pixel is the mean of the modules it covers, and a few rounds of simultaneous iterative reconstruction (SIRT) solve that for the modules. At 1.3 pixels per module, this reads 60 of 60 symbols instead of 38.

- From 2 pixels on it made no difference, and more than 6 rounds did not either.
- Some programs shrink images by the mean of light rather than of sRGB values. Solving in linear light as well, and taking the result that explains the pixels better, read no more symbols, so it was left out.

### Both copies of the format information are tried

Damage can turn one copy of the format information into that of another format. Taking the first one that can be read made 151 of 400 symbols unreadable whose other copy was intact. All that the copies can mean are tried, the one with the least damage first. The order matters: a block of level Q is also a valid block of level M where the generator polynomial of M divides that of Q, so a wrong format can give the right text with the wrong level.

### A symbol without segments needs its padding

A block of zeros is valid in a Reed-Solomon code, so a checkerboard with finder patterns read as an empty text. A symbol without segments is therefore only accepted if the rest of its capacity is filled with the padding codewords that ISO/IEC 18004 prescribes.

## Command line

- An output file is written under another name in the same folder and then renamed, so that a full disk does not destroy the file that was there. Devices and pipes are written directly, and so is a file in a folder that takes no new ones. The new file gets the permissions of the old one before its content.
- Input is read only as far as needed to refuse it: the signature first, then no more than the largest image within the limit on pixels can take. Metadata of PNG images (text, color profiles) is skipped without decompressing it, as 500 KB of it can stand for 500 MB.

## Drawing

### Modules that share edges become one shape in SVG

The path of a layer used to have one rectangle per horizontal run of modules. In a vector editor, a layer then falls apart into strips. Each layer is now drawn along the outlines of its shapes, which also took `docs/example.svg` from 8,924 to 5,030 bytes.

- Modules that only touch at a corner stay separate shapes. They share no edge, so a vector editor that unites the rectangles leaves them apart too.
- Outlines of holes run the other way around than those of shapes, so the image does not depend on the fill rule.
- A layer stays a single `path`. One element per shape would look the same, as shapes of a layer do not overlap, but would repeat the color and opacity each time.
- Layers are not merged with each other. That would need one shape per composite color, and the file would no longer show the layers of the specification.

## Computing with Mibri

The Rust implementation does what treats many pixels, modules, candidates or blocks alike in kernels of [Mibri](https://github.com/nercone-dev/mibri) 2 (`src/kernels`). `Processor` holds the device.

### What runs in kernels

| Kernels | Work |
|---|---|
| `LumaKernels` | Brightness of pixels in the order in which they came (`Luma` of Mibri) |
| `QRLocatorKernels` | Limits between dark and light, runs of dark and light pixels (with `RunLength` of Mibri) and their proportions, comparing patterns at many places, the fourth corner, refinement, the pixels under modules, separation of small modules |
| `QRCodeKernels` | Drawing with each mask, penalties, collecting codewords |
| `ReedSolomonKernels` | Check symbols, and every attempt of the error correction |
| `RCQR1Kernels` | Colors of modules, noise, reconciliation |

These stay on the host:

- PNG, SVG, segments and text: each byte depends on those before it.
- Merging finder patterns, choosing triples, walking along single lines from a finder pattern, and the search steps of the refinement: a few dozen steps, each of which needs the result of the one before.
- The BCH codes (32 or 64 codewords), and medians of a few hundred values: they take less time than a dispatch.
- Pixel formats, and drawing cells. An image keeps the pixels as they came, and they become RGB only if somebody asks for all of them. Kernels did this before, for which each image went to the device and back.

### Finder patterns are found by their runs

A search for finder patterns has four steps:

1. `darken` tells for each pixel of the lines that are searched whether it is dark.
2. `RunLength::encode` finds where runs of dark and light pixels begin.
3. `proportions` tells of which five runs the lengths can be 1:1:3:1:1, in whole pixels and with some room, as the edges lie between pixels.
4. The host places the edges exactly, and looks along the column and the row (`QRLocator::finder`).

- One kernel did all of this before, with an invocation for each row that went from pixel to pixel. Mibri 2 computes several rows side by side then, each of which waits for the others at every edge, and that took three times as long.
- The first three steps only know whole numbers, so every device finds the same.
- The fourth step was a kernel, too. Mibri gave each candidate a lane of a vector, although each goes another way. One after another they take 37 ns instead of 240 (Apple M5), and mostly there are some hundreds. In images that are made to be slow there are millions, for which one thread takes up to four times as long as four did; the time of the processor is about the same.
- `proportions` writes a byte for each run, which the host then goes through. Collecting those that fit with an atomic counter took longer, most of all where many do, and gave them in any order, so that they had to be sorted.
- If the lines that are searched first show fewer than three finder patterns, only the rows between them are searched afterwards.
- In an image of 800 rows or more, not every row is searched at first. Three patterns that look like finder patterns were enough to leave it at that, so a small symbol beside them was not found. If nothing can be read, every row is searched now, and those places are tried of which at least one finder pattern is new. This comes last, so images that were read before give the same result: of 1,500 large images with such patterns, the 1,015 that were read gave the same, and 7 more were read.
- Lines are searched up to a million pixels at a time, and the host looks through 16,384 runs at a time, always with the same memory. With new memory for each number of runs, the system kept what was given back, and a program that read noise again and again held 600 MB.

### Nothing is computed before it is needed

Most of the time went to places that nobody asked for. None of this changes which places are tried, or in which order:

- The size of a symbol is estimated, and those next to it are tried, too. If all modules of the timing patterns are right for one size, no other can come before it, so the others wait until that one cannot be read. This more than halved the time for small images.
- Refined places are only computed one by one, when they are tried.
- Places for the fourth corner are given up as soon as they cannot be better than the best one so far. Those near the middle come first, as they are mostly the best. The same holds for alignment patterns, whose places are looked at in rings.
- The 16 moves of a round of the refinement are tried together. Each has to start from the best place so far, so those after a better one are tried again from there. Mostly there is none.

### The processor is the default device

Measured on an Apple M5, time to read an image, and in parentheses the time that the processor's cores spent on it together. (The least of three rounds in turns, as other programs were running. The version with Mibri 1 used four threads.)

| Image | With Mibri 1 | Processor | Metal |
|---|---:|---:|---:|
| 264 x 264 | 0.7 ms (0.9) | 0.3 ms (0.3) | 2.7 ms (2.1) |
| 1920 x 1080 | 2.8 ms (8.7) | 1.2 ms (2.5) | 7.6 ms (4.4) |
| 1920 x 1080, four bytes per pixel, as from a camera | 4.6 ms (15.6) | 1.3 ms (2.4) | 9.3 ms (5.6) |
| The same without a symbol | 7.3 ms (22.0) | 2.5 ms (4.2) | 16 ms (6.5) |
| 4000 x 3000 | 9.4 ms (33.0) | 5.2 ms (9.2) | 28 ms (11) |
| Version 40 with 4 pixels per module | 3.6 ms (8.1) | 3.6 ms (5.4) | 16 ms (6.2) |

Reading takes some dozens of small steps whose results decide what comes next. A step costs 2 microseconds on the processor, and 0.25 ms or more on a GPU. Opening the GPU and compiling the first kernels takes another 0.1 to 0.5 seconds. So the processor is the default for every size of image, and a GPU is for those who choose it (`Processor::share`, `MIBRI_BACKEND`), as it leaves the processor free. Choosing by the size of the image was considered, but there was no size at which the GPU was faster.

At most 2 threads are used (`Processor::MAX_THREADS`). With 4, no image was read noticeably sooner, but most took 1.5 to 2 times as much of the processor's time, as threads that wait for the next small step keep looking for it. That costs battery, and slows down programs that read several images at once. With 1, the time of the processor is the least, and reading takes up to 1.7 times as long.

### Results are the same as before

- Where the device has `f64`, kernels use it, and `Language::precise` keeps products and sums apart, so each number is that of the Python implementation. A product and a sum outside of it are rounded once on processors that can (all with AArch64), and twice on others. One such place decided differently for a finder pattern exactly at the limit, which only `tests/processor.rs` shows now: comparing both versions on one processor had not found it.
- Sums of floating-point numbers whose order matters are added on the host, or in the order of the Python implementation. `Language::any_order`, with which Mibri adds up faster, is not used for that reason.
- The version with Mibri 1 and this one gave the same result for each of 3,000 random images: text, layers, measured colors, corrected and restored modules, places to the last bit, and errors. (Clean, damaged, turned, with perspective, with small modules, with a covered corner, ordinary QR codes and noise.) So did the Python implementation before and after the same changes, for 240 of them. Python and Rust differ in the last bits of some places.
- Metal has no `f64`. With `f32` all tests pass, but the last bits differ (also of sums, as in `contrasts`), so an image at the edge of what can be read may be read on one device and not on the other.

### Kernels are compiled with the crate

iOS lets no program make code. There, kernels that are not compiled ahead are interpreted, up to a hundred times slower. `build.rs` therefore compiles all of them, and `tests/processor.rs` fails if one is missing. Mibri's JIT, which would bring Cranelift, is left out.

Algorithms of Mibri have other kernels for other sizes, so the build script has to rehearse them with the sizes that are used. Rehearsed with a few bytes only, `RunLength::encode` was interpreted for real images and took 40 times as long, with the same results: only a test that allows no other engine notices that.

The code of the kernels is a part of the crate, so it needs optimization in debug builds, too (`[profile.dev]` in `Cargo.toml`). A crate of its own for the kernels would keep the rest easier to debug, but would have to be published along with this one for no other use.

### Writing kernels for Mibri 2

- Most kernels got faster by themselves. To see where one is slow, measure it alone, with the numbers that a real image has.
- Kernels are free of `unsafe`. Mibri 2 asks before a loop whether its indices fit, so `Language::unchecked` gains nothing any more.
- A kernel is fastest if it does the same for each invocation and writes one number for it. What goes another way for each candidate may be better off on the host.
- Values that are the same for a whole image and decide what is computed (`inverted` in `darken`) are `#[constant]`.
- Reusing buffers matters: the system clears new memory, which took a tenth of the time of a search.

### One processor for the whole library

A parameter for the device in every function was considered. It would have made each signature differ from that of the Python implementation, for a choice that a program makes once.

## Applications

`apps/ios` (SwiftUI) and `apps/android` (Jetpack Compose) make and read symbols on phones and tablets. What they have in common, and where they differ on purpose, is in [applications.md](applications.md).

- Both use the Rust implementation, so that they read what the library reads: iOS through the C interface (`crates/rcqr-ffi`), Android through `crates/rcqr-jni`. UniFFI, which writes such bindings, was considered. The interface has a dozen functions, and by hand a camera frame gets to Rust without a copy, and there is no further runtime (JNA) in the Android application.
- The user interfaces are native rather than shared: each follows its system, and the logic they would share is in Rust already.
- The bridges are built without the GPU backends, for the reasons above.
- Neither application uses the network. On Android it has no permission for it; iOS knows no such permission. Both store only what the user saves, and ask for the camera only after a button that says so was pressed.
- The Android application uses no part of Google Play services, and leaves out the parts of AndroidX that would contact it.
- Codes are read by RCQR's own reader alone. Those of the systems (Vision, ML Kit) do not know the layers, and ML Kit needs Google Play services or a closed library.
- A link that was read is shown as a whole, and opened only when the user presses the button. Only `http` and `https` are offered, as other schemes can start applications.
- The file of saved codes is never replaced by an empty one. If it is damaged, it is put aside and can be exported. If it cannot be read at the moment, as while the device is locked, or a newer version wrote it, nothing is saved until that changes. A change counts only once it is written.
- After a result was closed, the same code is left out until it was out of sight for 0.6 seconds. Otherwise the result would open again at once, and leave no time to do anything else.
- On iOS, what handles the frames of the camera is held in a structure (`Camera.Handler`). A function held directly in a `Mutex` is wrapped once more each time it is read, and after about 2,500 frames without a code the application ended with a stack overflow.
- Images are limited by their number of pixels, not by a side, as codes in long screenshots became too small to read.

## Implementations

- The QR code implementation is part of the project. Existing libraries take a matrix of bits, or an image, but not a confidence per module, and that is what makes the layers useful to the error correction.
- `segno` 1.6.6, tried as a reference for test vectors, adds a zero byte before the padding codewords. Its symbols can be read, but differ from those of `qrcode` and of this project, which follow the standard.
- Python has no dependencies, so it has its own PNG reader and writer on top of `zlib`. Rust uses the `png` crate, as its standard library has no Deflate. The Python implementation does not use Mibri, which has no Python interface: it stays the readable reference without dependencies.
- Kanji mode needs Shift JIS, which Rust's standard library does not have; `encoding_rs` provides it. Python uses `cp932`, which has the same extensions of JIS X 0208 as the Shift JIS of the WHATWG Encoding Standard that `encoding_rs` implements. The two differ in the bytes A0 and FD to FF and in a few characters that only resemble the ones in the set (such as ¢ and ‖); Python refuses those too. The results were compared for every one- and two-byte sequence and every character of the Basic Multilingual Plane.
- Colors are compared as integers in units of 1/8, so both implementations decide alike. Only the geometry and the separation of small modules use floating-point numbers, with the same steps in the same order.
- `penalty` counts light modules beside the finder-like pattern in the quiet zone too. Implementations differ in this; it only affects which mask is chosen, and any mask is valid.

## Source layout and build backend

As in [FWID](https://github.com/nercone-dev/fwid), the Python package is in `src` itself, next to the Rust crate, so that both implementations have the same layout. setuptools maps `src` to the import name `rcqr` with `package-dir`; uv_build and hatchling cannot, or not in an editable install. Building from source needs a Python that current setuptools supports, but the wheel runs on Python 3.8 and later. The reasons are given in FWID's `.docs/design.md`.
