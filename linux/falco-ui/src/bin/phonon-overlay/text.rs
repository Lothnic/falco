//! The overlay's few words.
use cosmic_text::{
    Attrs, Buffer, Color, Ellipsize, EllipsizeHeightLimit, Family, FontSystem, LayoutRun, Metrics,
    Shaping, SwashCache, fontdb,
};

const FAMILY: &str = "Atkinson Hyperlegible Next";
static REGULAR: &[u8] =
    include_bytes!("../../../assets/fonts/AtkinsonHyperlegibleNext-Regular.ttf");
static SEMIBOLD: &[u8] =
    include_bytes!("../../../assets/fonts/AtkinsonHyperlegibleNext-SemiBold.ttf");

#[derive(Clone, Copy)]
pub enum Weight {
    Regular,
    SemiBold,
}

/// Text laid out, and its size in units of the design.
pub struct Line {
    buffer: Buffer,
    pub width: f32,
    pub height: f32,
}

/// Loaded for the first words of a recording and dropped after it: most
/// recordings show none.
#[derive(Default)]
pub struct Text {
    loaded: Option<(FontSystem, SwashCache)>,
    /// Whether the desktop's own fonts are loaded too, for other scripts.
    everything: bool,
}

/// Whether Falco's own typeface has every letter of *text*.
fn covered(text: &str) -> bool {
    cosmic_text::skrifa::FontRef::new(REGULAR).is_ok_and(|font| {
        use cosmic_text::skrifa::MetadataProvider as _;
        let letters = font.charmap();
        text.chars()
            .all(|c| c.is_whitespace() || letters.map(c).is_some())
    })
}

impl Text {
    fn load(&mut self, everything: bool) -> &mut (FontSystem, SwashCache) {
        if everything && !self.everything {
            self.loaded = None;
            self.everything = true;
        }
        self.loaded.get_or_insert_with(|| {
            let own =
                [REGULAR, SEMIBOLD].map(|font| fontdb::Source::Binary(std::sync::Arc::new(font)));
            let fonts = if everything {
                FontSystem::new_with_fonts(own)
            } else {
                let mut db = fontdb::Database::new();
                for font in own {
                    db.load_font_source(font);
                }
                FontSystem::new_with_locale_and_db("en-US".into(), db)
            };
            (fonts, SwashCache::new())
        })
    }

    /// Let go of the fonts. Whether there were any.
    pub fn forget(&mut self) -> bool {
        self.everything = false;
        self.loaded.take().is_some()
    }

    /// Lay out *text*, on two lines at most of *widest*.
    pub fn line(
        &mut self,
        text: &str,
        weight: Weight,
        size: f32,
        widest: Option<f32>,
        scale: f32,
    ) -> Line {
        let (fonts, _) = self.load(!covered(text));
        let metrics = Metrics::relative(size * scale, 1.35);
        let mut buffer = Buffer::new(fonts, metrics);
        buffer.set_size(widest.map(|width| width * scale), None);
        buffer.set_ellipsize(Ellipsize::End(EllipsizeHeightLimit::Lines(2)));
        let attrs = Attrs::new()
            .family(Family::Name(FAMILY))
            .weight(match weight {
                Weight::Regular => fontdb::Weight::NORMAL,
                Weight::SemiBold => fontdb::Weight::SEMIBOLD,
            });
        // One paragraph: line breaks in a draft would take its two lines.
        let text = text.split_whitespace().collect::<Vec<_>>().join(" ");
        buffer.set_text(&text, &attrs, Shaping::Advanced, None);
        buffer.shape_until_scroll(fonts, false);
        let (mut width, mut lines) = (0_f32, 0);
        for run in buffer.layout_runs() {
            width = width.max(run.line_w - lead(&run));
            lines += 1;
        }
        Line {
            buffer,
            width: width / scale,
            height: lines as f32 * metrics.line_height / scale,
        }
    }

    /// Give *pixel* every pixel of *line* from its top left, and how much of
    /// it the letters cover.
    pub fn draw(&mut self, line: &mut Line, mut pixel: impl FnMut(i32, i32, f32)) {
        let Some((fonts, cache)) = &mut self.loaded else {
            return;
        };
        let white = Color::rgb(255, 255, 255);
        for run in line.buffer.layout_runs() {
            let lead = lead(&run);
            for glyph in run.glyphs {
                let glyph = glyph.physical((-lead, run.line_y), 1.);
                cache.with_pixels(fonts, glyph.cache_key, white, |x, y, color| {
                    pixel(glyph.x + x, glyph.y + y, f32::from(color.a()) / 255.);
                });
            }
        }
    }
}

/// The width of the space a line was broken at, which the layout leaves at the
/// start of the next one.
fn lead(run: &LayoutRun) -> f32 {
    let first = run.glyphs.first();
    first
        .filter(|glyph| run.text[glyph.start..glyph.end].trim().is_empty())
        .map_or(0., |glyph| glyph.w)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_desktops_fonts_are_loaded_only_for_letters_ours_lacks() {
        assert!(covered("Let’s move it to Friday – naïve café, 10 €."));
        assert!(!covered("मीटिंग कल सुबह"));
    }

    #[test]
    fn a_draft_takes_two_lines_at_most() {
        let mut text = Text::default();
        let one = text.line("Short", Weight::Regular, 15., Some(362.), 1.);
        let many = "words that go on ".repeat(40);
        let two = text.line(&many, Weight::Regular, 15., Some(362.), 1.);
        assert!(one.width < 60. && (two.height - 2. * one.height).abs() < 0.01);
        assert!(two.width <= 363.);
        assert!(text.forget() && !text.forget());
    }

    #[test]
    fn both_lines_start_at_the_edge() {
        let mut text = Text::default();
        let mut line = text.line(&"nn ".repeat(40), Weight::Regular, 15., Some(362.), 1.);
        let (half, mut left) = (line.height as i32 / 2, [i32::MAX; 2]);
        text.draw(&mut line, |x, y, alpha| {
            if alpha > 0.5 {
                let row = usize::from(y >= half);
                left[row] = left[row].min(x);
            }
        });
        assert!((left[0] - left[1]).abs() <= 1, "{left:?}");
    }
}
