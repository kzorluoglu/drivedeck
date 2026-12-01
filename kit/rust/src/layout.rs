//! `kit/layout.json`: screen zones, size classes, design tokens and driving rules. In the car the host
//! mounts the car's file at `DRIVEDECK_LAYOUT`, so apps follow the platform, the copy built into the
//! kit is only the fallback.

use std::collections::HashMap;
use std::sync::OnceLock;

use serde::Deserialize;

const BUILT_IN: &str = include_str!("../../layout.json");

#[derive(Deserialize, Clone, Copy, Debug)]
pub struct Rect {
    pub x: f32,
    pub y: f32,
    pub width: f32,
    pub height: f32,
}

#[derive(Deserialize, Clone, Copy, Debug)]
pub struct Size {
    pub width: f32,
    pub height: f32,
}

#[derive(Deserialize, Clone, Debug)]
#[serde(rename_all = "camelCase")]
pub struct AppWindow {
    pub margin: f32,
    pub header_height: f32,
    pub radius: f32,
}

#[derive(Deserialize, Clone, Debug)]
#[serde(rename_all = "camelCase")]
pub struct SizeClass {
    pub zone: String,
    #[serde(default)]
    pub frame: bool,
    #[serde(default)]
    pub fraction: Option<f32>,
    #[serde(default)]
    pub align: Option<String>,
    #[serde(default)]
    pub parked_only: bool,
}

#[derive(Deserialize, Clone, Debug)]
#[serde(rename_all = "camelCase")]
pub struct Colors {
    pub background: String,
    pub surface: String,
    pub surface_raised: String,
    pub text: String,
    pub text_muted: String,
    pub accent: String,
    pub danger: String,
    pub success: String,
    pub focus: String,
}

#[derive(Deserialize, Clone, Debug)]
pub struct Fonts {
    pub family: String,
    pub title: f32,
    pub body: f32,
    pub caption: f32,
}

#[derive(Deserialize, Clone, Debug)]
pub struct Space {
    pub xs: f32,
    pub s: f32,
    pub m: f32,
    pub l: f32,
    pub xl: f32,
}

#[derive(Deserialize, Clone, Debug)]
pub struct Radius {
    pub s: f32,
    pub m: f32,
    pub pill: f32,
}

#[derive(Deserialize, Clone, Debug)]
#[serde(rename_all = "camelCase")]
pub struct Tokens {
    pub color: Colors,
    pub font: Fonts,
    pub space: Space,
    pub radius: Radius,
    pub control_height: f32,
}

#[derive(Deserialize, Clone, Debug)]
#[serde(rename_all = "camelCase")]
pub struct WhileDriving {
    pub max_list_items: usize,
    pub text_input: bool,
    pub video: bool,
}

#[derive(Deserialize, Clone, Debug)]
#[serde(rename_all = "camelCase")]
pub struct Rules {
    pub min_touch_target: f32,
    pub min_font_size: f32,
    pub while_driving: WhileDriving,
}

#[derive(Deserialize, Clone, Debug)]
#[serde(rename_all = "camelCase")]
pub struct Layout {
    pub screen: Size,
    pub zones: HashMap<String, Rect>,
    pub app_window: AppWindow,
    pub size_classes: HashMap<String, SizeClass>,
    pub tokens: Tokens,
    pub rules: Rules,
}

impl Layout {
    /// Size of the app area for a size class, the window size when the app runs on its own.
    pub fn app_size(&self, size_class: &str) -> Size {
        let Some(class) = self.size_classes.get(size_class).or_else(|| self.size_classes.get("regular")) else {
            return self.screen;
        };
        let zone = self.zones.get(&class.zone).copied().unwrap_or(Rect {
            x: 0.0,
            y: 0.0,
            width: self.screen.width,
            height: self.screen.height,
        });
        let width = zone.width * class.fraction.unwrap_or(1.0);
        if !class.frame {
            return Size { width, height: zone.height };
        }
        let margin = self.app_window.margin;
        Size {
            width: width - 2.0 * margin,
            height: zone.height - 2.0 * margin - self.app_window.header_height,
        }
    }
}

/// The layout of this car (or the built-in one).
pub fn layout() -> &'static Layout {
    static LAYOUT: OnceLock<Layout> = OnceLock::new();
    LAYOUT.get_or_init(|| {
        std::env::var("DRIVEDECK_LAYOUT")
            .ok()
            .and_then(|path| std::fs::read_to_string(path).ok())
            .and_then(|text| serde_json::from_str(&text).ok())
            .unwrap_or_else(|| serde_json::from_str(BUILT_IN).expect("built-in layout.json"))
    })
}

/// `#rrggbb` to an iced color.
pub fn color(hex: &str) -> iced::Color {
    let hex = hex.trim_start_matches('#');
    let channel = |i: usize| u8::from_str_radix(hex.get(i..i + 2).unwrap_or("00"), 16).unwrap_or(0);
    iced::Color::from_rgb8(channel(0), channel(2), channel(4))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn built_in_layout_parses_and_sizes() {
        let layout: Layout = serde_json::from_str(BUILT_IN).unwrap();
        let regular = layout.app_size("regular");
        assert_eq!(regular.width, 1920.0 - 28.0);
        assert_eq!(regular.height, 626.0 - 28.0 - 64.0);
        assert_eq!(layout.app_size("full").height, 720.0);
        assert_eq!(color("#3e6ae1"), iced::Color::from_rgb8(0x3e, 0x6a, 0xe1));
    }
}
