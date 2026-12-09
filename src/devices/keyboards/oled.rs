//! Apex Pro TKL 2023 (`0x1628`) 128x40 monochrome OLED frames: file parsing for
//! [`Apex2022DisplayCommand::Oled`](crate::devices::hid_reports::Apex2022DisplayCommand::Oled) and
//! [`OnboardImage`](crate::devices::hid_reports::Apex2022DisplayCommand::OnboardImage). The 640 bytes are the
//! image row-major, 16 bytes per row, MSB = leftmost pixel (the PBM `P4` raster layout). From upstream (Ven0m0's
//! main), `[EXPERIMENTAL]` here: tested upstream on `0x1628` (2026-11-10, firmware 1.19.7) with the test pattern (a
//! one-pixel line across the top), a border-and-diagonal image and the image GG itself had sent; not run here.
//!
//! Also which keyboards OpenGG paints, by OLED family ([`oled_family`], [`oled_allowed`]), and the write and
//! hand-back of each family ([`show`], [`release`]).

use crate::{Error, Result};

pub const OLED_WIDTH: usize = 128;
pub const OLED_HEIGHT: usize = 40;
/// One bit per pixel.
pub const OLED_FRAME_LEN: usize = OLED_WIDTH * OLED_HEIGHT / 8;

/// A frame whose first 16 bytes are `0xFF`: a one-pixel line across the top (tested upstream 2026-11-10).
pub fn test_pattern() -> [u8; OLED_FRAME_LEN] {
    let mut frame = [0u8; OLED_FRAME_LEN];
    frame[..16].fill(0xFF);
    frame
}

/// Frame from a file's bytes: exactly [`OLED_FRAME_LEN`] bytes are a raw frame and sent as is; anything else
/// must be a 128x40 binary PBM (`P4`), whose raster already has the board's layout.
pub fn frame_from_file(bytes: &[u8]) -> Result<[u8; OLED_FRAME_LEN]> {
    if let Ok(raw) = bytes.try_into() {
        return Ok(raw);
    }
    parse_pbm(bytes)
}

/// Raster of a binary PBM (`P4`) that must be exactly 128x40. Header comments (`#` to end of line) are allowed.
pub fn parse_pbm(bytes: &[u8]) -> Result<[u8; OLED_FRAME_LEN]> {
    let invalid = |msg: String| Error::InvalidConfig(format!("OLED image: {msg}"));
    let rest = bytes.strip_prefix(b"P4").ok_or_else(|| {
        invalid(format!(
            "expected a binary PBM (P4) file or a raw {OLED_FRAME_LEN}-byte frame, got {} bytes",
            bytes.len()
        ))
    })?;
    let mut pos = 0;
    let mut size = [0usize; 2];
    for field in &mut size {
        loop {
            match rest.get(pos) {
                Some(b) if b.is_ascii_whitespace() => pos += 1,
                Some(b'#') => {
                    while rest.get(pos).is_some_and(|&b| b != b'\n') {
                        pos += 1;
                    }
                }
                _ => break,
            }
        }
        let start = pos;
        while rest.get(pos).is_some_and(u8::is_ascii_digit) {
            pos += 1;
        }
        *field = std::str::from_utf8(&rest[start..pos])
            .ok()
            .and_then(|digits| digits.parse().ok())
            .ok_or_else(|| invalid("malformed PBM header".to_string()))?;
    }
    if size != [OLED_WIDTH, OLED_HEIGHT] {
        return Err(invalid(format!(
            "PBM is {}x{}, the OLED is {OLED_WIDTH}x{OLED_HEIGHT}",
            size[0], size[1]
        )));
    }
    // Exactly one whitespace byte separates the header from the raster.
    if !rest.get(pos).is_some_and(u8::is_ascii_whitespace) {
        return Err(invalid("malformed PBM header".to_string()));
    }
    let raster = &rest[pos + 1..];
    raster.try_into().map_err(|_| {
        invalid(format!(
            "PBM raster is {} bytes, a {OLED_WIDTH}x{OLED_HEIGHT} image has {OLED_FRAME_LEN}",
            raster.len()
        ))
    })
}

