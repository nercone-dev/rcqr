/* Uses every function of rcqr.h the way a C program does. */
#undef NDEBUG
#include "rcqr.h"

#include <assert.h>
#include <math.h>
#include <stdlib.h>
#include <string.h>

int main(void) {
    const char *text = "https://nercone.dev/";
    const size_t length = strlen(text);
    rcqr_palette palette;
    bool compatible = false;
    assert(rcqr_palette_preset(RCQR_PRESET_VIVID, &palette) == RCQR_OK);
    assert(rcqr_palette_check(&palette, &compatible) == RCQR_OK && !compatible);
    assert(rcqr_palette_preset(RCQR_PRESET_LIGHT, &palette) == RCQR_OK);
    assert(rcqr_palette_check(&palette, &compatible) == RCQR_OK && compatible);
    assert(rcqr_palette_preset((rcqr_preset)3, &palette) == RCQR_INVALID_ARGUMENT);
    assert(rcqr_palette_preset(RCQR_PRESET_DARK, NULL) == RCQR_INVALID_ARGUMENT);

    rcqr_palette same = palette;
    memcpy(same.front, same.background, 3);
    assert(rcqr_palette_check(&same, &compatible) == RCQR_PALETTE);

    rcqr_symbol *symbol = NULL;
    assert(rcqr_symbol_new((const uint8_t *)text, length, &same, RCQR_LEVEL_M, &symbol) == RCQR_PALETTE);
    assert(rcqr_symbol_new((const uint8_t *)"\xff", 1, &palette, RCQR_LEVEL_M, &symbol) == RCQR_INVALID_ARGUMENT);
    assert(rcqr_symbol_new((const uint8_t *)text, length, &palette, (rcqr_level)4, &symbol) == RCQR_INVALID_ARGUMENT);
    assert(rcqr_symbol_new(NULL, 0, &palette, RCQR_LEVEL_M, &symbol) == RCQR_INVALID_ARGUMENT);
    uint8_t *large = calloc(3000, 1);
    assert(rcqr_symbol_new(large, 3000, &palette, RCQR_LEVEL_L, &symbol) == RCQR_CAPACITY);
    free(large);
    assert(symbol == NULL);
    assert(rcqr_symbol_new((const uint8_t *)text, length, &palette, RCQR_LEVEL_Q, &symbol) == RCQR_OK);
    const size_t size = rcqr_symbol_size(symbol);
    assert(size >= 21 && size % 4 == 1 && rcqr_symbol_size(NULL) == 0);

    rcqr_bytes svg, png, colors;
    assert(rcqr_symbol_svg(symbol, 4, &svg) == RCQR_OK && memcmp(svg.data, "<svg", 4) == 0);
    assert(rcqr_symbol_png(symbol, 4, 4, &png) == RCQR_OK && memcmp(png.data, "\x89PNG", 4) == 0);
    assert(rcqr_symbol_png(symbol, 0, 4, &png) == RCQR_INVALID_ARGUMENT);
    assert(rcqr_symbol_png(symbol, 100000, 4, &png) == RCQR_TOO_LARGE);
    assert(rcqr_symbol_colors(symbol, &colors) == RCQR_OK && colors.length == size * size * 3);
    assert(rcqr_symbol_colors(NULL, &colors) == RCQR_INVALID_ARGUMENT);

    /* Drawn by hand with blue first, 4 pixels per module, and 7 bytes after each row. */
    const size_t side = (size + 8) * 4, stride = side * 4 + 7;
    uint8_t *pixels = calloc(stride, side);
    for (size_t y = 0; y < side; y++) {
        for (size_t x = 0; x < side; x++) {
            const size_t row = y / 4 - 4, column = x / 4 - 4;
            const uint8_t *color = palette.background;
            if (row < size && column < size) color = colors.data + (row * size + column) * 3;
            for (int i = 0; i < 3; i++) pixels[y * stride + x * 4 + i] = color[2 - i];
        }
    }
    rcqr_reading *reading = NULL;
    assert(rcqr_read(pixels, stride * side, side, side, stride, (rcqr_format)9, &reading) == RCQR_INVALID_ARGUMENT);
    assert(rcqr_read(pixels, stride, side, side, stride, RCQR_FORMAT_BGRX, &reading) == RCQR_INVALID_ARGUMENT);
    assert(rcqr_read(pixels, 1, SIZE_MAX, 2, stride, RCQR_FORMAT_BGRX, &reading) == RCQR_TOO_LARGE);
    assert(rcqr_read(pixels, stride * side, side, side, stride, RCQR_FORMAT_BGRX, &reading) == RCQR_OK);

    rcqr_bytes read, data;
    assert(rcqr_reading_text(reading, &read) == RCQR_OK);
    assert(read.length == length && memcmp(read.data, text, length) == 0);
    assert(rcqr_reading_data(reading, &data) == RCQR_OK);
    assert(data.length == length && memcmp(data.data, text, length) == 0);
    rcqr_details details;
    assert(rcqr_reading_details(reading, &details) == RCQR_OK);
    assert(details.layered && details.level == RCQR_LEVEL_Q && details.restored == 0);
    assert(details.size == size && details.version == (size - 17) / 4 && details.mask < 8);
    const double near = 16, far = 16 + 4 * (double)size;
    const double corners[4][2] = {{near, near}, {far, near}, {far, far}, {near, far}};
    for (int i = 0; i < 4; i++)
        for (int j = 0; j < 2; j++) assert(fabs(details.corners[i][j] - corners[i][j]) < 1);

    rcqr_readings *all = NULL;
    uint8_t *pair = calloc(stride, side * 2);
    memcpy(pair, pixels, stride * side);
    memcpy(pair + stride * side, pixels, stride * side);
    assert(rcqr_read_all(pair, stride, side, side * 2, stride, RCQR_FORMAT_BGRX, &all) == RCQR_INVALID_ARGUMENT);
    assert(all == NULL);
    assert(rcqr_read_all(pair, stride * side * 2, side, side * 2, stride, RCQR_FORMAT_BGRX, &all) == RCQR_OK);
    assert(rcqr_readings_count(all) == 2 && rcqr_readings_get(all, 2) == NULL);
    assert(rcqr_reading_details(rcqr_readings_get(all, 1), &details) == RCQR_OK);
    assert(fabs(details.corners[0][1] - near - side) < 1);
    assert(rcqr_readings_id(all, 0) == 0 && rcqr_readings_id(all, 1) == 1 && rcqr_readings_id(all, 2) == UINT64_MAX);
    rcqr_readings_free(all);
    all = NULL;

    /* The code stays the same one while it moves, and another one beside it does not. */
    rcqr_tracker *tracker = NULL;
    assert(rcqr_tracker_new(NULL) == RCQR_INVALID_ARGUMENT && rcqr_tracker_new(&tracker) == RCQR_OK);
    assert(rcqr_tracker_update(NULL, pair, stride * side, side, side, stride, RCQR_FORMAT_BGRX, &all) == RCQR_INVALID_ARGUMENT);
    assert(rcqr_tracker_update(tracker, pair, 1, side, side, stride, RCQR_FORMAT_BGRX, &all) == RCQR_INVALID_ARGUMENT && all == NULL);
    for (size_t moved = 0; moved < 12; moved += 4) {
        assert(rcqr_tracker_update(tracker, pair + stride * moved, stride * side, side, side, stride, RCQR_FORMAT_BGRX, &all) == RCQR_OK);
        assert(rcqr_readings_count(all) == 1 && rcqr_readings_id(all, 0) == 0);
        assert(rcqr_reading_details(rcqr_readings_get(all, 0), &details) == RCQR_OK);
        assert(fabs(details.corners[0][1] - near + (double)moved) < 1);
        rcqr_readings_free(all);
    }
    rcqr_tracker_free(tracker);
    rcqr_tracker_free(NULL);
    free(pair);
    memset(pixels, 0, stride * side);
    assert(rcqr_read_all(pixels, stride * side, side, side, stride, RCQR_FORMAT_BGRX, &all) == RCQR_OK);
    assert(rcqr_readings_count(all) == 0 && rcqr_readings_get(all, 0) == NULL);
    rcqr_readings_free(all);
    rcqr_readings_free(NULL);
    rcqr_reading *none = NULL;
    assert(rcqr_read(pixels, stride * side, side, side, stride, RCQR_FORMAT_RGBA, &none) == RCQR_NOT_FOUND);
    assert(none == NULL);
    for (int status = 0; status < 10; status++) assert(strlen(rcqr_status_message((rcqr_status)status)) > 0);

    free(pixels);
    rcqr_bytes_free(svg);
    rcqr_bytes_free(png);
    rcqr_bytes_free(colors);
    rcqr_bytes_free(read);
    rcqr_bytes_free(data);
    rcqr_bytes_free((rcqr_bytes){NULL, 0});
    rcqr_reading_free(reading);
    rcqr_reading_free(NULL);
    rcqr_symbol_free(symbol);
    rcqr_symbol_free(NULL);
    return 0;
}
