//! Drawing the overlay into plain memory.
use crate::surface::{FOOT, HEIGHT, WIDTH, pixels};
use crate::text::{Line, Text, Weight};
use crate::{BARS, Hud, Motion};

/// 0xRRGGBB. The same yellow and ink as the dashboard's theme.
const YELLOW: u32 = 0xFFC800;
const YELLOW_EDGE: u32 = 0xB88F00;
const INK: u32 = 0x15171A;
const INK_EDGE: u32 = 0x3A3D42;
const WHITE: u32 = 0xFFFFFF;

const CAPSULE: f32 = 40.;
const BAR: f32 = 4.;
const BAR_GAP: f32 = 3.;
const TEXT: f32 = 15.;

/// Pixels as display servers take them: 0xAARRGGBB, the colors already
/// multiplied by the alpha.
pub struct Canvas {
    pub width: usize,
    pub height: usize,
    pub pixels: Vec<u32>,
    scale: f32,
    /// How much of everything drawn shows, for the entrance.
    opacity: f32,
}

#[derive(Clone, Copy)]
struct Box2 {
    x: f32,
    y: f32,
    w: f32,
    h: f32,
}

impl Box2 {
    /// How far outside the box, its corners rounded by *radius*, a point is.
    fn distance(self, radius: f32, x: f32, y: f32) -> f32 {
        let dx = (x - self.x - self.w / 2.).abs() - self.w / 2. + radius;
        let dy = (y - self.y - self.h / 2.).abs() - self.h / 2. + radius;
        dx.max(0.).hypot(dy.max(0.)) + dx.max(dy).min(0.) - radius
    }

    fn inset(self, by: f32) -> Self {
        Self {
            x: self.x + by,
            y: self.y + by,
            w: self.w - 2. * by,
            h: self.h - 2. * by,
        }
    }
}

impl Canvas {
    fn new(scale: f32, opacity: f32) -> Self {
        let (width, height) = pixels(scale);
        Self {
            width,
            height,
            pixels: vec![0; width * height],
            scale,
            opacity,
        }
    }

    /// Lay *color* over a pixel.
    pub fn blend(&mut self, x: i32, y: i32, color: u32, alpha: f32) {
        let (Ok(x), Ok(y)) = (usize::try_from(x), usize::try_from(y)) else {
            return;
        };
        let alpha = (alpha * self.opacity).clamp(0., 1.);
        if x >= self.width || y >= self.height || alpha <= 0. {
            return;
        }
        let under = &mut self.pixels[y * self.width + x];
        let mix = |shift: u32, over: f32| {
            let below = ((*under >> shift) & 0xFF) as f32;
            ((over * alpha + below * (1. - alpha)).round() as u32) << shift
        };
        let part = |shift: u32| ((color >> shift) & 0xFF) as f32;
        *under = mix(24, 255.) | mix(16, part(16)) | mix(8, part(8)) | mix(0, part(0));
    }

    /// Fill where *cover*, given a point of the design, says how much.
    fn shade(&mut self, area: Box2, color: u32, cover: impl Fn(f32, f32) -> f32) {
        let s = self.scale;
        for y in (area.y * s).floor() as i32..((area.y + area.h) * s).ceil() as i32 {
            for x in (area.x * s).floor() as i32..((area.x + area.w) * s).ceil() as i32 {
                let alpha = cover((x as f32 + 0.5) / s, (y as f32 + 0.5) / s);
                self.blend(x, y, color, alpha);
            }
        }
    }

    fn fill(&mut self, shape: Box2, radius: f32, color: u32, alpha: f32) {
        let s = self.scale;
        self.shade(shape, color, |x, y| {
            alpha * (0.5 - shape.distance(radius, x, y) * s).clamp(0., 1.)
        });
    }

    /// A filled box with a hairline that keeps its outline on a background of
    /// its own color, and a soft shadow.
    fn panel(&mut self, shape: Box2, radius: f32, fill: u32, edge: u32) {
        const BLUR: f32 = 9.;
        let fallen = Box2 {
            y: shape.y + 3.,
            ..shape
        };
        self.shade(fallen.inset(-BLUR), 0, |x, y| {
            let near = (1. - (fallen.distance(radius, x, y) / BLUR).max(0.)).clamp(0., 1.);
            0.16 * near * near
        });
        self.fill(shape, radius, edge, 1.);
        self.fill(shape.inset(1.), radius - 1., fill, 1.);
    }

    fn write(&mut self, line: &mut Line, text: &mut Text, x: f32, y: f32, color: u32) {
        let (left, top) = ((x * self.scale).round(), (y * self.scale).round());
        text.draw(line, |x, y, alpha| {
            self.blend(left as i32 + x, top as i32 + y, color, alpha);
        });
    }
}

/// How bright a dot is, for a glow that crosses all of them once a cycle.
fn glow(time: f32, place: f32) -> f32 {
    let behind = (time * 1.6 - place).clamp(0., 0.6) / 0.6;
    0.4 + 0.6 * (behind * std::f32::consts::PI).sin()
}