/// How a keyboard's OLED takes a picture, from GG's device specifications (GG 125).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OledFamily {
    /// GG's `gamesense_oled_display` (`00 61 <640>`) and `disable_gamesense_oled` (`69`) of `base_apex_legacy`:
    /// the Apex Pro, Apex 7, Apex Pro TKL, Apex 7 TKL, Apex 5, Apex Pro 2024, Apex 5 (2024) and Apex 7 (2024).
    /// Confirmed on the Apex Pro 2024 (`0x1640`) only; `[EXPERIMENTAL]` on the others.
    GameSense,
    /// GG's `oled_direct_write` (`00 1F 81 <640>`) and `oled_reset_direct_write` (`00 1F 82`) of the wired 2022
    /// TKLs: the Apex Pro TKL 2022 (`0x1628`, tested upstream, not here) and the 2024 TKLs `0x1642`, `0x1660`,
    /// `0x1662`. `[EXPERIMENTAL]`.
    DirectWrite,
    /// GG's `oled_direct_write` (`00 <0A | mask> <640>`) and `oled_reset_direct_write` (`00 <0B | mask>`) of the
    /// wireless TKLs, 642-byte feature reports, mask `0x40` through the receiver (`0x1630`, `0x1644`) and `0x00`
    /// over the cable (`0x1632`, `0x1646`). `[EXPERIMENTAL]`, never sent anywhere.
    Wireless,
}

/// The OLED family of a keyboard, from GG 125's specs, or `None` where the keyboard has no screen. The picture's
/// byte layout per model is [`crate::screen::BitmapLayout::for_product_id`].
pub fn oled_family(product_id: u16) -> Option<OledFamily> {
    use crate::devices::product_ids::*;
    match product_id {
        APEX_PRO | APEX_7 | APEX_PRO_TKL | APEX_7_TKL | APEX_5 | APEX_PRO_2024 | APEX_5_2024 | APEX_7_2024 => {
            Some(OledFamily::GameSense)
        }
        APEX_PRO_TKL_2023 | APEX_PRO_TKL_2024 | APEX_PRO_TKL_2024_CYBER | APEX_PRO_TKL_2024_STEEL => {
            Some(OledFamily::DirectWrite)
        }
        APEX_PRO_TKL_2023_WIRELESS
        | APEX_PRO_TKL_2023_WIRELESS_2
        | APEX_PRO_TKL_WIRELESS_2024
        | APEX_PRO_TKL_WIRELESS_2024_DONGLE => Some(OledFamily::Wireless),
        _ => None,
    }
}

/// Whether the keyboard is a wireless receiver (its commands carry the `0x40` mask).
fn through_receiver(product_id: u16) -> bool {
    use crate::devices::product_ids::*;
    matches!(
        product_id,
        APEX_PRO_TKL_2023_WIRELESS_2 | APEX_PRO_TKL_WIRELESS_2024_DONGLE
    )
}

/// Whether OpenGG drives this keyboard's OLED: always on the Apex Pro 2024 (`0x1640`, tested end to end), on the
/// other keyboards with a known OLED family only in unsafe mode (the owner's rule, 2026-12-09: lighting stays
/// available everywhere, the OLED of an inherited keyboard is experimental).
pub fn oled_allowed(product_id: u16) -> bool {
    use crate::devices::whitelist;
    if whitelist::is_tested_keyboard(product_id) {
        return oled_family(product_id).is_some();
    }
    whitelist::unsafe_mode() && whitelist::is_allowed_keyboard(product_id) && oled_family(product_id).is_some()
}

/// The inherited keyboards whose OLED the user chose to drive in this process, by product ID. The tested keyboard
/// needs no choice. Kept in memory only: after a restart, or in a separate daemon, an inherited keyboard is not
/// painted until the user picks an OLED mode or picture for it again.
static CHOSEN: std::sync::Mutex<Vec<u16>> = std::sync::Mutex::new(Vec::new());

/// The user picked an OLED mode or picture with this keyboard selected: the screen writer may paint it (if
/// [`oled_allowed`] holds).
pub fn choose(product_id: u16) {
    if let Ok(mut chosen) = CHOSEN.lock()
        && !chosen.contains(&product_id)
    {
        chosen.push(product_id);
    }
}

/// Forget every choice, and return the keyboards that were chosen (to give their screens back).
pub fn take_chosen() -> Vec<u16> {
    CHOSEN
        .lock()
        .map(|mut chosen| std::mem::take(&mut *chosen))
        .unwrap_or_default()
}

/// Whether the screen writer paints this keyboard now: the tested keyboard whenever its OLED is allowed; an
/// inherited one only when [`oled_allowed`] holds **and** the user chose it ([`choose`]). Unsafe mode alone never
/// starts writing to an untested screen.
pub fn oled_painted(product_id: u16) -> bool {
    if !oled_allowed(product_id) {
        return false;
    }
    crate::devices::whitelist::is_tested_keyboard(product_id)
        || CHOSEN
            .lock()
            .map(|chosen| chosen.contains(&product_id))
            .unwrap_or(false)
}

