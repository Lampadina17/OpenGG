//! Rendering of the device screens (the 128x40 OLED of the Apex keyboards).
//!
//! SteelSeries GG draws the text and the icons of its GameSense screen events
//! into a monochrome bitmap and hands that bitmap to the device. This module
//! does the same drawing: a [`ScreenBitmap`] is the bitmap, [`font`] holds the
//! 8x16 glyphs of GNU Unifont (the font GG ships) and [`icons`] holds the
//! bitmaps of the event icons, taken from GG's own `screener.lsp`.

pub mod font;
pub mod icons;
pub mod png;

use std::fmt::Write as _;

/// Width of the screen in pixels.
pub const SCREEN_WIDTH: usize = 128;
/// Height of the screen in pixels.
pub const SCREEN_HEIGHT: usize = 40;
/// Bytes a row of the bitmap takes.
pub const BYTES_PER_ROW: usize = SCREEN_WIDTH / 8;
/// Size of the whole bitmap in bytes.
pub const SCREEN_BYTES: usize = BYTES_PER_ROW * SCREEN_HEIGHT;

/// Icon id GG gives the CPU event.
pub const ICON_ID_CPU: u8 = 27;
/// Icon id GG gives the GPU event.
pub const ICON_ID_GPU: u8 = 28;
/// Icon id GG gives the RAM event.
pub const ICON_ID_RAM: u8 = 29;
/// Icon id GG gives the temperature event.
pub const ICON_ID_TEMP: u8 = 43;

/// The column the icon of the event starts at.
pub const ICON_X: usize = 0;

/// The width of the slot the icon of the event takes.
///
/// GG draws the icons of the events in a slot of 32 pixels, the width of the
/// bitmaps of `screener.lsp`, and puts the text on the right of it.
pub const ICON_WIDTH: usize = 32;

/// The column the text of the event starts at.
///
/// GG leaves the slot of the icon and then two more pixels: the text of the
/// engine starts at `icon-width-offset + 2`, so at column 34 when there is an
/// icon and at column 2 when there is none.
pub const TEXT_X: usize = ICON_WIDTH + 2;

/// The column the text starts at when the event has no icon.
pub const TEXT_X_NO_ICON: usize = 2;

/// The height of a cell of the font.
const LINE_HEIGHT: usize = font::GLYPH_HEIGHT;

/// The row the cell of a line of text starts at.
///
/// GG centres the block of the lines in the height of the screen: the space
/// between the lines and around them is `(height - lines * cell) / (lines + 1)`,
/// and the baseline of a line is `(space + cell) * (index + 1)`, truncated. The
/// cell of the line starts one cell height above its baseline.
///
/// For the 128x40 panel of the Apex keyboards with two lines this puts the
/// cells at row 2 and row 21.
fn line_cell_top(index: usize, lines: usize) -> usize {
    let space = (SCREEN_HEIGHT as f64 - lines as f64 * LINE_HEIGHT as f64) / (lines as f64 + 1.0);
    let baseline = ((space + LINE_HEIGHT as f64) * (index as f64 + 1.0)) as usize;
    baseline.saturating_sub(LINE_HEIGHT)
}

/// The row the capitals of the font start at, inside its 16-row cell.
const FONT_CAP_TOP: usize = 4;

/// The row the ink of the first line of text starts at, in the picture of a profile.
const PROFILE_LINE_TOP: usize = 19;

/// The rows between the ink of two lines of text, in the picture of a profile.
const PROFILE_LINE_SPACING: usize = 10;

/// The first row the device paints its own status bar over.
///
/// The keyboard keeps the profile name and the status icons (battery, wireless,
/// mute) on the top of the panel and draws them over whatever picture it gets:
/// GG's own picture for the model name starts at row 17. Everything below this
/// row belongs to the picture.
///
/// This only applies to the picture of a profile, which goes out with the
/// command `0x65`. The picture of the screener goes out with `0x61` and takes
/// the whole panel.
pub const CONTENT_TOP: usize = 17;

/// How the bitmap is laid out in the bytes the device takes.
///
/// The two Apex platforms do not agree: the legacy one (the Apex 7) stores the
/// picture row by row, the 2022/2024 one stores it column by column, eight
/// rows per byte. GG's own client screen editor tells the two apart with
/// `isBitmapVerticalLayout`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BitmapLayout {
    /// Row by row, MSB first: bit 7 of a byte is the left pixel of the row.
    Horizontal,
    /// Column by column: the byte of a pixel is its column plus the row block
    /// it belongs to, and the bit inside the byte is the row inside the block.
    Vertical,
    /// The same as [`Self::Vertical`], with the odd rows mirrored.
    ///
    /// GG's own client writes the picture this way: its screen editor walks the
    /// image in a serpentine (the odd rows backwards) when it turns the canvas
    /// into the bytes the board takes.
    VerticalSerpentine,
}