pub fn draw(hud: &Hud, motion: Motion, scale: f32, text: &mut Text) -> Canvas {
    let entrance = motion.entrance.map_or(1., |time| 1. - (1. - time).powi(5));
    let mut canvas = Canvas::new(scale, entrance);
    let foot = HEIGHT - FOOT + 8. * (1. - entrance);

    // Yellow only while the microphone is live.
    let (fill, edge, ink) = if hud.processing {
        (INK, INK_EDGE, WHITE)
    } else {
        (YELLOW, YELLOW_EDGE, INK)
    };
    let mut label = hud
        .instruction
        .then(|| text.line("Command", Weight::SemiBold, TEXT, None, scale));
    let bars = BARS as f32 * (BAR + BAR_GAP) - BAR_GAP;
    let inside = bars + label.as_ref().map_or(0., |label| 12. + label.width);
    let capsule = Box2 {
        x: (WIDTH - inside) / 2. - 18.,
        y: foot - CAPSULE,
        w: inside + 36.,
        h: CAPSULE,
    };
    canvas.panel(capsule, CAPSULE / 2., fill, edge);
    let middle = capsule.y + CAPSULE / 2.;
    for (index, level) in hud.levels.iter().enumerate() {
        let (tall, alpha) = if hud.processing {
            // A glow passing over the resting dots, left to right.
            let place = index as f32 / BARS as f32;
            let time = motion.finishing.map(|time| (time / 1.4).fract());
            (BAR, time.map_or(0.7, |time| glow(time, place)))
        } else {
            (BAR + level * 18., 1.)
        };
        let bar = Box2 {
            x: capsule.x + 18. + index as f32 * (BAR + BAR_GAP),
            y: middle - tall / 2.,
            w: BAR,
            h: tall,
        };
        canvas.fill(bar, BAR / 2., ink, alpha);
    }
    if let Some(label) = &mut label {
        let x = capsule.x + 18. + bars + 12.;
        canvas.write(label, text, x, middle - label.height / 2., ink);
    }

    if !hud.draft.is_empty() {
        let mut draft = text.line(&hud.draft, Weight::Regular, TEXT, Some(362.), scale);
        let card = Box2 {
            x: (WIDTH - draft.width) / 2. - 14.,
            y: capsule.y - 8. - draft.height - 16.,
            w: draft.width + 28.,
            h: draft.height + 16.,
        };
        canvas.panel(card, 12., INK, INK_EDGE);
        canvas.write(&mut draft, text, card.x + 14., card.y + 8., WHITE);
    }
    canvas
}

#[cfg(test)]
mod tests {
    use super::*;

    fn at(canvas: &Canvas, x: f32, y: f32) -> u32 {
        let place = |v: f32| (v * canvas.scale) as usize;
        canvas.pixels[place(y) * canvas.width + place(x)]
    }

    fn show(hud: &Hud, motion: Motion, scale: f32) -> Canvas {
        draw(hud, motion, scale, &mut Text::default())
    }

    /// Inside the capsule's left end, clear of the bars.
    const FILL: (f32, f32) = (150., HEIGHT - FOOT - 20.);

    #[test]
    fn yellow_means_the_microphone_is_on() {
        for scale in [1., 1.25, 2.] {
            let mut hud = Hud::default();
            let canvas = show(&hud, Motion::default(), scale);
            assert_eq!(at(&canvas, FILL.0, FILL.1), 0xFF000000 | YELLOW);
            assert_eq!(at(&canvas, 2., 2.), 0, "clear around it");
            hud.processing = true;
            let canvas = show(&hud, Motion::default(), scale);
            assert_eq!(at(&canvas, FILL.0, FILL.1), 0xFF000000 | INK);
        }
    }

    #[test]
    fn it_fades_in() {
        let start = Motion {
            entrance: Some(0.),
            ..Motion::default()
        };
        let canvas = show(&Hud::default(), start, 1.);
        assert!(canvas.pixels.iter().all(|pixel| *pixel == 0));
    }

    #[test]
    fn colors_never_exceed_their_alpha() {
        // A display server adds what is behind, so more would overflow.
        let hud = Hud {
            instruction: true,
            draft: "Let us move the design review.".into(),
            ..Hud::default()
        };
        let part = Motion {
            entrance: Some(0.2),
            ..Motion::default()
        };
        for pixel in show(&hud, part, 1.5).pixels {
            let [alpha, colors @ ..] = pixel.to_be_bytes();
            assert!(colors.iter().all(|color| *color <= alpha), "{pixel:08X}");
        }
    }

    #[test]
    fn a_long_draft_stays_inside() {
        let hud = Hud {
            draft: "words that go on ".repeat(40),
            ..Hud::default()
        };
        let canvas = show(&hud, Motion::default(), 1.);
        assert_ne!(at(&canvas, WIDTH / 2., 40.), 0, "the draft is there");
        assert!(canvas.pixels[..canvas.width * 4].iter().all(|p| *p == 0));
    }
}
