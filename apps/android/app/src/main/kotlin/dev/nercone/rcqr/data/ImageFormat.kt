package dev.nercone.rcqr.data

/** The kinds of images a symbol can be written as. */
enum class ImageFormat(val extension: String, val type: String) {
    PNG("png", "image/png"),
    SVG("svg", "image/svg+xml"),
}
