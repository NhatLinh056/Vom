//! The window and its loop when drawing goes through `gpu`. eframe, which only knows OpenGL here, stays as the
//! way out on machines where this doesn't work.
use super::gpu::{Card, Surface};
use crate::ui::App;
use egui::{Context, ViewportBuilder, ViewportCommand, ViewportId, ViewportInfo};
use raw_window_handle::{HasWindowHandle, RawWindowHandle};
use std::time::{Duration, Instant};
use windows::Win32::Foundation::HWND;
use winit::{
    application::ApplicationHandler,
    event::WindowEvent,
    event_loop::{ActiveEventLoop, ControlFlow, EventLoop},
    platform::windows::WindowAttributesExtWindows,
    window::{Window, WindowId},
};

struct Live {
    window: Window,
    state: egui_winit::State,
    app: App,
    surface: Option<Surface>,
    info: ViewportInfo,
    shown: bool,
    began: Instant,
    plain: bool,
    /// Whether the notch shows on this card's screen; nothing once that is known.
    doubt: Option<Doubt>,
    /// What the card calls itself.
    about: String,
}

/// Looks at the screen in search of the first message. Something else can lie over the notch for a moment, above
/// all just after signing in or waking, so only looks spread over a few seconds count against it.
#[derive(Default)]
struct Doubt {
    misses: u32,
    last: Option<Instant>,
}

impl Doubt {
    const EVERY: Duration = Duration::from_millis(250);

    fn due(&self, now: Instant) -> bool {
        self.last.is_none_or(|t| now.duration_since(t) >= Self::EVERY)
    }
    /// `seen` is nothing when the screen couldn't be judged. Gives the verdict once there is one.
    fn look(&mut self, seen: Option<bool>, now: Instant) -> Option<bool> {
        self.last = Some(now);
        match seen? {
            true => Some(true),
            false => {
                self.misses += 1;
                (self.misses >= 12).then_some(false)
            }
        }
    }
}

/// How often this version has failed here, from what was noted.
fn strikes(note: &str) -> u32 {
    let mut it = note.split_whitespace();
    if it.next() == Some(env!("CARGO_PKG_VERSION")) { it.next().and_then(|n| n.parse().ok()).unwrap_or(1) } else { 0 }
}

struct Runner {
    ctx: Context,
    view: ViewportBuilder,
    card: Option<Card>,
    plain: bool,
    live: Option<Live>,
    /// When to draw next.
    next: Option<Instant>,
    failed: bool,
}

/// Runs until the app closes. False when this way of drawing isn't to be had and nothing was started.
pub fn run(view: &ViewportBuilder) -> bool {
    // Once may have been bad luck, so the next start tries again. After twice only another version does.
    let note = crate::store::dir().join("opengl.txt");
    let before = strikes(&std::fs::read_to_string(&note).unwrap_or_default());
    if before >= 2 {
        return false;
    }
    let plain = std::env::var_os("VOM_PLAIN_WINDOW").is_some();
    let Some(card) = Card::new(plain) else { return false };
    let trusted = proven(&card.name());
    let Ok(events) = EventLoop::<Instant>::with_user_event().build() else { return false };
    let ctx = Context::default();
    ctx.set_embed_viewports(false);
    ctx.options_mut(|o| o.max_passes = std::num::NonZeroUsize::new(2).unwrap_or(std::num::NonZeroUsize::MIN));
    let (proxy, me) = (events.create_proxy(), std::thread::current().id());
    // What the drawing itself asks for comes back with its result; this is for the other threads.
    ctx.set_request_repaint_callback(move |i| {
        if std::thread::current().id() != me {
            let _ = proxy.send_event(Instant::now() + i.delay);
        }
    });
    let mut r = Runner { ctx, view: view.clone(), card: Some(card), plain, live: None, next: None, failed: false };
    let _ = events.run_app(&mut r);
    if r.failed {
        drop(r);
        let _ = std::fs::create_dir_all(crate::store::dir());
        // Where it has been seen to work, a failure passes.
        let n = if trusted { 1 } else { before + 1 };
        let _ = std::fs::write(note, format!("{} {n}", env!("CARGO_PKG_VERSION")));
        // An event loop can be made only once in a process, so the other way starts afresh.
        if let Ok(me) = std::env::current_exe() {
            let _ = std::process::Command::new(me).arg("--gl").spawn();
        }
    }
    true
}

