//! The recording overlay: a small capsule at the bottom of the screen.
//!
//! The dictation service writes one command a line on stdin. The overlay never
//! takes the keyboard and never catches a click, so the app being dictated
//! into keeps both.
//!
//! It runs all day to be seen for seconds, so it draws its few shapes itself.
//! A graphics toolkit would load the graphics drivers, which hold 20 times the
//! memory of everything here.
mod paint;
mod surface;
mod text;
mod wayland;
mod x11;

use std::io::{BufRead as _, Write as _};
use std::sync::mpsc::{Receiver, RecvTimeoutError, channel};
use std::time::{Duration, Instant};
use surface::Surface;
use text::Text;

/// How many recent levels the capsule shows: about 0.7 s at 20 a second.
pub const BARS: usize = 13;
const ENTRANCE: Duration = Duration::from_millis(160);

#[derive(Debug, PartialEq)]
enum Command {
    Show,
    Hide,
    /// This recording is an instruction, not dictation.
    Instruction,
    Processing,
    Level(f32),
    Draft(String),
    Status(String),
    Quit,
}

impl Command {
    fn parse(line: &str) -> Option<Self> {
        let (word, rest) = line.trim().split_once(' ').unwrap_or((line.trim(), ""));
        Some(match word {
            "show" => Self::Show,
            "hide" => Self::Hide,
            "command" => Self::Instruction,
            "processing" => Self::Processing,
            "level" => Self::Level(rest.parse().ok().filter(|level: &f32| level.is_finite())?),
            "preview" => Self::Draft(serde_json::from_str(rest).ok()?),
            "status" => Self::Status(rest.split_whitespace().next().unwrap_or("0").into()),
            "quit" => Self::Quit,
            _ => return None,
        })
    }
}

/// What the overlay shows.
#[derive(Default)]
pub struct Hud {
    /// Recent microphone levels, the newest last.
    pub levels: [f32; BARS],
    pub processing: bool,
    pub instruction: bool,
    pub draft: String,
}

impl Hud {
    fn take(&mut self, command: Command) {
        match command {
            Command::Show | Command::Hide => *self = Self::default(),
            Command::Instruction => {
                self.instruction = true;
                self.processing = false;
                self.draft.clear();
            }
            Command::Processing => {
                self.processing = true;
                self.instruction = false;
                self.draft.clear();
            }
            Command::Level(level) => {
                self.levels.rotate_left(1);
                self.levels[BARS - 1] = level.clamp(0., 1.);
            }
            Command::Draft(draft) => self.draft = draft,
            Command::Status(_) | Command::Quit => {}
        }
    }
}

/// How far each movement has come. None means it is not moving.
#[derive(Clone, Copy, Default)]
pub struct Motion {
    /// The entrance, from 0 to 1.
    pub entrance: Option<f32>,
    /// Seconds the dots have been moving while Falco finishes.
    pub finishing: Option<f32>,
}

struct Overlay {
    hud: Hud,
    text: Text,
    /// Kept while hidden, so the next recording shows at once.
    surface: Option<Box<dyn Surface>>,
    shown: Option<Instant>,
    finishing: Instant,
    still: bool,
}

impl Overlay {
    fn new() -> Self {
        let mut this = Self {
            hud: Hud::default(),
            text: Text::default(),
            surface: None,
            shown: None,
            finishing: Instant::now(),
            still: std::env::var_os("FALCO_REDUCE_MOTION").is_some_and(|value| value == "1"),
        };
        if let Err(error) = this.connect() {
            eprintln!("The overlay can't be shown here: {error}");
        }
        this
    }

    fn connect(&mut self) -> anyhow::Result<&mut Box<dyn Surface>> {
        let wayland = std::env::var_os("WAYLAND_DISPLAY").is_some_and(|name| !name.is_empty());
        let surface: Box<dyn Surface> = if wayland {
            Box::new(wayland::Layer::connect()?)
        } else {
            Box::new(x11::Popup::connect()?)
        };
        Ok(self.surface.insert(surface))
    }

    fn show(&mut self) -> anyhow::Result<()> {
        if let Some(surface) = &mut self.surface
            && surface.show().is_ok()
        {
            return Ok(());
        }
        // The display server may have been restarted since.
        self.surface = None;
        self.connect()?.show()
    }

    fn motion(&self, now: Instant) -> Motion {
        let since = self.shown.map(|shown| now - shown);
        Motion {
            entrance: since
                .filter(|since| !self.still && *since < ENTRANCE)
                .map(|since| since.as_secs_f32() / ENTRANCE.as_secs_f32()),
            finishing: (!self.still && self.hud.processing)
                .then(|| (now - self.finishing).as_secs_f32()),
        }
    }

