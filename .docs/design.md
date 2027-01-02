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

In another audit, 1 of 1.6 million symbols of version 1 with 30 to 69% of the modules replaced was read with wrong content, and what followed its text was not the padding of the standard. Where more codewords were changed than errors at unknown places could be corrected, the terminator and the padding are therefore compared, too. Always asking for them would lose symbols of encoders that fill the rest differently and are intact or little damaged; the zero byte of `segno` (see [Implementations](#implementations)) is allowed in any case.

### Finding the symbol

- A pixel counts as dark from `t = 0.6`, not 0.5, as composites may lie at the middle. 0.75 and 0.45 are tried afterwards.
- Version 1 has no alignment pattern, and the fourth corner guessed from three finder patterns is wrong under perspective. It is then moved to where the modules are most uniform, which needs no pattern and also serves symbols whose alignment pattern is damaged.
- One finder pattern may be missing. In a drawing that places a symbol behind a figure, a covered corner is common, and requiring all three read none of 420 test symbols with one covered. Two finder patterns and the timing pattern between them (or, on the diagonal, the two beside the missing one) leave few places for the third. It is searched for there by comparing all of its modules, and where it should be is kept as a candidate too: a corner covered in the color of the front looks like a finder pattern in the wrong place. These symbols are only tried after all with three finder patterns, at every threshold, so they cost nothing where those are read.
- Edges are placed between pixels, by where the interpolated brightness passes the threshold. With whole pixels, modules of 1.6 pixels are 1 or 2 pixels wide, and neither the proportions of a finder pattern nor its center can be told. Enlarging the image would do the same, but costs its square in time and memory.
- When a place cannot be read, its corners are moved to where the modules with known values, and the quiet zone, contrast the most, and it is tried again. It is not done at first because it makes modules below 1.5 pixels slightly worse (26 instead of 30 of 40 read at 1.2 pixels), while it helps where a finder pattern is covered under perspective (58 instead of 51 of 60). Modules that do not look as they should are left out, as the search would be drawn to the edges of whatever covers them.
- Different thresholds, and two finder patterns instead of three, often lead to the same place again. Places whose corners all lie within a tenth of a module of an earlier one are skipped; with a quarter, two of 80 symbols with modules of 1.6 pixels were lost.
- An image full of false finder patterns must not take excessive time. A finder pattern is found by its proportions along two lines, which noise often has too, so all of its modules are compared before anything that takes long. A missing finder pattern is only searched for when its turn comes, for at most 10 pairs, and no symbol larger than 200 modules is assumed: the search area grows with the square of the size, and two finder patterns 6,400 modules apart in a file of 2 KB kept Rust busy for 17 seconds. Candidates are looked up by cells of 32 pixels while scanning (comparing with all of them made the time grow with the square of the number of pixels), up to 36 of the most frequently crossed candidates are combined, and at most 36 triples are tried per threshold and polarity. Each successful reading takes its finder patterns out of the remaining search. This lets later passes consider smaller symbols and avoids counting alternate thresholds or mirror images twice.
- These limits count places, and a place costs as much as the symbol there is large. A checkerboard with finder patterns 170 modules apart gave 700 places of the largest size: a file of 69 KB kept Rust busy for 15 seconds. All places of an image together may therefore have 2^21 modules (`MAX_TRIED_MODULES`). Of 60 sheets with up to 64 symbols, clean and damaged, none needed more than 125,316 until the last symbol was read; the checkerboards would take 9 to 25 million, and now less than a second. A limit on time was not taken, as the result would depend on the machine.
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

- An output file is written under another name in the same folder and then renamed, so that a full disk does not destroy the file that was there. Devices and pipes are written directly, and so is a file in a folder that takes no new ones. The new file gets the permissions of the old one before its content. It is on the disk before it is renamed, and the folder is written, too. A signal can leave the file with the other name behind. Handlers for signals were considered, but the old file is whole in any case, and they would not help against a process that is killed.
- Messages that nobody reads, as standard error is a closed pipe, change nothing else: a warning used to keep the image from being written.
- Input is read only as far as needed to refuse it: the signature first, then no more than the largest image within the limit on pixels can take. Metadata of PNG images (text, color profiles) is skipped without decompressing it, as 500 KB of it can stand for 500 MB.

## Drawing

### Modules that share edges become one shape in SVG

The path of a layer used to have one rectangle per horizontal run of modules. In a vector editor, a layer then falls apart into strips. Each layer is now drawn along the outlines of its shapes, which also took `docs/example.svg` from 8,924 to 5,030 bytes.

- Modules that only touch at a corner stay separate shapes. They share no edge, so a vector editor that unites the rectangles leaves them apart too.
- Outlines of holes run the other way around than those of shapes, so the image does not depend on the fill rule.
- A layer stays a single `path`. One element per shape would look the same, as shapes of a layer do not overlap, but would repeat the color and opacity each time.
- Layers are not merged with each other. That would need one shape per composite color, and the file would no longer show the layers of the specification.

## Computing with Mibri

The Rust implementation does what treats many pixels, modules, candidates or blocks alike in kernels of [Mibri](https://github.com/nercone-dev/mibri) 3 (`src/kernels`). `Processor` holds the device.

### What runs in kernels

| Kernels | Work |
|---|---|
| `LumaKernels` | Brightness of pixels in the order in which they came |
| `QRLocatorKernels` | Limits between dark and light, runs of dark and light pixels and their proportions, comparing patterns at many places, the fourth corner, refinement, the pixels under modules, separation of small modules |
| `QRCodeKernels` | Drawing with each mask, penalties, collecting codewords |
| `ReedSolomonKernels` | Check symbols, and every attempt of the error correction |
| `RCQR1Kernels` | Colors of modules, noise, reconciliation |

These stay on the host:

- PNG, SVG, segments and text: each byte depends on those before it.
- Merging finder patterns, choosing triples, walking along single lines from a finder pattern, and the search steps of the refinement: a few dozen steps, each of which needs the result of the one before.
- The BCH codes (32 or 64 codewords), and medians of a few hundred values: they take less time than a dispatch.
- Pixel formats, and drawing cells. An image keeps the pixels as they came, and they become RGB only if somebody asks for all of them. Kernels did this before, for which each image went to the device and back.

### Finder patterns are found by their runs

A search for finder patterns has two steps:

1. The kernel `crossings` goes through a line of the image: it tells for each pixel whether it is dark, collects where runs of dark and light pixels begin, and keeps the five runs in a row whose lengths can be 1:1:3:1:1. It compares them twice: in whole pixels, with some room as the edges lie between pixels, and then with the edges between pixels in `f32`, with a little room for its rounding.
2. The host places the edges exactly with `f64`, and looks along the column and the row (`QRLocator::finder`).

- The kernel only leaves out what the host would refuse, so every device finds the same, whatever its floats are.
- An invocation is a sequential program in Mibri 3, so one of them does a whole line. Mibri 2 computed several lines side by side, each of which waited for the others at every edge. There it took three kernels with `RunLength` of Mibri between them, which Mibri 3 does not have any more.
- Nothing in the loops of the kernel depends on what the pixels are, apart from groups of 16 without any change, which are passed over. Where a run begins is written for every pixel, and the next number only moves on if it is right. With a branch for each change, the processor guessed wrong all the time in noise, and the search took 1.6 times as long.
- The second comparison in the kernel leaves few candidates to the host. In noise there were tens of thousands for each image, whose divisions took a third of the time.
- If the lines that are searched first show fewer than three finder patterns, only the rows between them are searched afterwards.
- In an image of 800 rows or more, not every row is searched at first. Three patterns that look like finder patterns were enough to leave it at that, so a small symbol beside them was not found. If nothing can be read, every row is searched now, and those places are tried of which at least one finder pattern is new. This comes last, so images that were read before give the same result.
- Lines are searched up to 131,072 pixels at a time, always with the same memory, so that it stays small and near the processor.

### Nothing is computed before it is needed

Most of the time went to places that nobody asked for. None of this changes which places are tried, or in which order:

- The size of a symbol is estimated, and those next to it are tried, too. If all modules of the timing patterns are right for one size, no other can come before it, so the others wait until that one cannot be read. This more than halved the time for small images.
- Refined places are only computed one by one, when they are tried.
- Places for the fourth corner are given up as soon as they cannot be better than the best one so far. Those near the middle come first, as they are mostly the best. The same holds for alignment patterns, whose places are looked at in rings.
- The 16 moves of a round of the refinement are tried together. Each has to start from the best place so far, so those after a better one are tried again from there. Mostly there is none.

### The processor is the default device, with one thread

Measured on an Apple M5: milliseconds to read one symbol and to read all, and in parentheses the time that the processor's cores spent on it together. The images have four bytes per pixel and a noisy background, which is harder than most pictures of a camera.

| Image | 0.4.0 (Mibri 2, 2 threads), one | all | Now, one | all |
|---|---:|---:|---:|---:|
| 1280 x 720, one symbol | 3.7 (5.9) | 10.0 (15.1) | 2.0 (2.0) | 6.0 (6.0) |
| 1280 x 720, three symbols | 2.6 (4.2) | 6.7 (10.5) | 1.6 (1.6) | 4.3 (4.3) |
| 1280 x 720, none | 13.0 (19.1) | 13.0 (19.1) | 7.8 (7.8) | 7.8 (7.8) |
| 1920 x 1080, one symbol | 6.3 (10.0) | 33.0 (48.4) | 3.5 (3.5) | 19.9 (19.9) |
| 4000 x 3000, one symbol | 36.0 (54.9) | 177 (255) | 19.1 (19.1) | 100 (100) |

Reading takes some dozens of small steps whose results decide what comes next. A step costs a microsecond on the processor, and much more on a GPU, and opening a GPU and compiling the first kernels takes longer than reading. So the processor is the default for every size of image, and a GPU is for those who choose it (`Processor::share`, `MIBRI_BACKEND`), as it leaves the processor free. The device is chosen once: a GPU that is lost is not replaced before the program ends.

One thread is used (`Processor::MAX_THREADS`). With two, an image was read in about 80% of the time, but the cores worked 1.5 times as long, as the second one waits for the next small step most of the time. That costs battery, and slows down programs that read several images at once. One thread now is faster than two were before.

### An image is not copied

`Raster::from_pixels` borrows the pixels, and `Raster::part` gives a part of an image without a copy, too: both keep how many bytes apart the rows begin. So `Raster` has a lifetime, which is `'static` for images that own their pixels. Before, each frame of a camera was copied as a whole (3.7 MB at 1280 x 720), also where only a small part of it is read.

### Symbols are followed from image to image

`RCQRTracker` reads each symbol of the image before where it is expected, and searches the whole image only once in five images, or if a symbol is not there. At 1280 x 720 that takes 0.25 ms for a symbol, in the place of 5 to 10 for all of the image, so that every frame of a camera can be read.

- A symbol is read again each time, rather than only its corners followed: that is cheap, and nothing can be taken for a symbol that is none.
- Symbols are the same if they have the same data, and of copies those nearest to where they are expected. With a wide margin, the part of the image around a symbol can show a copy as well, so the first one that is read there only counts if it is nearer to the expected place than half its side. A copy that was read in the same image already comes first, and one that was lost last: otherwise one symbol could be given for two. Their numbers only grow, so that none is given twice.
- A symbol that is missing leads to a search of the whole image at once, but only the first time: otherwise one that has left would make each image as slow as without a tracker. For the next few images it is only looked for where it was, as it may just have been blurred.
- It counts images, not time, as it knows nothing about a clock.
- The results of `read` and `read_all` do not change: the tracker is made of them.

### Results are the same as before

- Where the device has `f64`, kernels use it. Mibri 3 rounds each operation once, in the order that is written, on every device, so each number is that of the Python implementation. (With Mibri 2, `Language::precise` was needed for that.)
- Sums of floating-point numbers whose order matters are added on the host, or in the order of the Python implementation.
- Version 0.4.0 and this one gave the same result for each of 2,000 random images, for one symbol and for all: text, layers, measured colors, restored modules, mask, places to the last bit, and errors. (Clean, damaged, turned, mirrored, with perspective, with small modules, several at once, over each other, ordinary QR codes and noise.) Python and Rust differ in the last bits of some places.
- Metal has no `f64`. With `f32` all tests pass, but the last bits differ (also of sums, as in `contrasts`), so an image at the edge of what can be read may be read on one device and not on the other.

### Kernels are compiled with the crate

iOS lets no program make code. There, kernels that are not compiled ahead are interpreted, up to a hundred times slower. `build.rs` therefore compiles all of them, and `tests/processor.rs` fails if one is missing. Mibri's JIT, which would bring Cranelift, is left out.

The code of the kernels is a part of the crate, so it needs optimization in debug builds, too (`[profile.dev]` in `Cargo.toml`). A crate of its own for the kernels would keep the rest easier to debug, but would have to be published along with this one for no other use.

### Writing kernels for Mibri 3

- An invocation is a sequential program. Give it as much as belongs together (a line, a block, a symbol), and not a pixel, if the pixels need each other.
- To see where a kernel is slow, measure it alone, with the numbers that a real image has, noise included.
- Kernels are free of `unsafe`. Mibri asks before a loop whether its indices fit, so nothing is gained by leaving out the checks.
- Values that are the same for a whole image and decide what is computed (`inverted` in `crossings`) are `#[constant]`. The length of an array has to be a constant generic.
- Where elements of a line are compared with their neighbours, sentinels before and after it save the questions whether there is one.
- Reusing buffers matters: the system clears new memory.

### One processor for the whole library

A parameter for the device in every function was considered. It would have made each signature differ from that of the Python implementation, for a choice that a program makes once.

## Applications

`apps/ios` (SwiftUI) and `apps/android` (Jetpack Compose) make and read symbols on phones and tablets. What they have in common, and where they differ on purpose, is in [applications.md](applications.md).

- Both use the Rust implementation, so that they read what the library reads: iOS through the C interface (`crates/rcqr-ffi`), Android through `crates/rcqr-jni`. UniFFI, which writes such bindings, was considered. The interface has a dozen functions, and by hand a camera frame gets to Rust without a copy, and there is no further runtime (JNA) in the Android application.
- A failure in `crates/rcqr-jni` is a `RuntimeException` in Kotlin, also if there is no memory left to make one: it is made when the library is loaded (`Failure::prepare`). With the policy of the crate `jni` (0.22.5), a method then gave `null`, which means that a text does not fit, or looked for the class of the error again and again until the stack overflowed.
- The user interfaces are native rather than shared: each follows its system, and the logic they would share is in Rust already.
- The bridges are built without the GPU backends, for the reasons above.
- Neither application uses the network. On Android it has no permission for it; iOS knows no such permission. Both store only what the user saves, and ask for the camera only after a button that says so was pressed.
- The Android application uses no part of Google Play services, and leaves out the parts of AndroidX that would contact it.
- Codes are read by RCQR's own reader alone. Those of the systems (Vision, ML Kit) do not know the layers, and ML Kit needs Google Play services or a closed library.
- A link that was read is shown as a whole, and opened only when the user presses the button. Only `http` and `https` are offered, as other schemes can start any application. The system can still give such a link to an application that belongs to the server, so the text does not promise a browser.
- The file of saved codes is never replaced by an empty one. If it is damaged, it is put aside and can be exported. An empty file beside it (`.told`) says that the person was told: it used to be known only until the application ended, and whoever had not seen it found nothing but an empty list. A file that was put aside before there were such marks is told about once more, as nobody knows whether it was seen. If it cannot be read at the moment, as while the device is locked, or a newer version wrote it, nothing is saved until that changes. A change counts only once it is written.
- Results of the camera do not open by themselves. They did once, with the code that was read first: whoever wanted another one of several had to close it, and the same code had to be left out for a while so that it did not open again. A list of what is in sight, which changes with the picture, needs neither, and costs one tap.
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