impl BitmapLayout {
    /// The layout of the picture GG sends to this product's OLED: column by column on the files that call
    /// `convert-to-column-packed-byte-format` (GG 125: `apex_pro_2024`, `apex_5_2024`, `apex_7_2024`, and the 2024
    /// TKLs through `base_apex_2024_tkl_layout_lighting_with_oled`), row by row on the others (the 2019 Apex boards,
    /// the Apex Pro TKL 2022 `0x1628` and the Apex Pro TKL Wireless 2023). Confirmed on the `0x1640` only.
    pub fn for_product_id(product_id: u16) -> Self {
        match product_id {
            0x1640 | 0x1650 | 0x1652 | 0x1642 | 0x1660 | 0x1662 | 0x1644 | 0x1646 => Self::Vertical,
            _ => Self::Horizontal,
        }
    }
}

/// A monochrome screen bitmap: 128x40 pixels, one bit per pixel.
///
/// Bit 7 of a byte is the left pixel of that row, the order the device
/// bitmaps use.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ScreenBitmap {
    data: [u8; SCREEN_BYTES],
}

impl Default for ScreenBitmap {
    fn default() -> Self {
        Self::new()
    }
}

impl ScreenBitmap {
    /// An empty (black) bitmap.
    pub fn new() -> Self {
        Self {
            data: [0u8; SCREEN_BYTES],
        }
    }

    /// The raw bytes, in the order the device takes them.
    pub fn data(&self) -> &[u8; SCREEN_BYTES] {
        &self.data
    }

    /// The bitmap in the byte order the given layout uses.
    pub fn to_layout(&self, layout: BitmapLayout) -> [u8; SCREEN_BYTES] {
        match layout {
            BitmapLayout::Horizontal => self.data,
            BitmapLayout::Vertical | BitmapLayout::VerticalSerpentine => {
                let mut out = [0u8; SCREEN_BYTES];
                for y in 0..SCREEN_HEIGHT {
                    // The serpentine walks the odd rows backwards: the pixel of
                    // the column `x` comes from the column mirrored about the
                    // middle of the picture.
                    let mirrored = layout == BitmapLayout::VerticalSerpentine && y % 2 == 1;
                    for x in 0..SCREEN_WIDTH {
                        let column = if mirrored { SCREEN_WIDTH - 1 - x } else { x };
                        if !self.pixel(column, y) {
                            continue;
                        }
                        let byte = x + (y / 8) * SCREEN_WIDTH;
                        out[byte] |= 1 << (y % 8);
                    }
                }
                out
            }
        }
    }

    /// The bitmap as bytes, ready to be handed to a device.
    pub fn into_bytes(self) -> [u8; SCREEN_BYTES] {
        self.data
    }

    /// Turn every pixel off.
    pub fn clear(&mut self) {
        self.data.fill(0);
    }

    /// Set or clear one pixel. Out of range pixels are ignored.
    pub fn set_pixel(&mut self, x: usize, y: usize, on: bool) {
        if x >= SCREEN_WIDTH || y >= SCREEN_HEIGHT {
            return;
        }
        let bit = 7 - (x % 8);
        let mask = 1u8 << bit;
        if on {
            self.data[y * BYTES_PER_ROW + x / 8] |= mask;
        } else {
            self.data[y * BYTES_PER_ROW + x / 8] &= !mask;
        }
    }

    /// Read one pixel.
    pub fn pixel(&self, x: usize, y: usize) -> bool {
        if x >= SCREEN_WIDTH || y >= SCREEN_HEIGHT {
            return false;
        }
        let bit = 7 - (x % 8);
        self.data[y * BYTES_PER_ROW + x / 8] & (1u8 << bit) != 0
    }

    /// Draw a glyph with its top left corner at `(x, y)`.
    pub fn draw_glyph(&mut self, glyph: &font::Glyph, x: usize, y: usize) {
        for (row, byte) in glyph.iter().enumerate() {
            for column in 0..font::GLYPH_WIDTH {
                if *byte & (1 << (7 - column)) != 0 {
                    self.set_pixel(x + column, y + row, true);
                }
            }
        }
    }

    /// Draw a text and return the width it took.
    ///
    /// Characters the font does not have are skipped, the text is cut where
    /// the screen ends.
    pub fn draw_text(&mut self, text: &str, x: usize, y: usize) -> usize {
        let mut used = 0;
        for character in text.chars() {
            if x + used + font::GLYPH_WIDTH > SCREEN_WIDTH {
                break;
            }
            if let Some(glyph) = font::glyph(character) {
                self.draw_glyph(glyph, x + used, y);
            }
            used += font::GLYPH_WIDTH;
        }
        used
    }