/// Paint a picture on the whole panel, with the command of the keyboard's family. Volatile: the keyboard drops it
/// when the screen is given back or unplugged. `[EXPERIMENTAL]` on every keyboard but the Apex Pro 2024 (`0x1640`).
/// The picture goes out in the layout GG gives the model ([`crate::screen::BitmapLayout::for_product_id`]).
pub async fn show(
    keyboard: &mut dyn crate::devices::keyboards::Keyboard,
    picture: &crate::screen::ScreenBitmap,
) -> Result<()> {
    use crate::devices::hid_reports::Apex2022DisplayCommand;
    let product_id = keyboard.info().product_id;
    let laid_out = picture.to_layout(crate::screen::BitmapLayout::for_product_id(product_id));
    match oled_family(product_id) {
        Some(OledFamily::GameSense) => keyboard.write_screen_gamesense(picture).await,
        Some(OledFamily::DirectWrite) => keyboard.send_display_command(Apex2022DisplayCommand::Oled(&laid_out)),
        Some(OledFamily::Wireless) => keyboard.send_display_command(Apex2022DisplayCommand::WirelessOled {
            receiver: through_receiver(product_id),
            image: &laid_out,
        }),
        None => Err(Error::DeviceCommunication(
            "this keyboard has no OLED OpenGG can write".to_string(),
        )),
    }
}

/// Give the screen back to the keyboard, which shows its own picture again. `[EXPERIMENTAL]` on every keyboard but
/// the Apex Pro 2024 (`0x1640`).
pub async fn release(keyboard: &mut dyn crate::devices::keyboards::Keyboard) -> Result<()> {
    let product_id = keyboard.info().product_id;
    match oled_family(product_id) {
        Some(OledFamily::GameSense) => keyboard.release_screen().await,
        Some(OledFamily::DirectWrite) => {
            keyboard.send_display_command(crate::devices::hid_reports::Apex2022DisplayCommand::OledReset)
        }
        Some(OledFamily::Wireless) => {
            keyboard.send_display_command(crate::devices::hid_reports::Apex2022DisplayCommand::WirelessOledReset {
                receiver: through_receiver(product_id),
            })
        }
        None => Err(Error::DeviceCommunication(
            "this keyboard has no OLED OpenGG can write".to_string(),
        )),
    }
}

#[cfg(test)]
mod family_tests {
    use super::*;
    use crate::devices::product_ids::*;

    #[test]
    fn families_follow_gg_specs() {
        for pid in [
            APEX_PRO,
            APEX_7,
            APEX_PRO_TKL,
            APEX_7_TKL,
            APEX_5,
            APEX_PRO_2024,
            APEX_5_2024,
            APEX_7_2024,
        ] {
            assert_eq!(oled_family(pid), Some(OledFamily::GameSense), "{pid:#06x}");
        }
        for pid in [
            APEX_PRO_TKL_2023,
            APEX_PRO_TKL_2024,
            APEX_PRO_TKL_2024_CYBER,
            APEX_PRO_TKL_2024_STEEL,
        ] {
            assert_eq!(oled_family(pid), Some(OledFamily::DirectWrite), "{pid:#06x}");
        }
        for pid in [0x1630, 0x1632, 0x1644, 0x1646] {
            assert_eq!(oled_family(pid), Some(OledFamily::Wireless), "{pid:#06x}");
        }
        // No screen.
        for pid in [APEX_PRO_MINI_2024, APEX_PRO_MINI_WIRELESS, APEX_9_TKL, APEX_3, APEX_150] {
            assert_eq!(oled_family(pid), None, "{pid:#06x}");
        }
    }

    #[test]
    fn the_picture_layout_follows_gg_specs() {
        use crate::screen::BitmapLayout::{Horizontal, Vertical};
        for pid in [
            APEX_PRO,
            APEX_7,
            APEX_PRO_TKL,
            APEX_7_TKL,
            APEX_5,
            APEX_PRO_TKL_2023,
            0x1630,
            0x1632,
        ] {
            assert_eq!(
                crate::screen::BitmapLayout::for_product_id(pid),
                Horizontal,
                "{pid:#06x}"
            );
        }
        for pid in [
            APEX_PRO_2024,
            APEX_5_2024,
            APEX_7_2024,
            APEX_PRO_TKL_2024,
            0x1660,
            0x1662,
            0x1644,
            0x1646,
        ] {
            assert_eq!(crate::screen::BitmapLayout::for_product_id(pid), Vertical, "{pid:#06x}");
        }
    }