/// Names the card the notch has been seen on.
fn proof() -> std::path::PathBuf {
    crate::store::dir().join("direct3d.txt")
}

fn proven(card: &str) -> bool {
    std::fs::read_to_string(proof()).is_ok_and(|p| p == card)
}

fn handle(w: &Window) -> HWND {
    match w.window_handle().map(|h| h.as_raw()) {
        Ok(RawWindowHandle::Win32(h)) => HWND(h.hwnd.get() as _),
        _ => HWND::default(),
    }
}

impl Runner {
    fn soon(&mut self, at: Instant) {
        self.next = Some(self.next.map_or(at, |n| n.min(at)));
    }

    fn start(&mut self, on: &ActiveEventLoop) -> Option<Live> {
        let look = egui_winit::create_winit_window_attributes(&self.ctx, on, self.view.clone()).with_visible(false);
        // Without the compositor there is no other surface to draw on than the window's own.
        let window = on.create_window(if self.plain { look } else { look.with_no_redirection_bitmap(true) }).ok()?;
        egui_winit::apply_viewport_builder_to_window(&self.ctx, &window, &self.view);
        let card = self.card.take()?;
        let about = card.name();
        let surface = Surface::new(card, handle(&window), window.inner_size().into()).ok()?;
        let state = egui_winit::State::new(self.ctx.clone(), ViewportId::ROOT, &window, Some(window.scale_factor() as f32), window.theme(), None);
        let app = App::new(&self.ctx, handle(&window), &about, None);
        Some(Live { window, state, app, surface: Some(surface), info: ViewportInfo::default(), shown: false, began: Instant::now(), plain: self.plain, doubt: (!proven(&about)).then(Doubt::default), about })
    }
}

impl Live {
    /// The first message on the notch is looked for on the real screen. If it never shows, this way of drawing
    /// fails silently here. Once it has shown, this card is trusted for good.
    fn invisible(&mut self, ppp: f32) -> bool {
        let now = Instant::now();
        let (Some(d), Some(r)) = (self.doubt.as_mut().filter(|d| d.due(now)), self.app.words_at) else { return false };
        let verdict = d.look(super::seen(handle(&self.window), r, ppp), now);
        if verdict.is_some() {
            self.doubt = None;
        }
        if verdict == Some(true) {
            let _ = std::fs::create_dir_all(crate::store::dir());
            let _ = std::fs::write(proof(), &self.about);
            let _ = std::fs::remove_file(crate::store::dir().join("opengl.txt"));
        }
        verdict == Some(false)
    }

    /// One frame. Gives how long until the next is wanted, or nothing to close.
    fn frame(&mut self, ctx: &Context) -> Option<Duration> {
        egui_winit::update_viewport_info(&mut self.info, ctx, &self.window, false);
        let mut raw = self.state.take_egui_input(&self.window);
        raw.time = Some(self.began.elapsed().as_secs_f64());
        raw.viewports = std::iter::once((ViewportId::ROOT, self.info.clone())).collect();
        self.app.ready(&mut raw);
        let app = &mut self.app;
        let out = ctx.run(raw, |ctx| app.frame(ctx));
        self.info.events.clear();
        self.state.handle_platform_output(&self.window, out.platform_output);
        let shapes = ctx.tessellate(out.shapes, out.pixels_per_point);
        let size: [u32; 2] = self.window.inner_size().into();
        if self.surface.is_none() {
            // The card went away, as when its driver is updated. Every picture has to be sent again.
            self.surface = Card::new(self.plain).and_then(|c| Surface::new(c, handle(&self.window), size).ok());
            if let Some(s) = &mut self.surface {
                let letters = ctx.fonts(|f| f.image());
                let _ = s.load(Default::default(), &egui::epaint::ImageDelta::full(letters, egui::TextureOptions::LINEAR));
                self.app.redo_pictures();
            }
        }
        let ok = match &mut self.surface {
            Some(s) => s.draw(size, out.pixels_per_point, &shapes, &out.textures_delta).is_ok(),
            None => false,
        };
        if !ok {
            self.surface = None;
        } else if std::mem::take(&mut self.app.resting) {
            if let Some(s) = &self.surface {
                s.card.rest();
            }
            super::trim();
        }
        if !self.shown {
            self.shown = true;
            self.window.set_visible(true);
        }
        let mut wait = Duration::MAX;
        for (_, v) in out.viewport_output {
            if v.commands.iter().any(|c| matches!(c, ViewportCommand::Close)) {
                return None;
            }
            egui_winit::process_viewport_commands(ctx, &mut self.info, v.commands, &self.window, &mut Default::default());
            wait = wait.min(v.repaint_delay);
        }
        Some(if ok { wait } else { wait.clamp(Duration::from_millis(500), Duration::from_secs(5)) })
    }
}