    /// Draw an icon from its art, scaled to the given height.
    ///
    /// The art is a square of characters; a `#` is a lit pixel.
    pub fn draw_art(&mut self, art: &[&str], x: usize, y: usize, height: usize) {
        let source_height = art.len();
        if source_height == 0 || height == 0 {
            return;
        }

        for row in 0..height {
            let source_row = row * source_height / height;
            let Some(line) = art.get(source_row) else {
                continue;
            };
            for (column, character) in line.chars().enumerate() {
                if character == '#' {
                    self.set_pixel(x + column, y + row, true);
                }
            }
        }
    }
    /// Draw an icon with its top left corner at `(x, y)`.
    ///
    /// The art of the icons is packed like the picture of the device: the left
    /// pixel of a byte is its highest bit.
    pub fn draw_icon(&mut self, icon: &icons::Icon, x: usize, y: usize) {
        for (row, bytes) in icon.rows.iter().enumerate() {
            for (column, byte) in bytes.iter().enumerate() {
                for bit in 0..8 {
                    if byte & (1 << (7 - bit)) != 0 {
                        self.set_pixel(x + column * 8 + bit, y + row, true);
                    }
                }
            }
        }
    }

    /// Draw an icon scaled to the given height, keeping its width.
    ///
    /// GG's system monitor fills the height of the panel with the icon of the
    /// event; the panel of a keyboard only leaves the rows below its status
    /// bar, so the icon is stretched to that height.
    ///
    /// With `bold` the strokes are one pixel wider: the icons of GG are drawn
    /// with single pixel strokes, which the panel of a keyboard renders too
    /// thin to read.
    pub fn draw_icon_scaled(&mut self, icon: &icons::Icon, x: usize, y: usize, height: usize, bold: bool) {
        let source_height = icon.rows.len();
        if source_height == 0 || height == 0 {
            return;
        }

        for row in 0..height {
            let source_row = row * source_height / height;
            let Some(bytes) = icon.rows.get(source_row) else {
                continue;
            };
            for (column, byte) in bytes.iter().enumerate() {
                for bit in 0..8 {
                    if byte & (1 << (7 - bit)) == 0 {
                        continue;
                    }
                    let px = x + column * 8 + bit;
                    self.set_pixel(px, y + row, true);
                    if bold {
                        self.set_pixel(px + 1, y + row, true);
                    }
                }
            }
        }
    }

    /// The bitmap as text, one character per pixel.
    pub fn to_ascii_art(&self) -> String {
        let mut out = String::with_capacity(SCREEN_WIDTH * (SCREEN_HEIGHT + 1));
        for y in 0..SCREEN_HEIGHT {
            for x in 0..SCREEN_WIDTH {
                out.push(if self.pixel(x, y) { '#' } else { '.' });
            }
            out.push('\n');
        }
        out
    }
}

/// A screen event: the icon of the event and the lines to show.
#[derive(Clone, Debug, Default)]
pub struct ScreenEvent {
    /// The icon of the event, if it has one.
    pub icon_id: Option<u8>,
    /// The lines of text, in the order they are shown.
    pub lines: Vec<String>,
}

