//! Conversions between stored stroke colours and egui colours.

use egui::Color32;
use wb_core::Rgba;

/// Builds an egui colour from unmultiplied stroke channels.
pub(crate) fn to_color32(Rgba([r, g, b, a]): Rgba) -> Color32 {
    Color32::from_rgba_unmultiplied(r, g, b, a)
}

/// Converts an egui colour back to unmultiplied stroke channels.
pub(crate) fn from_color32(color: Color32) -> Rgba {
    Rgba(color.to_srgba_unmultiplied())
}

// These crate-private conversions cannot be tested through the public API.
#[cfg(test)]
mod tests {
    use super::{from_color32, to_color32};
    use egui::Color32;
    use wb_core::Rgba;

    #[test]
    fn an_opaque_colour_keeps_its_channels() {
        assert_eq!(
            to_color32(Rgba([220, 40, 40, 255])),
            Color32::from_rgb(220, 40, 40)
        );
    }

    #[test]
    fn a_translucent_colour_is_taken_as_unmultiplied() {
        assert_eq!(
            to_color32(Rgba([200, 100, 50, 128])),
            Color32::from_rgba_unmultiplied(200, 100, 50, 128)
        );
    }

    #[test]
    fn a_colour_comes_back_unchanged() {
        let colour = Rgba([30, 90, 220, 255]);
        assert_eq!(from_color32(to_color32(colour)), colour);
    }
}
