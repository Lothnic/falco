//! Falco's colors and type, and how the component library takes them on.
//!
//! Black and white, like a peregrine. Blue means one thing: the key you
//! hold and a live microphone.
use gpui::{App, Hsla, Rgba, Window, px, rgb, rgba};
use gpui_component::{ActiveTheme, Theme, ThemeMode};
use std::borrow::Cow;

pub const FONT: &str = "Atkinson Hyperlegible Next";
/// The blue of Falco's website, for the key you hold and a live microphone.
pub const ACCENT: u32 = 0x83B2FF;
pub const ON_ACCENT: u32 = 0x15171A;
pub const ON_ACCENT_MUTED: u32 = 0x263A5E;
pub const ACCENT_LINE: u32 = 0x6A9CEB;

pub struct Tokens {
    pub ground: Rgba,
    pub panel: Rgba,
    pub line: Rgba,
    /// The edge of a control, 3:1 against the ground.
    pub edge: Rgba,
    pub hover: Rgba,
    pub ink: Rgba,
    pub muted: Rgba,
    pub danger: Rgba,
    /// The bar that floats over the page.
    pub bar: Rgba,
    pub bar_ink: Rgba,
    pub bar_muted: Rgba,
}

const fn hex(value: u32) -> Rgba {
    Rgba {
        r: ((value >> 16) & 0xFF) as f32 / 255.0,
        g: ((value >> 8) & 0xFF) as f32 / 255.0,
        b: (value & 0xFF) as f32 / 255.0,
        a: 1.0,
    }
}

static LIGHT: Tokens = Tokens {
    ground: hex(0xFFFFFF),
    panel: hex(0xF3F4F5),
    line: hex(0xE2E4E7),
    edge: hex(0x8A9097),
    hover: hex(0xEDEEF0),
    ink: hex(0x15171A),
    muted: hex(0x5A6068),
    danger: hex(0xB3261E),
    bar: hex(0x15171A),
    bar_ink: hex(0xFFFFFF),
    bar_muted: hex(0xB5BAC0),
};

static DARK: Tokens = Tokens {
    ground: hex(0x17181A),
    panel: hex(0x0F1011),
    line: hex(0x2C2E31),
    edge: hex(0x6E747B),
    hover: hex(0x232528),
    ink: hex(0xF1F2F3),
    muted: hex(0xA6ABB1),
    danger: hex(0xFF8A80),
    bar: hex(0x2E3135),
    bar_ink: hex(0xF1F2F3),
    bar_muted: hex(0xB5BAC0),
};

pub fn tokens(cx: &App) -> &'static Tokens {
    if cx.theme().is_dark() { &DARK } else { &LIGHT }
}

pub fn accent() -> Rgba {
    rgb(ACCENT)
}

pub fn on_accent() -> Rgba {
    rgb(ON_ACCENT)
}

pub fn load_fonts(cx: &App) {
    // One file a weight: the text system does not move along a variable font's axes.
    let fonts = [
        include_bytes!("../assets/fonts/AtkinsonHyperlegibleNext-Regular.ttf").as_slice(),
        include_bytes!("../assets/fonts/AtkinsonHyperlegibleNext-SemiBold.ttf").as_slice(),
        include_bytes!("../assets/fonts/AtkinsonHyperlegibleNext-Bold.ttf").as_slice(),
    ]
    .map(Cow::Borrowed)
    .to_vec();
    if let Err(error) = cx.text_system().add_fonts(fonts) {
        eprintln!("Falco's typeface could not be loaded: {error}");
    }
}

/// Use the theme chosen in Settings. Dark until it is known, and by default.
pub fn follow(choice: &str, window: &Window, cx: &mut App) {
    let mode = match choice {
        "light" => ThemeMode::Light,
        "system" => ThemeMode::from(window.appearance()),
        _ => ThemeMode::Dark,
    };
    if cx.theme().is_dark() != mode.is_dark() {
        apply(mode, cx);
    }
}

pub fn apply(mode: ThemeMode, cx: &mut App) {
    Theme::change(mode, None, cx);
    let t = if mode.is_dark() { &DARK } else { &LIGHT };
    let c = |color: Rgba| -> Hsla { color.into() };
    Theme::update(cx, |theme| {
        theme.font_family = FONT.into();
        theme.font_size = px(16.);
        theme.radius = px(8.);
        theme.radius_lg = px(14.);
        theme.window_radius = px(12.);
        theme.shadow = false;
        let colors = &mut theme.colors;
        colors.background = c(t.ground);
        colors.foreground = c(t.ink);
        colors.border = c(t.line);
        colors.input = c(t.edge);
        colors.ring = c(t.ink);
        colors.caret = c(t.ink);
        colors.selection = c(t.ink).opacity(0.18);
        colors.muted = c(t.panel);
        colors.muted_foreground = c(t.muted);
        colors.accent = c(t.hover);
        colors.accent_foreground = c(t.ink);
        colors.popover = c(t.ground);
        colors.popover_foreground = c(t.ink);
        colors.list = c(t.ground);
        colors.list_hover = c(t.hover);
        colors.list_active = c(t.hover);
        colors.list_active_border = c(t.line);
        colors.primary = c(t.ink);
        colors.primary_hover = c(t.ink).opacity(0.86);
        colors.primary_active = c(t.ink).opacity(0.76);
        colors.primary_foreground = c(t.ground);
        colors.switch = c(t.edge);
        colors.switch_thumb = c(t.ground);
        colors.scrollbar = c(t.ground).opacity(0.);
        colors.scrollbar_thumb = c(t.edge).opacity(0.5);
        colors.scrollbar_thumb_hover = c(t.edge);
        colors.danger = c(t.danger);
        colors.danger_foreground = c(t.ground);
        colors.overlay = rgba(0x00000080).into();
        colors.window_border = c(t.line);
    });
}
