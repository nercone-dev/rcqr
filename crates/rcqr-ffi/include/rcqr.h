/* C interface of RCQR: QR codes that are more reliable with colors.
 *
 * Every function may be called from any thread. A symbol or reading never
 * changes, so threads can share it. What a function gives through `out` has to
 * be freed with the function that its description names, and stays untouched if
 * the function fails.
 */
#ifndef RCQR_H
#define RCQR_H

#include <stdbool.h>
#include <stddef.h>
#include <stdint.h>

#ifdef __cplusplus
extern "C" {
#endif

/* What a function says about its work. */
typedef enum rcqr_status {
    RCQR_OK = 0,
    /* An argument is NULL or has a value that the function does not allow. */
    RCQR_INVALID_ARGUMENT = 1,
    /* The text does not fit in a QR code of this error correction level. */
    RCQR_CAPACITY = 2,
    /* The colors of a palette cannot be told apart. */
    RCQR_PALETTE = 3,
    /* The image shows no symbol that can be read. */
    RCQR_NOT_FOUND = 4,
    /* The image is too large. */
    RCQR_TOO_LARGE = 5,
    /* The text of a symbol is in a character set that is not supported, or invalid in it. */
    RCQR_TEXT = 6,
    /* There is too little memory for an image, or the device that computes has too little.
     * Where memory for less than that runs out, the program ends, as Rust does then. */
    RCQR_OUT_OF_MEMORY = 7,
    /* A failure that no input should cause. */
    RCQR_INTERNAL = 8
} rcqr_status;

/* Error correction levels, from the weakest to the strongest. */
typedef enum rcqr_level {
    RCQR_LEVEL_L = 0,
    RCQR_LEVEL_M = 1,
    RCQR_LEVEL_Q = 2,
    RCQR_LEVEL_H = 3
} rcqr_level;

/* The order of the 8-bit samples of a pixel in memory. X means nothing. */
typedef enum rcqr_format {
    RCQR_FORMAT_GRAY = 0,
    RCQR_FORMAT_RGB = 1,
    RCQR_FORMAT_RGBA = 2,
    RCQR_FORMAT_RGBX = 3,
    RCQR_FORMAT_BGRA = 4,
    RCQR_FORMAT_BGRX = 5
} rcqr_format;

/* The palettes of the specification. */
typedef enum rcqr_preset {
    RCQR_PRESET_DARK = 0,
    RCQR_PRESET_LIGHT = 1,
    RCQR_PRESET_VIVID = 2
} rcqr_preset;

/* Colors of a symbol, as red, green and blue. */
typedef struct rcqr_palette {
    /* The dark modules of the QR code. */
    uint8_t front[3];
    uint8_t background[3];
    /* The red, green and blue layer, each as it is painted at half opacity. */
    uint8_t layers[3][3];
} rcqr_palette;

/* Bytes that belong to the caller; free them with rcqr_bytes_free. */
typedef struct rcqr_bytes {
    uint8_t *data;
    size_t length;
} rcqr_bytes;

typedef struct rcqr_symbol rcqr_symbol;
typedef struct rcqr_reading rcqr_reading;

/* An English sentence about a status. It is never freed. */
const char *rcqr_status_message(rcqr_status status);

void rcqr_bytes_free(rcqr_bytes bytes);

/* Palettes */

rcqr_status rcqr_palette_preset(rcqr_preset preset, rcqr_palette *out);

/* RCQR_PALETTE if a reader could not tell the colors apart. Otherwise
 * `compatible` tells whether ordinary QR code readers can be expected to read
 * symbols with these colors. */
rcqr_status rcqr_palette_check(const rcqr_palette *palette, bool *compatible);

/* Symbols */

/* A symbol for `length` bytes of UTF-8 in the smallest version that fits.
 * Free it with rcqr_symbol_free. */
rcqr_status rcqr_symbol_new(const uint8_t *text, size_t length, const rcqr_palette *palette,
                            rcqr_level level, rcqr_symbol **out);
void rcqr_symbol_free(rcqr_symbol *symbol);

/* The number of modules on each side; 0 for NULL. */
size_t rcqr_symbol_size(const rcqr_symbol *symbol);

/* The color of each module, row by row, three bytes each. */
rcqr_status rcqr_symbol_colors(const rcqr_symbol *symbol, rcqr_bytes *out);

/* The symbol as an SVG image, with a margin of `quiet_zone` modules. */
rcqr_status rcqr_symbol_svg(const rcqr_symbol *symbol, size_t quiet_zone, rcqr_bytes *out);

/* The symbol as a PNG image with `module_size` pixels per module. */
rcqr_status rcqr_symbol_png(const rcqr_symbol *symbol, size_t module_size, size_t quiet_zone,
                            rcqr_bytes *out);

/* Reading */

/* Reads the RCQR or ordinary QR code in an image of `length` bytes whose rows
 * begin `stride` bytes apart. Free the reading with rcqr_reading_free. */
rcqr_status rcqr_read(const uint8_t *pixels, size_t length, size_t width, size_t height,
                      size_t stride, rcqr_format format, rcqr_reading **out);
void rcqr_reading_free(rcqr_reading *reading);

/* All readable codes in the same pixel format as rcqr_read. An empty
 * collection is a success. Free only the collection with rcqr_readings_free. */
typedef struct rcqr_readings rcqr_readings;
rcqr_status rcqr_read_all(const uint8_t *pixels, size_t length, size_t width, size_t height,
                          size_t stride, rcqr_format format, rcqr_readings **out);
size_t rcqr_readings_count(const rcqr_readings *readings);
/* Borrowed until rcqr_readings_free. NULL for an index outside the collection. */
const rcqr_reading *rcqr_readings_get(const rcqr_readings *readings, size_t index);
/* A number for the reading: that of its place, or, from rcqr_tracker_update, the same one for
 * the same code in each image. UINT64_MAX for an index outside the collection. */
uint64_t rcqr_readings_id(const rcqr_readings *readings, size_t index);
void rcqr_readings_free(rcqr_readings *readings);

/* Follows the codes in images that come one after another, as from a camera. The whole image is
 * only searched from time to time; in between, each code is read where it is expected, which
 * takes a fraction of the time. Only one thread at a time may use a tracker. Free it with
 * rcqr_tracker_free. */
typedef struct rcqr_tracker rcqr_tracker;
rcqr_status rcqr_tracker_new(rcqr_tracker **out);
void rcqr_tracker_free(rcqr_tracker *tracker);
/* The codes in the next image, as from rcqr_read_all, but those that came first before the others. */
rcqr_status rcqr_tracker_update(rcqr_tracker *tracker, const uint8_t *pixels, size_t length,
                                size_t width, size_t height, size_t stride, rcqr_format format,
                                rcqr_readings **out);

/* The text of the symbol in UTF-8, without a zero at its end. */
rcqr_status rcqr_reading_text(const rcqr_reading *reading, rcqr_bytes *out);

/* The bytes of the symbol, for those whose text cannot be read. */
rcqr_status rcqr_reading_data(const rcqr_reading *reading, rcqr_bytes *out);

/* What else was found. */
typedef struct rcqr_details {
    /* Whether the colored layers were read; false for an ordinary QR code. */
    bool layered;
    rcqr_level level;
    /* The QR code version, 1 to 40, and the mask, 0 to 7. */
    uint8_t version;
    uint8_t mask;
    /* The modules on each side. */
    uint32_t size;
    /* The modules whose own color said something else than the corrected symbol has there. */
    uint32_t restored;
    /* x and y in pixels of the corners of the symbol: top left, top right, bottom
     * right, bottom left, as seen from the symbol. */
    double corners[4][2];
} rcqr_details;

rcqr_status rcqr_reading_details(const rcqr_reading *reading, rcqr_details *out);

#ifdef __cplusplus
}
#endif

#endif
