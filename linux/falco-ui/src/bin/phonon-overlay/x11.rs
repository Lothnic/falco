//! The overlay on X11 and XWayland. GNOME has no layer shell, so this is also
//! what a GNOME Wayland session uses.
use crate::paint::Canvas;
use crate::surface::{FOOT, MARGIN, Surface, pixels};
use anyhow::Context as _;
use x11rb::connection::{Connection as _, RequestConnection as _};
use x11rb::protocol::randr::ConnectionExt as _;
use x11rb::protocol::shape::{self, ConnectionExt as _};
use x11rb::protocol::xproto::{
    AtomEnum, ClipOrdering, ColormapAlloc, ConfigureWindowAux, ConnectionExt as _, CreateGCAux,
    CreateWindowAux, Gcontext, ImageFormat, PropMode, StackMode, VisualClass, Window, WindowClass,
};
use x11rb::rust_connection::RustConnection;
use x11rb::wrapper::ConnectionExt as _;

/// A window that no window manager handles, mapped while it is shown.
pub struct Popup {
    x: RustConnection,
    root: Window,
    window: Window,
    gc: Gcontext,
    scale: f32,
}

impl Popup {
    pub fn connect() -> anyhow::Result<Self> {
        let (x, number) = x11rb::connect(None)?;
        let screen = &x.setup().roots[number];
        let root = screen.root;
        // Colors with an alpha channel need a visual of their own.
        let visual = screen
            .allowed_depths
            .iter()
            .filter(|depth| depth.depth == 32)
            .flat_map(|depth| &depth.visuals)
            .find(|visual| {
                visual.class == VisualClass::TRUE_COLOR && visual.red_mask == 0x00FF_0000
            })
            .context("no transparent windows")?
            .visual_id;
        let scale = scale(&x);
        let (width, height) = pixels(scale);
        let (colormap, window, gc) = (x.generate_id()?, x.generate_id()?, x.generate_id()?);
        x.create_colormap(ColormapAlloc::NONE, colormap, root, visual)?;
        let look = CreateWindowAux::new()
            .background_pixel(0)
            .border_pixel(0)
            .override_redirect(1)
            .colormap(colormap);
        x.create_window(
            32,
            window,
            root,
            0,
            0,
            width as u16,
            height as u16,
            0,
            WindowClass::INPUT_OUTPUT,
            visual,
            &look,
        )?
        .check()?;
        x.create_gc(gc, window, &CreateGCAux::new())?.check()?;
        let set = |property: AtomEnum, value: &[u8]| {
            x.change_property8(PropMode::REPLACE, window, property, AtomEnum::STRING, value)
        };
        set(AtomEnum::WM_CLASS, b"falco-overlay\0falco-overlay\0")?;
        set(AtomEnum::WM_NAME, b"Falco recording overlay")?;
        // An empty input shape lets every click through to the app below.
        x.shape_rectangles(
            shape::SO::SET,
            shape::SK::INPUT,
            ClipOrdering::UNSORTED,
            window,
            0,
            0,
            &[],
        )?
        .check()?;
        Ok(Self {
            x,
            root,
            window,
            gc,
            scale,
        })
    }

    /// Read what the server has sent. Nothing here answers events, and unread
    /// they would pile up.
    fn drain(&self) -> anyhow::Result<()> {
        while self.x.poll_for_event()?.is_some() {}
        Ok(())
    }
}

/// The desktop's scale, which it gives to X11 programs as a text resolution.
fn scale(x: &RustConnection) -> f32 {
    x11rb::resource_manager::new_from_default(x)
        .ok()
        .and_then(|settings| settings.get_value::<f32>("Xft.dpi", "").ok().flatten())
        .map_or(1., |dpi| (dpi / 96.).clamp(1., 4.))
}

impl Surface for Popup {
    fn scale(&self) -> f32 {
        self.scale
    }

    fn show(&mut self) -> anyhow::Result<()> {
        self.drain()?;
        self.scale = scale(&self.x);
        let (width, height) = pixels(self.scale);
        let monitors = self.x.randr_get_monitors(self.root, true)?.reply()?;
        let monitor = monitors.monitors.iter().find(|m| m.primary);
        let monitor = monitor
            .or(monitors.monitors.first())
            .context("no monitor")?;
        let lift = ((MARGIN - FOOT) * self.scale) as i32;
        let place = ConfigureWindowAux::new()
            .width(width as u32)
            .height(height as u32)
            .x(i32::from(monitor.x) + (i32::from(monitor.width) - width as i32) / 2)
            .y(i32::from(monitor.y) + i32::from(monitor.height) - height as i32 - lift)
            .stack_mode(StackMode::ABOVE);
        self.x.configure_window(self.window, &place)?;
        self.x.map_window(self.window)?.check()?;
        Ok(())
    }

    fn hide(&mut self) -> anyhow::Result<()> {
        self.x.unmap_window(self.window)?.check()?;
        Ok(())
    }

    fn present(&mut self, canvas: &Canvas) -> anyhow::Result<()> {
        self.drain()?;
        // In bands, as a request has a largest size.
        let room = (self.x.maximum_request_bytes() - 64) / (canvas.width * 4);
        let mut bytes = Vec::with_capacity(canvas.pixels.len() * 4);
        let little =
            self.x.setup().image_byte_order == x11rb::protocol::xproto::ImageOrder::LSB_FIRST;
        for pixel in &canvas.pixels {
            bytes.extend(if little {
                pixel.to_le_bytes()
            } else {
                pixel.to_be_bytes()
            });
        }
        let band = room.clamp(1, canvas.height);
        for (index, rows) in bytes.chunks(band * canvas.width * 4).enumerate() {
            self.x.put_image(
                ImageFormat::Z_PIXMAP,
                self.window,
                self.gc,
                canvas.width as u16,
                (rows.len() / (canvas.width * 4)) as u16,
                0,
                (index * band) as i16,
                0,
                32,
                rows,
            )?;
        }
        self.x.flush()?;
        Ok(())
    }
}
