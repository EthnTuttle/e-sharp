use eframe::egui::Color32;
use crate::types::{Tier, TierPalette};

pub fn tier_color(tier: Tier) -> TierPalette {
    match tier {
        Tier::Iron => TierPalette {
            base: Color32::from_rgb(139, 90, 60),
            glow: Color32::from_rgba_premultiplied(180, 110, 70, 200),
            dim: Color32::from_rgba_premultiplied(90, 60, 40, 120),
        },
        Tier::Bronze => TierPalette {
            base: Color32::from_rgb(205, 150, 50),
            glow: Color32::from_rgba_premultiplied(230, 170, 60, 220),
            dim: Color32::from_rgba_premultiplied(150, 100, 35, 120),
        },
        Tier::Silver => TierPalette {
            base: Color32::from_rgb(192, 210, 225),
            glow: Color32::from_rgba_premultiplied(220, 235, 250, 230),
            dim: Color32::from_rgba_premultiplied(140, 155, 170, 120),
        },
        Tier::Gold => TierPalette {
            base: Color32::from_rgb(255, 215, 0),
            glow: Color32::from_rgba_premultiplied(255, 235, 60, 240),
            dim: Color32::from_rgba_premultiplied(180, 150, 0, 120),
        },
        Tier::Platinum => TierPalette {
            base: Color32::from_rgb(200, 220, 240),
            glow: Color32::from_rgba_premultiplied(230, 240, 255, 240),
            dim: Color32::from_rgba_premultiplied(150, 170, 190, 130),
        },
        Tier::Ruby => TierPalette {
            base: Color32::from_rgb(220, 20, 60),
            glow: Color32::from_rgba_premultiplied(240, 50, 80, 240),
            dim: Color32::from_rgba_premultiplied(160, 15, 45, 130),
        },
        Tier::Firstfruit => TierPalette {
            base: Color32::from_rgb(255, 140, 0),
            glow: Color32::from_rgba_premultiplied(255, 160, 30, 240),
            dim: Color32::from_rgba_premultiplied(180, 100, 0, 130),
        },
    }
}

pub fn lerp_color(a: Color32, b: Color32, t: f32) -> Color32 {
    let t = t.clamp(0.0, 1.0);
    Color32::from_rgba_premultiplied(
        (a.r() as f32 + (b.r() as f32 - a.r() as f32) * t) as u8,
        (a.g() as f32 + (b.g() as f32 - a.g() as f32) * t) as u8,
        (a.b() as f32 + (b.b() as f32 - a.b() as f32) * t) as u8,
        (a.a() as f32 + (b.a() as f32 - a.a() as f32) * t) as u8,
    )
}
