//! Vector icons: Remix Icon 4.5.0 (Apache License 2.0, `assets/icons/LICENSE-remixicon`)
//! a few of Lucide's (ISC) and some plain ones drawn for this project (`own-*.svg`), built into the binary and rasterized with
//! NanoSVG, as EmulationStation does. They are drawn as a mask in the colour of
//! the text next to them.

/// The icons the menus use.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Svg {
    Settings,
    System,
    Gamepad,
    BookOpen,
    Refresh,
    Power,
    Close,
    Moon,
    Keyboard,
    Skip,
    ArrowUp,
    Delete,
    Download,
    Play,
    Info,
    Save,
    History,
    Disc,
    Restart,
    Wifi,
    Volume,
    Check,
    Camera,
    Bluetooth,
    Monitor,
    Search,
    Filter,
    Star,
    Shuffle,
    List,
    Edit,
    Image,
    Globe,
    Palette,
}

macro_rules! icon {
    ($file:literal) => {
        include_str!(concat!("../assets/icons/", $file, ".svg"))
    };
}

impl Svg {
    fn source(self) -> &'static str {
        match self {
            Svg::Settings => icon!("settings"),
            Svg::System => icon!("system"),
            Svg::Gamepad => icon!("gamepad-2"),
            Svg::BookOpen => icon!("book-open"),
            Svg::Refresh => icon!("reset-right-line"),
            Svg::Power => icon!("shut-down-line"),
            Svg::Close => icon!("close-line"),
            Svg::Moon => icon!("moon-line"),
            Svg::Keyboard => icon!("keyboard"),
            Svg::Skip => icon!("skip-right-line"),
            Svg::ArrowUp => icon!("arrow-up-line"),
            Svg::Delete => icon!("delete-back-2-line"),
            Svg::Download => icon!("download-line"),
            Svg::Play => icon!("play-large-line"),
            Svg::Info => icon!("information-line"),
            Svg::Save => icon!("save-line"),
            Svg::History => icon!("history-line"),
            Svg::Disc => icon!("disc-3"),
            Svg::Restart => icon!("reset-left-line"),
            Svg::Wifi => icon!("signal-wifi-high-line"),
            Svg::Volume => icon!("volume-up-line"),
            Svg::Check => icon!("check-line"),
            Svg::Camera => icon!("camera-line"),
            Svg::Bluetooth => icon!("own-bluetooth"),
            Svg::Monitor => icon!("own-monitor"),
            Svg::Search => icon!("own-search"),
            Svg::Filter => icon!("own-filter"),
            Svg::Star => icon!("own-star"),
            Svg::Shuffle => icon!("own-shuffle"),
            Svg::List => icon!("own-list"),
            Svg::Edit => icon!("own-edit"),
            Svg::Image => icon!("own-image"),
            Svg::Globe => icon!("own-globe"),
            Svg::Palette => icon!("own-palette"),
        }
    }

    /// RGBA pixels of the icon in a `px`×`px` square: white, with the shape in the alpha.
    pub fn render(self, px: u32) -> Option<Vec<u8>> {
        // NanoSVG has no `currentColor`: the mask is white and tinted when drawn.
        let source = self.source().replace("currentColor", "#ffffff");
        let image = nsvg::parse_str(&source, nsvg::Units::Pixel, 96.0).ok()?;
        let side = image.width().max(image.height()).max(1.0);
        let scale = px as f32 / side;
        let (w, h, rgba) = image.rasterize_to_raw_rgba(scale).ok()?;
        // Center it in the square, whatever the icon's own proportions.
        let mut out = vec![0u8; (px * px * 4) as usize];
        let (ox, oy) = ((px.saturating_sub(w)) / 2, (px.saturating_sub(h)) / 2);
        for y in 0..h.min(px) {
            for x in 0..w.min(px) {
                let a = rgba[((y * w + x) * 4 + 3) as usize];
                let at = (((y + oy) * px + x + ox) * 4) as usize;
                out[at..at + 4].copy_from_slice(&[255, 255, 255, a]);
            }
        }
        Some(out)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn icons_rasterize_to_a_shape() {
        let px = 48;
        let pixels = Svg::Info.render(px).expect("renders");
        assert_eq!(pixels.len(), (px * px * 4) as usize);
        let opaque = pixels.chunks_exact(4).filter(|p| p[3] > 200).count();
        assert!(opaque > 100 && opaque < (px * px) as usize / 2, "a ring and glyph, not a blank or a block: {opaque}");
        // The Lucide-derived ones (strokes turned into shapes) draw too.
        assert!(Svg::Settings.render(32).is_some_and(|p| p.chunks_exact(4).any(|a| a[3] > 200)));
    }
}
