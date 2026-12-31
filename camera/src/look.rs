//! Every setting of the picture. The window edits this as plain data, the same way it edits the sound.
use serde::{Deserialize, Serialize};

macro_rules! group { ($(#[$m:meta])* $name:ident { $($(#[$fm:meta])* $f:ident : $t:ty = $d:expr),* $(,)? }) => {
    $(#[$m])* #[derive(Clone, Debug, PartialEq, Serialize, Deserialize)] #[serde(default, rename_all = "camelCase")]
    pub struct $name { $($(#[$fm])* pub $f: $t),* }
    impl Default for $name { fn default() -> Self { Self { $($f: $d),* } } }
} }
group!(/// Grain, color blotches and compression squares.
    Clean { on: bool = true, amount: f32 = 0.7, trail: f32 = 0.6, blocks: f32 = 0.5 });
group!(Detail { on: bool = true, amount: f32 = 0.5, fine: f32 = 0.5 });
group!(Skin { on: bool = true, amount: f32 = 0.35 });
group!(Light { on: bool = true, amount: f32 = 0.7, brightness: f32 = 0.0, face: f32 = 0.25 });
group!(White { on: bool = true, amount: f32 = 0.8, warmth: f32 = 0.0, tint: f32 = 0.0 });
group!(/// Background blur that behaves like a wide lens.
    Blur { on: bool = true, amount: f32 = 0.45, glow: f32 = 0.5, depth: f32 = 0.7, edge: f32 = 0.5 });
group!(Room { on: bool = true, dim: f32 = 0.2, color: f32 = 0.0 });
group!(Color { on: bool = true, look: String = "clean".into(), amount: f32 = 0.7, contrast: f32 = 0.35, saturation: f32 = 0.15 });
group!(Lens { on: bool = true, bloom: f32 = 0.2, vignette: f32 = 0.2, grain: f32 = 0.08 });
group!(Smooth { on: bool = false });
group!(/// Redraws the face with a slower model when the other app takes 4K.
    Face { on: bool = true });
group!(Framing { on: bool = false, follow: bool = true, zoom: f32 = 1.3, x: f32 = 0.0, y: f32 = 0.0, speed: f32 = 0.4 });
group!(Look { strength: f32 = 1.0, mirror: bool = false, clean: Clean = Clean::default(), detail: Detail = Detail::default(), skin: Skin = Skin::default(), light: Light = Light::default(), white: White = White::default(),
    blur: Blur = Blur::default(), room: Room = Room::default(), color: Color = Color::default(), lens: Lens = Lens::default(), smooth: Smooth = Smooth::default(), face: Face = Face::default(), framing: Framing = Framing::default() });

impl Look {
    /// Whatever arrives, from an old file or a typed number, ends up inside the working range.
    pub fn sanitized(mut self) -> Self {
        let u = |v: &mut f32| *v = if v.is_finite() { v.clamp(0.0, 1.0) } else { 0.0 }; let s = |v: &mut f32| *v = if v.is_finite() { v.clamp(-1.0, 1.0) } else { 0.0 };
        for v in [&mut self.strength, &mut self.clean.amount, &mut self.clean.trail, &mut self.clean.blocks, &mut self.detail.amount, &mut self.detail.fine, &mut self.skin.amount, &mut self.light.amount, &mut self.light.face, &mut self.white.amount,
            &mut self.blur.amount, &mut self.blur.glow, &mut self.blur.depth, &mut self.blur.edge, &mut self.room.dim, &mut self.room.color, &mut self.color.amount, &mut self.lens.bloom, &mut self.lens.vignette, &mut self.lens.grain, &mut self.framing.speed] { u(v); }
        for v in [&mut self.light.brightness, &mut self.white.warmth, &mut self.white.tint, &mut self.color.contrast, &mut self.color.saturation, &mut self.framing.x, &mut self.framing.y] { s(v); }
        self.framing.zoom = if self.framing.zoom.is_finite() { self.framing.zoom.clamp(1.0, 3.0) } else { 1.0 };
        if !GRADES.iter().any(|g| g.0 == self.color.look) { self.color.look = "clean".into(); }
        self
    }
    /// Whether the picture has to know where the person is.
    pub fn needs_person(&self) -> bool { self.strength > 0.0 && ((self.blur.on && self.blur.amount > 0.0) || (self.room.on && (self.room.dim > 0.0 || self.room.color > 0.0)) || (self.light.on && (self.light.face > 0.0 || self.light.amount > 0.0)) || (self.skin.on && self.skin.amount > 0.0) || (self.framing.on && self.framing.follow)) }
    pub fn needs_depth(&self) -> bool { self.strength > 0.0 && self.blur.on && self.blur.amount > 0.0 && self.blur.depth > 0.0 }
}

/// Shadow tint, highlight tint, saturation, extra contrast, black lift.
pub const GRADES: [(&str, [f32; 3], [f32; 3], f32, f32, f32); 6] = [
    ("clean", [0.0, 0.0, 0.0], [0.0, 0.0, 0.0], 1.0, 0.0, 0.0),
    ("warm", [0.004, -0.002, -0.006], [0.030, 0.008, -0.030], 1.04, 0.08, 0.004),
    ("cinema", [-0.016, 0.004, 0.018], [0.030, 0.006, -0.026], 0.96, 0.22, 0.006),
    ("film", [0.004, 0.006, 0.014], [0.022, 0.010, -0.016], 0.88, 0.10, 0.022),
    ("cool", [-0.008, 0.0, 0.012], [-0.010, 0.002, 0.016], 0.95, 0.12, 0.0),
    ("mono", [0.0, 0.0, 0.0], [0.0, 0.0, 0.0], 0.0, 0.25, 0.008),
];

pub struct Preset { pub id: &'static str, pub name: &'static str, pub about: &'static str, pub look: Look }
pub fn presets() -> Vec<Preset> {
    let base = Look::default();
    let p = |id, name, about, f: &dyn Fn(&mut Look)| { let mut l = base.clone(); f(&mut l); Preset { id, name, about, look: l } };
    vec![
        p("dslr", "DSLR", "Clean, sharp and a softly blurred room, like a fast portrait lens.", &|_| {}),
        p("natural", "Natural", "Fixes the picture and leaves the room as it is.", &|l| { l.blur.on = false; l.room.on = false; l.lens.on = false; l.color.contrast = 0.15; l.skin.amount = 0.2; }),
        p("cinema", "Cinema", "Deeper contrast, teal shadows, warm skin and a strong blur.", &|l| { l.blur.amount = 0.7; l.blur.glow = 0.7; l.room.dim = 0.4; l.color.look = "cinema".into(); l.color.amount = 1.0; l.color.contrast = 0.5; l.lens.vignette = 0.4; l.lens.grain = 0.2; l.lens.bloom = 0.35; }),
        p("bright", "Bright and clean", "Light, fresh and even, for talking and tutorials.", &|l| { l.light.brightness = 0.3; l.light.face = 0.4; l.room.dim = 0.0; l.color.contrast = 0.2; l.lens.vignette = 0.0; l.lens.grain = 0.0; l.blur.amount = 0.3; }),
        p("night", "Night stream", "For dark rooms lit by a screen. Cleans harder and keeps the mood.", &|l| { l.clean.amount = 0.95; l.clean.trail = 0.8; l.white.amount = 0.5; l.light.face = 0.45; l.light.amount = 0.6; l.detail.amount = 0.35; l.room.dim = 0.25; }),
    ]
}
