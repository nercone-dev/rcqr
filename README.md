[[Japanese/日本語](README.ja.md)]

# RCQR
QR Code, but more reliable with colors. Fully compatible with QR Code.

<img src="https://raw.githubusercontent.com/nercone-dev/rcqr/main/docs/example.svg" alt="An RCQR that holds https://nercone.dev/" width="256">

## Overview
An RCQR is an ordinary QR code with three half-transparent colored layers behind it, each showing the same QR code flipped.

| Layer | Flip | Corner that shows its color alone |
|---|---|---|
| Red | left to right | bottom left |
| Green | turned by 180 degrees | top left |
| Blue | top to bottom | top right |

- **An ordinary QR code reader** reads the QR code in front as it is. The colors of the layers keep enough contrast with the front.
- **An RCQR reader** finds the color of each layer in the three corners with finder patterns, and from them works out which layers make up each color in the data area. This gives it the value of a module from up to four places, which it checks against each other to restore damage.

For example, of version 5-M symbols with 9% of their area covered by random spots, about 1% can be read from the front alone, and 84 to 100% as RCQRs (see [section 8.3 of the specification](https://github.com/nercone-dev/rcqr/blob/main/spec/v1.md#83-resistance-to-damage) for the conditions).

See [spec/v1.md](https://github.com/nercone-dev/rcqr/blob/main/spec/v1.md) for the full specification: structure, colors and the rules for reading.

## Usage

```
rcqr generate 'https://nercone.dev/' -o code.svg
rcqr read photo.png
rcqr read --all sheet.png
```

```python
from rcqr import RCQR, Raster

svg = RCQR.from_text("https://nercone.dev/").to_svg()
with open("photo.png", "rb") as file:
    print(RCQR.read(Raster.from_png(file.read())).text)
```

Use `RCQR.read_all(raster)` to read multiple codes in one image. Copies at different positions appear separately. Use `RCQRTracker` to follow codes through the frames of a camera. In the apps, all codes in sight are listed while the camera runs, with the numbers that they have in the picture.

## Implementations
Python and Rust, both in `src` (the `rcqr` package and the `rcqr` crate), are the two implementations, each with the same library interface and command line tool. See [docs/implementations.md](https://github.com/nercone-dev/rcqr/blob/main/docs/implementations.md). The Rust implementation computes with [Mibri](https://github.com/nercone-dev/mibri), and can be used from C, too.

## Applications
There are applications for iOS (`apps/ios`) and Android (`apps/android`) that make RCQRs in colors of your choice, and read them with the camera or from images. They do not use the network. See [docs/applications.md](https://github.com/nercone-dev/rcqr/blob/main/docs/applications.md).

## License
The source code and libraries in this repository are freely available under the MIT License.

No attribution is required for software that utilizes the RCQR specification itself or for generated RCQRs.

QR Code is a registered trademark of DENSO WAVE INCORPORATED.