    #[test]
    fn wireless_oled_frames_carry_the_receiver_mask() {
        use crate::devices::hid_reports::{Apex2022DisplayCommand, HidDeviceType, HidReportBuilder};
        let image = [0xAAu8; 640];
        let mut buf = [0u8; 645];
        for (receiver, op) in [(true, 0x4A), (false, 0x0A)] {
            let size = HidReportBuilder::new(HidDeviceType::Keyboard)
                .build_report(
                    Apex2022DisplayCommand::WirelessOled {
                        receiver,
                        image: &image,
                    },
                    &mut buf,
                )
                .unwrap();
            assert_eq!(size, 642);
            assert_eq!(&buf[..3], &[0x00, op, 0xAA]);
        }
        for (receiver, op) in [(true, 0x4B), (false, 0x0B)] {
            let size = HidReportBuilder::new(HidDeviceType::Keyboard)
                .build_report(Apex2022DisplayCommand::WirelessOledReset { receiver }, &mut buf)
                .unwrap();
            assert_eq!(size, 642);
            assert_eq!(&buf[..3], &[0x00, op, 0x00]);
        }
    }

    #[test]
    fn the_tested_keyboard_has_its_oled_without_unsafe_mode() {
        assert!(oled_allowed(APEX_PRO_2024));
        assert!(oled_painted(APEX_PRO_2024));
        assert!(!oled_allowed(APEX_9_TKL));
        // An inherited keyboard with a screen is not painted unless chosen.
        for pid in [0x1630, 0x1632, 0x1644, 0x1646] {
            assert!(!oled_painted(pid), "{pid:#06x}");
        }
    }

    #[test]
    fn an_inherited_keyboard_is_painted_only_once_chosen() {
        // Unsafe mode is process-wide and other tests flip it, so this checks the choice alone: a keyboard never
        // chosen is never painted, whatever unsafe mode says.
        assert!(!oled_painted(APEX_5_2024));
        choose(APEX_5_2024);
        assert!(take_chosen().contains(&APEX_5_2024));
        assert!(!oled_painted(APEX_5_2024));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Raster with pixels (0,0), (9,0) and (127,39) lit.
    fn three_pixels() -> [u8; OLED_FRAME_LEN] {
        let mut raster = [0u8; OLED_FRAME_LEN];
        raster[0] = 0x80; // (0,0)
        raster[1] = 0x40; // (9,0)
        raster[39 * 16 + 15] = 0x01; // (127,39)
        raster
    }

    fn pbm(header: &str, raster: &[u8]) -> Vec<u8> {
        let mut file = header.as_bytes().to_vec();
        file.extend_from_slice(raster);
        file
    }

    #[test]
    fn frame_from_pbm_with_comment() {
        let file = pbm("P4\n# made by hand\n128 40\n", &three_pixels());
        assert_eq!(frame_from_file(&file).unwrap(), three_pixels());
    }

    #[test]
    fn frame_from_raw_640_bytes_is_sent_as_is() {
        let raw = three_pixels();
        assert_eq!(frame_from_file(&raw).unwrap(), raw);
    }

    #[test]
    fn pbm_rejects_wrong_dimensions() {
        let err = parse_pbm(&pbm("P4 128 32\n", &[0u8; 512])).unwrap_err().to_string();
        assert!(err.contains("128x32"), "{err}");
        assert!(parse_pbm(&pbm("P4 40 128\n", &[0u8; OLED_FRAME_LEN])).is_err());
    }

    #[test]
    fn pbm_rejects_bad_header_and_short_raster() {
        assert!(parse_pbm(&pbm("P1 128 40\n", &[0u8; OLED_FRAME_LEN])).is_err());
        assert!(parse_pbm(b"P4 128").is_err());
        assert!(parse_pbm(&pbm("P4 128 40\n", &[0u8; 639])).is_err());
        assert!(frame_from_file(&[0u8; 639]).is_err());
    }

    #[test]
    fn test_pattern_is_16_lit_bytes() {
        let frame = test_pattern();
        assert!(frame[..16].iter().all(|&b| b == 0xFF));
        assert!(frame[16..].iter().all(|&b| b == 0));
    }
}