impl ApplicationHandler<Instant> for Runner {
    fn resumed(&mut self, on: &ActiveEventLoop) {
        if self.live.is_none() {
            self.live = self.start(on);
            self.failed = self.live.is_none();
            if self.failed {
                on.exit();
            }
            self.soon(Instant::now());
        }
    }

    fn user_event(&mut self, _: &ActiveEventLoop, at: Instant) {
        self.soon(at);
    }

    fn window_event(&mut self, on: &ActiveEventLoop, _: WindowId, e: WindowEvent) {
        let Some(l) = &mut self.live else { return };
        match e {
            WindowEvent::CloseRequested | WindowEvent::Destroyed => return on.exit(),
            WindowEvent::RedrawRequested => return self.soon(Instant::now()),
            _ => {}
        }
        if l.state.on_window_event(&l.window, &e).repaint {
            self.soon(Instant::now());
        }
    }

    /// Everything Windows had to say has been heard, so drawing never holds up the mouse or keys.
    fn about_to_wait(&mut self, on: &ActiveEventLoop) {
        if self.next.is_some_and(|t| t <= Instant::now()) {
            self.next = None;
            if let Some(l) = &mut self.live {
                let more = l.frame(&self.ctx);
                if l.invisible(self.ctx.pixels_per_point()) {
                    self.failed = true;
                    return on.exit();
                }
                let looking = l.doubt.is_some() && l.app.words_at.is_some();
                match more {
                    Some(wait) => {
                        if let Some(t) = Instant::now().checked_add(wait) {
                            self.soon(t);
                        }
                    }
                    None => return on.exit(),
                }
                if looking {
                    self.soon(Instant::now() + Doubt::EVERY);
                }
            }
        }
        on.set_control_flow(match self.next {
            Some(t) if t <= Instant::now() => ControlFlow::Poll,
            Some(t) => ControlFlow::WaitUntil(t),
            None => ControlFlow::Wait,
        });
    }

    fn exiting(&mut self, _: &ActiveEventLoop) {
        if let Some(l) = &mut self.live {
            l.app.end();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn slow_to_give_up() {
        let t = Instant::now();
        let at = |i: u32| t + Doubt::EVERY * i;
        let mut d = Doubt::default();
        // A lock screen can't be judged, however long it stays.
        assert!((0..100).all(|i| d.look(None, at(i)).is_none()) && d.misses == 0);
        // Covered for two and a half seconds, then there: it works.
        assert!((100..111).all(|i| d.look(Some(false), at(i)).is_none()));
        assert_eq!(d.look(Some(true), at(111)), Some(true));
        let mut d = Doubt::default();
        assert_eq!((0..12).map(|i| d.look(Some(false), at(i))).last(), Some(Some(false)), "never there");
        assert!(!d.due(at(11) + Duration::from_millis(6)) && d.due(at(12)), "a fast screen doesn't look more often");
    }
    #[test]
    fn two_strikes() {
        let v = env!("CARGO_PKG_VERSION");
        assert_eq!([strikes(""), strikes("2.0.2"), strikes("2.0.2 2"), strikes(v), strikes(&format!("{v} 2")), strikes(&format!("{v} x"))], [0, 0, 0, 1, 2, 1]);
    }
}
