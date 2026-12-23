//! The overlay on a Wayland desktop with a layer shell and no XWayland.
use crate::paint::Canvas;
use crate::surface::{FOOT, HEIGHT, MARGIN, Surface, WIDTH};
use anyhow::{Context as _, ensure};
use std::fs::File;
use std::os::fd::{AsFd as _, FromRawFd as _};
use std::os::unix::fs::FileExt as _;
use wayland_client::globals::{GlobalListContents, registry_queue_init};
use wayland_client::protocol::{
    wl_buffer::WlBuffer,
    wl_compositor::WlCompositor,
    wl_output::{self, WlOutput},
    wl_region::WlRegion,
    wl_registry::{self, WlRegistry},
    wl_shm::{self, WlShm},
    wl_shm_pool::WlShmPool,
    wl_surface::WlSurface,
};
use wayland_client::{Connection, Dispatch, EventQueue, Proxy as _, QueueHandle, delegate_noop};
use wayland_protocols_wlr::layer_shell::v1::client::{
    zwlr_layer_shell_v1::{Layer as Level, ZwlrLayerShellV1},
    zwlr_layer_surface_v1::{self, Anchor, KeyboardInteractivity, ZwlrLayerSurfaceV1},
};

/// What the compositor has told us.
#[derive(Default)]
struct State {
    /// The largest scale of any screen. The others show it smaller.
    scale: i32,
    configured: bool,
    closed: bool,
}

/// One picture's worth of shared memory.
struct Frame {
    file: File,
    buffer: WlBuffer,
    free: std::sync::Arc<std::sync::atomic::AtomicBool>,
}

struct Shown {
    surface: WlSurface,
    layer: ZwlrLayerSurfaceV1,
    scale: i32,
    frames: Vec<Frame>,
}

pub struct Layer {
    queue: EventQueue<State>,
    state: State,
    compositor: WlCompositor,
    shell: ZwlrLayerShellV1,
    shm: WlShm,
    shown: Option<Shown>,
}

impl Layer {
    pub fn connect() -> anyhow::Result<Self> {
        let connection = Connection::connect_to_env()?;
        let (globals, mut queue) = registry_queue_init::<State>(&connection)?;
        let handle = queue.handle();
        let compositor = globals.bind(&handle, 4..=4, ())?;
        let shell = globals
            .bind(&handle, 1..=4, ())
            .context("this desktop has no layer shell")?;
        let shm = globals.bind(&handle, 1..=1, ())?;
        for global in globals.contents().clone_list() {
            if global.interface == WlOutput::interface().name && global.version >= 2 {
                let _: WlOutput = globals.registry().bind(global.name, 2, &handle, ());
            }
        }
        let mut state = State::default();
        queue.roundtrip(&mut state)?;
        Ok(Self {
            queue,
            state,
            compositor,
            shell,
            shm,
            shown: None,
        })
    }

    fn frame(&self, width: i32, height: i32) -> anyhow::Result<Frame> {
        // Safety: a new file descriptor that nothing else owns.
        let file = unsafe {
            let fd = libc::memfd_create(c"falco-overlay".as_ptr(), libc::MFD_CLOEXEC);
            ensure!(fd >= 0, std::io::Error::last_os_error());
            File::from_raw_fd(fd)
        };
        let size = width * height * 4;
        file.set_len(size as u64)?;
        let handle = self.queue.handle();
        let pool = self.shm.create_pool(file.as_fd(), size, &handle, ());
        let free = std::sync::Arc::new(true.into());
        let buffer = pool.create_buffer(
            0,
            width,
            height,
            width * 4,
            wl_shm::Format::Argb8888,
            &handle,
            std::sync::Arc::clone(&free),
        );
        pool.destroy();
        Ok(Frame { file, buffer, free })
    }
}

impl Surface for Layer {
    fn scale(&self) -> f32 {
        self.shown.as_ref().map_or(1, |shown| shown.scale) as f32
    }

