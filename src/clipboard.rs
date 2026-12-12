//! Clipboard images stay in memory until sent as Graph hosted content.

use image::ImageEncoder;
use std::sync::Arc;

/// Leave room for base64 inside Graph's 4 MiB hosted-content request.
pub const MAX_BYTES: usize = 3 * 1024 * 1024 - 64 * 1024;
const MAX_PIXELS: usize = 16 * 1024 * 1024;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct InlineImage {
    pub png: Arc<[u8]>,
    pub width: u32,
    pub height: u32,
    uri: String,
}

impl InlineImage {
    #[cfg(not(feature = "legacy"))]
    pub(crate) fn uri_ref(&self) -> &str {
        &self.uri
    }
    pub fn uri(&self) -> String {
        self.uri.clone()
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum PasteSource {
    /// Explicit image-only toolbar action or a legacy paste.
    Clipboard,
    /// Reuse the editor's exact clipboard contents, even if they change later.
    #[cfg(not(feature = "legacy"))]
    Snapshot(rune::ClipboardImage),
}

/// Called on a blocking backend task, only in response to Paste.
pub fn read_image(source: PasteSource) -> Result<Option<InlineImage>, &'static str> {
    match source {
        PasteSource::Clipboard => {}
        #[cfg(not(feature = "legacy"))]
        PasteSource::Snapshot(image) => {
            // Rune checks the PNG header only. Validate before allocating, and
            // transmit just the pixels, without any clipboard metadata.
            let (w, h) = image.size();
            if u64::from(w) * u64::from(h) > MAX_PIXELS as u64 {
                return Err("The image is too large. Attach it as a file instead.");
            }
            let rgba = image::load_from_memory_with_format(image.png(), image::ImageFormat::Png)
                .map_err(|_| "The clipboard image could not be decoded. Copy it again.")?
                .into_rgba8();
            return encode_rgba(w as usize, h as usize, &rgba).map(Some);
        }
    }
    let mut clipboard = arboard::Clipboard::new().map_err(|_| "The clipboard is unavailable.")?;
    match clipboard.get_image() {
        Ok(image) => encode_rgba(image.width, image.height, &image.bytes).map(Some),
        Err(arboard::Error::ContentNotAvailable) => Ok(None),
        Err(_) => Err("The clipboard image could not be read. Copy it again and retry."),
    }
}

pub fn encode_rgba(width: usize, height: usize, rgba: &[u8]) -> Result<InlineImage, &'static str> {
    let pixels = width
        .checked_mul(height)
        .filter(|n| *n > 0 && *n <= MAX_PIXELS)
        .ok_or("The image is too large. Attach it as a file instead.")?;
    if rgba.len() != pixels * 4 {
        return Err("The clipboard image is incomplete. Copy it again.");
    }
    let mut png = Vec::new();
    image::codecs::png::PngEncoder::new(&mut png)
        .write_image(
            rgba,
            width as u32,
            height as u32,
            image::ExtendedColorType::Rgba8,
        )
        .map_err(|_| "The clipboard image could not be encoded.")?;
    if png.len() > MAX_BYTES {
        return Err("The image is too large. Attach it as a file instead.");
    }
    use sha2::{Digest, Sha256};
    let hex: String = Sha256::digest(&png)
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect();
    Ok(InlineImage {
        png: png.into(),
        width: width as u32,
        height: height as u32,
        uri: format!("bytes://pasted-{hex}.png"),
    })
}

/// egui-winit consumes Cmd/Ctrl+V even when no text exists. Its key release
/// still arrives. Turn that into a paste request, without duplicating a
/// text paste already reported on key down.
#[cfg(feature = "legacy")]
#[derive(Default)]
pub struct PasteInput {
    reported: bool,
    command: bool,
}