impl ScreenEvent {
    /// The icon of an icon id: the bitmap GG gives the event.
    ///
    /// The bitmaps are the ones of GG's `screener.lsp`, the same ones the
    /// engine draws for the event.
    pub fn icon(icon_id: u8) -> Option<&'static icons::Icon> {
        icons::icon(icon_id)
    }

    /// Draw the event the way GG's screener does: the icon of the event on the
    /// left, the lines of text on the right.
    ///
    /// GG draws the icon in a slot of 32 pixels, centred in the height of the
    /// screen, and puts the lines of text on the right of that slot, starting
    /// two pixels further, with the block of the lines centred in the height of
    /// the screen too.
    ///
    /// The picture this returns is the picture of the *screener*: it takes the
    /// whole panel and goes out with the command `0x61`. The picture of a
    /// profile, which goes out with `0x65`, has to leave the top of the panel
    /// to the status bar the board paints itself.
    pub fn render(&self) -> ScreenBitmap {
        let mut bitmap = ScreenBitmap::new();

        let icon = self.icon_id.and_then(Self::icon);
        if let Some(icon) = icon {
            let height = icon.rows.len();
            let top = (SCREEN_HEIGHT - height) / 2;
            bitmap.draw_icon(icon, ICON_X, top);
        }

        let lines: Vec<&String> = self.lines.iter().filter(|line| !line.is_empty()).collect();
        // The panel of a keyboard takes two lines, and GG centres the block of
        // the lines it draws.
        let shown = lines.len().min(2);
        let text_x = if icon.is_some() { TEXT_X } else { TEXT_X_NO_ICON };
        for (index, line) in lines.iter().take(shown).enumerate() {
            bitmap.draw_text(line, text_x, line_cell_top(index, shown));
        }

        bitmap
    }

    /// Draw the event the way GG's screener does, in the picture of a profile.
    ///
    /// The board paints its own status bar over the top of that picture, so
    /// the content has to stay below [`CONTENT_TOP`]. The screener layout of
    /// GG does not fit in the 23 rows that are left (two lines of 16 rows need
    /// 32), so the lines are put closer together here.
    pub fn render_for_profile(&self) -> ScreenBitmap {
        let mut bitmap = ScreenBitmap::new();

        if let Some(icon) = self.icon_id.and_then(Self::icon) {
            let height = icon.rows.len();
            let top = CONTENT_TOP + (SCREEN_HEIGHT - CONTENT_TOP - height) / 2;
            bitmap.draw_icon(icon, ICON_X, top);
        }

        let lines: Vec<&String> = self.lines.iter().filter(|line| !line.is_empty()).collect();
        for (index, line) in lines.iter().take(2).enumerate() {
            let ink_top = PROFILE_LINE_TOP + index * PROFILE_LINE_SPACING;
            bitmap.draw_text(line, TEXT_X, ink_top.saturating_sub(FONT_CAP_TOP));
        }

        bitmap
    }

    /// The event as one line of text, for logs.
    pub fn summary(&self) -> String {
        let mut out = String::new();
        for (index, line) in self.lines.iter().enumerate() {
            if index > 0 {
                let _ = write!(out, " | ");
            }
            let _ = write!(out, "{line}");
        }
        out
    }
}

/// A test picture: the border of the screen, a diagonal and a word in the middle.
///
/// It shows how the board maps the 640 bytes on its panel, which is what a
/// picture that comes out wrong needs.
pub fn test_pattern() -> ScreenBitmap {
    let mut bitmap = ScreenBitmap::new();

    for x in 0..SCREEN_WIDTH {
        bitmap.set_pixel(x, 0, true);
        bitmap.set_pixel(x, SCREEN_HEIGHT - 1, true);
    }
    for y in 0..SCREEN_HEIGHT {
        bitmap.set_pixel(0, y, true);
        bitmap.set_pixel(SCREEN_WIDTH - 1, y, true);
    }
    for step in 0..SCREEN_WIDTH.min(SCREEN_HEIGHT) {
        bitmap.set_pixel(step, step, true);
    }
    bitmap.draw_text("OPENGG", 48, 20);

    bitmap
}

/// A test picture that fills the rows the device keeps for its status bar.
///
/// If those rows show up, the board takes the whole picture and the status bar
/// is only drawn over it; if they stay black, the board reserves them.
pub fn test_pattern_filled_top() -> ScreenBitmap {
    let mut bitmap = ScreenBitmap::new();

    for y in 0..CONTENT_TOP {
        for x in 0..SCREEN_WIDTH {
            bitmap.set_pixel(x, y, true);
        }
    }
    bitmap.draw_text("OPENGG", 40, CONTENT_TOP);

    bitmap
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bitmap_packs_the_pixels_msb_first() {
        let mut bitmap = ScreenBitmap::new();
        bitmap.set_pixel(0, 0, true);
        bitmap.set_pixel(7, 0, true);
        bitmap.set_pixel(8, 0, true);

        assert_eq!(bitmap.data()[0], 0b1000_0001);
        assert_eq!(bitmap.data()[1], 0b1000_0000);
        assert!(bitmap.pixel(0, 0));
        assert!(!bitmap.pixel(1, 0));
        assert!(bitmap.pixel(8, 0));
    }

    #[test]
    fn pixels_outside_the_screen_are_ignored() {
        let mut bitmap = ScreenBitmap::new();
        bitmap.set_pixel(SCREEN_WIDTH, 0, true);
        bitmap.set_pixel(0, SCREEN_HEIGHT, true);
        assert_eq!(bitmap.data(), &[0u8; SCREEN_BYTES]);
    }

    #[test]
    fn the_profile_picture_leaves_the_status_bar_to_the_board() {
        let event = ScreenEvent {
            icon_id: Some(ICON_ID_CPU),
            lines: vec!["42%".to_string(), "3.0 GHz".to_string()],
        };
        let bitmap = event.render_for_profile();

        // Nothing of the picture may reach the rows the device keeps for itself.
        for y in 0..CONTENT_TOP {
            for x in 0..SCREEN_WIDTH {
                assert!(!bitmap.pixel(x, y), "row {y} is the device's status bar");
            }
        }
    }
}