    fn show(&mut self) -> anyhow::Result<()> {
        self.queue.roundtrip(&mut self.state)?;
        if self.shown.is_some() && !self.state.closed {
            return Ok(());
        }
        self.hide()?;
        let handle = self.queue.handle();
        let surface = self.compositor.create_surface(&handle, ());
        let layer = self.shell.get_layer_surface(
            &surface,
            None,
            Level::Overlay,
            "falco-overlay".into(),
            &handle,
            (),
        );
        layer.set_size(WIDTH as u32, HEIGHT as u32);
        layer.set_anchor(Anchor::Bottom);
        layer.set_margin(0, 0, (MARGIN - FOOT) as i32, 0);
        layer.set_keyboard_interactivity(KeyboardInteractivity::None);
        // An empty region lets every click through to the app below.
        let nowhere = self.compositor.create_region(&handle, ());
        surface.set_input_region(Some(&nowhere));
        nowhere.destroy();
        let scale = self.state.scale.max(1);
        surface.set_buffer_scale(scale);
        surface.commit();
        self.shown = Some(Shown {
            surface,
            layer,
            scale,
            frames: Vec::new(),
        });
        (self.state.configured, self.state.closed) = (false, false);
        self.queue.roundtrip(&mut self.state)?;
        ensure!(
            self.state.configured && !self.state.closed,
            "the desktop gave the overlay no place"
        );
        Ok(())
    }

    fn hide(&mut self) -> anyhow::Result<()> {
        if let Some(shown) = self.shown.take() {
            shown.layer.destroy();
            shown.surface.destroy();
            for frame in shown.frames {
                frame.buffer.destroy();
            }
            self.queue.roundtrip(&mut self.state)?;
        }
        Ok(())
    }

    fn present(&mut self, canvas: &Canvas) -> anyhow::Result<()> {
        use std::sync::atomic::Ordering::Relaxed;
        // Learn which frames the compositor has finished with.
        self.queue.roundtrip(&mut self.state)?;
        ensure!(!self.state.closed, "the desktop closed the overlay");
        let Some(mut shown) = self.shown.take() else {
            return Ok(());
        };
        let (width, height) = (canvas.width as i32, canvas.height as i32);
        let place = match shown.frames.iter().position(|f| f.free.load(Relaxed)) {
            Some(place) => Some(place),
            // Behind: this picture is skipped, and a later one is drawn.
            None if shown.frames.len() >= 3 => None,
            None => {
                shown.frames.push(self.frame(width, height)?);
                Some(shown.frames.len() - 1)
            }
        };
        if let Some(place) = place {
            let frame = &shown.frames[place];
            let bytes: Vec<u8> = canvas.pixels.iter().flat_map(|p| p.to_le_bytes()).collect();
            frame.file.write_all_at(&bytes, 0)?;
            frame.free.store(false, Relaxed);
            shown.surface.attach(Some(&frame.buffer), 0, 0);
            shown.surface.damage_buffer(0, 0, width, height);
            shown.surface.commit();
        }
        self.shown = Some(shown);
        self.queue.flush()?;
        Ok(())
    }
}

impl Dispatch<ZwlrLayerSurfaceV1, ()> for State {
    fn event(
        state: &mut Self,
        layer: &ZwlrLayerSurfaceV1,
        event: zwlr_layer_surface_v1::Event,
        (): &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        match event {
            zwlr_layer_surface_v1::Event::Configure { serial, .. } => {
                layer.ack_configure(serial);
                state.configured = true;
            }
            zwlr_layer_surface_v1::Event::Closed => state.closed = true,
            _ => {}
        }
    }
}

impl Dispatch<WlOutput, ()> for State {
    fn event(
        state: &mut Self,
        _: &WlOutput,
        event: wl_output::Event,
        (): &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        if let wl_output::Event::Scale { factor } = event {
            state.scale = state.scale.max(factor);
        }
    }
}

impl Dispatch<WlBuffer, std::sync::Arc<std::sync::atomic::AtomicBool>> for State {
    fn event(
        _: &mut Self,
        _: &WlBuffer,
        _: wayland_client::protocol::wl_buffer::Event,
        free: &std::sync::Arc<std::sync::atomic::AtomicBool>,
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        // Its only event: the compositor has finished with it.
        free.store(true, std::sync::atomic::Ordering::Relaxed);
    }
}

impl Dispatch<WlRegistry, GlobalListContents> for State {
    fn event(
        _: &mut Self,
        _: &WlRegistry,
        _: wl_registry::Event,
        _: &GlobalListContents,
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
    }
}

delegate_noop!(State: ignore WlCompositor);
delegate_noop!(State: ignore WlRegion);
delegate_noop!(State: ignore WlShm);
delegate_noop!(State: ignore WlShmPool);
delegate_noop!(State: ignore WlSurface);
delegate_noop!(State: ignore ZwlrLayerShellV1);