#[cfg(feature = "legacy")]
impl PasteInput {
    pub fn prepare(&mut self, input: &mut egui::RawInput) {
        let pasted = input
            .events
            .iter()
            .any(|e| matches!(e, egui::Event::Paste(_)));
        let mut image_paste = false;
        for event in &input.events {
            match event {
                egui::Event::ModifiersChanged(modifiers) => {
                    if self.command != modifiers.command {
                        // Menu pastes have no matching V release. A new
                        // shortcut must not inherit their reported state.
                        self.reported = false;
                    }
                    self.command = modifiers.command;
                }
                egui::Event::Paste(_) => self.reported = true,
                egui::Event::Key {
                    key: egui::Key::V,
                    pressed: false,
                    modifiers,
                    ..
                } if modifiers.command => {
                    image_paste |= !self.reported && !pasted;
                    self.reported = false;
                }
                egui::Event::WindowFocused(false) => *self = Self::default(),
                _ => {}
            }
        }
        if image_paste {
            input.events.push(egui::Event::Paste(String::new()));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    #[cfg(not(feature = "legacy"))]
    fn reject_corrupt_or_oversized_clipboard_snapshots() {
        let image = rune::ClipboardImage::from_rgba(1, 1, &[1, 2, 3, 4]).unwrap();
        let header = &image.png()[..24];
        assert!(
            read_image(PasteSource::Snapshot(
                rune::ClipboardImage::from_png(header).unwrap()
            ))
            .is_err()
        );
        let mut large = header.to_vec();
        large[16..20].copy_from_slice(&8192u32.to_be_bytes());
        large[20..24].copy_from_slice(&4096u32.to_be_bytes());
        let snapshot = rune::ClipboardImage::from_png(large).unwrap();
        assert!(
            read_image(PasteSource::Snapshot(snapshot))
                .unwrap_err()
                .contains("too large")
        );
    }

    #[test]
    fn rgba_is_encoded_as_a_real_png_and_invalid_sizes_are_rejected() {
        let image = encode_rgba(1, 1, &[10, 20, 30, 255]).unwrap();
        let decoded = image::load_from_memory(&image.png).unwrap().to_rgba8();
        assert_eq!(decoded.as_raw(), &[10, 20, 30, 255]);
        assert!(encode_rgba(usize::MAX, 2, &[]).is_err());
        assert!(encode_rgba(1, 1, &[]).is_err());
    }

    #[test]
    #[cfg(feature = "legacy")]
    fn image_only_paste_is_reported_and_text_paste_is_not_duplicated() {
        let release = egui::Event::Key {
            key: egui::Key::V,
            physical_key: None,
            pressed: false,
            repeat: false,
            modifiers: egui::Modifiers::COMMAND,
        };
        let mut bridge = PasteInput::default();
        let mut input = egui::RawInput {
            events: vec![release.clone()],
            ..Default::default()
        };
        bridge.prepare(&mut input);
        assert!(matches!(input.events.last(), Some(egui::Event::Paste(text)) if text.is_empty()));
        let mut down = egui::RawInput {
            events: vec![
                egui::Event::ModifiersChanged(egui::Modifiers::COMMAND),
                egui::Event::Paste("text".into()),
            ],
            ..Default::default()
        };
        bridge.prepare(&mut down);
        let mut up = egui::RawInput {
            events: vec![release],
            ..Default::default()
        };
        bridge.prepare(&mut up);
        assert_eq!(up.events.len(), 1);
    }

    #[test]
    #[cfg(feature = "legacy")]
    fn menu_paste_does_not_suppress_the_next_image_only_shortcut() {
        let mut bridge = PasteInput::default();
        let mut menu = egui::RawInput {
            events: vec![egui::Event::Paste("text".into())],
            ..Default::default()
        };
        bridge.prepare(&mut menu);
        let release = egui::Event::Key {
            key: egui::Key::V,
            physical_key: None,
            pressed: false,
            repeat: false,
            modifiers: egui::Modifiers::COMMAND,
        };
        let mut up = egui::RawInput {
            events: vec![
                egui::Event::ModifiersChanged(egui::Modifiers::COMMAND),
                release.clone(),
            ],
            ..Default::default()
        };
        bridge.prepare(&mut up);
        assert!(matches!(up.events.last(), Some(egui::Event::Paste(text)) if text.is_empty()));

        let mut same_frame = egui::RawInput {
            events: vec![egui::Event::Paste("text".into()), release],
            ..Default::default()
        };
        bridge.prepare(&mut same_frame);
        assert_eq!(same_frame.events.len(), 2);
    }
}