    /// When to draw again by itself. Never, unless something is moving.
    fn next_frame(&self) -> Option<Duration> {
        self.shown?;
        let motion = self.motion(Instant::now());
        match (motion.entrance, motion.finishing) {
            (Some(_), _) => Some(Duration::from_millis(16)),
            (None, Some(_)) => Some(Duration::from_millis(33)),
            (None, None) => None,
        }
    }

    fn draw(&mut self) {
        let motion = self.motion(Instant::now());
        let (Some(_), Some(surface)) = (self.shown, &mut self.surface) else {
            return;
        };
        let canvas = paint::draw(&self.hud, motion, surface.scale(), &mut self.text);
        if let Err(error) = surface.present(&canvas) {
            eprintln!("The overlay could not be drawn: {error}");
            self.shown = None;
            self.surface = None;
        }
    }

    /// Carry out *command*. False once there is nothing left to do.
    fn take(&mut self, command: Command) -> bool {
        match &command {
            Command::Quit => return false,
            Command::Status(request) => {
                let word = if self.shown.is_some() {
                    "Available"
                } else {
                    "Unavailable"
                };
                let mut out = std::io::stdout();
                let _ = writeln!(out, "{word} {request}").and_then(|()| out.flush());
            }
            Command::Show => {
                self.shown = match self.show() {
                    Ok(()) => Some(Instant::now()),
                    Err(error) => {
                        eprintln!("The overlay could not be shown: {error}");
                        None
                    }
                }
            }
            Command::Hide => {
                self.shown = None;
                if let Some(surface) = &mut self.surface
                    && surface.hide().is_err()
                {
                    self.surface = None;
                }
                if self.text.forget() {
                    // Safety: only returns memory nothing uses to the system.
                    unsafe { libc::malloc_trim(0) };
                }
            }
            Command::Processing => self.finishing = Instant::now(),
            _ => {}
        }
        self.hud.take(command);
        true
    }

    /// Follow the service's commands until it says quit or goes away.
    fn follow(mut self, commands: &Receiver<Command>) {
        loop {
            let command = match self.next_frame() {
                Some(wait) => commands.recv_timeout(wait),
                None => commands.recv().map_err(|_| RecvTimeoutError::Disconnected),
            };
            match command {
                Ok(command) => {
                    // Everything already waiting is one change to look at.
                    for command in std::iter::once(command).chain(commands.try_iter()) {
                        if !self.take(command) {
                            return;
                        }
                    }
                }
                Err(RecvTimeoutError::Timeout) => {}
                Err(RecvTimeoutError::Disconnected) => return,
            }
            self.draw();
        }
    }
}

fn main() {
    if std::env::args().any(|arg| arg == "--version") {
        println!("{}", env!("CARGO_PKG_VERSION"));
        return;
    }
    let (send, commands) = channel();
    std::thread::spawn(move || {
        for line in std::io::stdin().lock().lines().map_while(Result::ok) {
            if let Some(command) = Command::parse(&line)
                && send.send(command).is_err()
            {
                return;
            }
        }
    });
    Overlay::new().follow(&commands);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_newest_level_is_last_and_old_ones_leave() {
        let mut hud = Hud::default();
        hud.take(Command::Level(2.));
        assert_eq!(hud.levels[BARS - 1], 1.);
        hud.take(Command::Level(0.5));
        assert_eq!(hud.levels[BARS - 2..], [1., 0.5]);
        for _ in 0..BARS {
            hud.take(Command::Level(0.));
        }
        assert_eq!(hud.levels, [0.; BARS]);
    }

    #[test]
    fn it_reads_what_the_service_writes() {
        assert_eq!(Command::parse("show"), Some(Command::Show));
        assert_eq!(Command::parse("level 0.250"), Some(Command::Level(0.25)));
        assert_eq!(
            Command::parse(r#"preview "कल, \"ten\"\n""#),
            Some(Command::Draft("कल, \"ten\"\n".into()))
        );
        assert_eq!(
            Command::parse("status 12"),
            Some(Command::Status("12".into()))
        );
        for ignored in ["", "level", "level NaN", "preview nope", "dance"] {
            assert_eq!(Command::parse(ignored), None, "{ignored}");
        }
    }

    #[test]
    fn a_new_recording_starts_clean() {
        let mut hud = Hud::default();
        hud.take(Command::Show);
        hud.take(Command::Instruction);
        hud.take(Command::Draft("old words".into()));
        hud.take(Command::Level(1.));
        hud.take(Command::Processing);
        assert!(hud.processing && !hud.instruction && hud.draft.is_empty());
        hud.take(Command::Show);
        assert!(!hud.processing && hud.draft.is_empty());
        assert_eq!(hud.levels, [0.; BARS]);
    }
}
