//! Window and message loop on winit (00 §1, §2: WinMain 0x4418C0, `GameWindow::RunFrame` 0x441E70 pacing); plus debug run modes.

use crate::core::assets::Source;
use crate::app::Ctx;
use crate::chain::task::Flow;
use crate::pacer::{Pacer, Tick};
use crate::render::gfx::Gfx;
use crate::settings::Settings;
use std::sync::Arc;
use std::time::Instant;
use winit::application::ApplicationHandler;
use winit::event::{ElementState, WindowEvent};
use winit::event_loop::{ActiveEventLoop, ControlFlow, EventLoop};
use winit::keyboard::{KeyCode, PhysicalKey};
use winit::window::{Fullscreen, Window, WindowId};

// A loaded game: the game owns its host settings by value (display, dirs, debug switches); the core ones went into
// its `CoreConfig` at load. The global `settings::get` is only for tools and tests.
struct Running {
    ctx: Ctx,
    pacer: Pacer,
    settings: Settings,
    // When the event loop next wakes the game for a redraw (None: on the next request only).
    wake: Option<Instant>,
}

// The shell around the game: Loading(game) → Running; Quit / close from any state.
enum Shell {
    // A start-up step runs: the window's device, then th08.dat / audio.
    Loading,
    Running(Box<Running>),
}

enum UserEvent {
    Ready(Box<Running>),
    // Start-up failed; reported and the process exits.
    Failed { msg: String },
}

// The `Failed` event for a start-up error.
async fn failed(e: anyhow::Error) -> UserEvent {
    log::error!("startup failed: {e:#}");
    UserEvent::Failed {
        msg: format!("{e:#}"),
    }
}

struct WindowApp {
    shell: Shell,
    // Created at the first `Resumed`, with the event loop's display handle (every device's wgpu instance gets it).
    window: Option<Arc<Window>>,
    // The start-up step, polled from the event loop so the load never blocks it.
    step: Option<std::pin::Pin<Box<dyn std::future::Future<Output = UserEvent>>>>,
    // The start-up settings, cloned into `Running`.
    setup: Settings,
    // The game data for this direct start.
    source: Source,
    display: Display,
}

// Port display: Alt held; the fullscreen and focus state, owned here (`set_fullscreen`).
#[derive(Clone, Copy)]
struct Display {
    alt: bool,
    fullscreen: bool,
    focused: bool,
}

async fn load(source: Source, gfx: Gfx, s: Settings) -> anyhow::Result<Box<Running>> {
    // `TH08_DRAWLOG`: the draw log writer is opened here and passed in.
    let drawlog = s.drawlog.as_deref().and_then(open_drawlog);
    // The system CJK font is read off the main thread while the game loads, so the first text frame does not wait.
    let font = {
        let f = s.font.clone();
        std::thread::spawn(move || {
            crate::textsurface::system_font(f.as_deref());
        })
    };
    crate::core::assets::yield_now().await;
    let renderer: Box<dyn crate::out::drawlist::Renderer> = Box::new(gfx);
    crate::core::assets::yield_now().await;
    let device = crate::dsutil::Audio::new(source.clone(), s.audio());
    let audio: Box<dyn crate::app::AudioOut> = Box::new(device);
    crate::core::assets::yield_now().await;
    let io = crate::app::Io {
        renderer,
        audio,
        host: s.app_host(),
        drawlog,
    };
    let mut ctx = Ctx::load_with(source, io, s.core(), s.uses_saves()).await?;
    {
        while !font.is_finished() {
            crate::core::assets::yield_now().await;
        }
        let _ = font.join();
    }
    let cheats = s.active_cheats();
    if !cheats.is_empty() {
        log::warn!(
            "cheats on ({}): score.dat and replays are not saved",
            cheats.join(", ")
        );
        ctx.w.game.persist = false;
    }
    Ok(Box::new(Running {
        ctx,
        pacer: Pacer::new(s.turbo, s.fast_frames),
        settings: s,
        wake: None,
    }))
}

// What a game frame asks of the shell.
enum Frame {
    Continue,
    Exit,
    // Result 2 restart: the live config's window mode (true = fullscreen).
    Restarted(bool),
}

impl ApplicationHandler<UserEvent> for WindowApp {
    fn resumed(&mut self, el: &ActiveEventLoop) {
        if self.window.is_some() {
            return;
        }
        let window = Arc::new(
            el.create_window(window_attrs(self.display.fullscreen, self.setup.headless))
                .expect("window"),
        );
        self.window = Some(window.clone());
        self.sync_cursor();
        let display = el.owned_display_handle();
        let s = self.setup.clone();
        let source = self.source.clone();
        self.spawn(el, async move {
            let mut g = match Gfx::new(window.clone(), display.clone()).await {
                Ok(g) => g,
                Err(e) => return failed(e).await,
            };
            g.set_fast_frames(s.fast_frames);
            crate::out::drawlist::Renderer::set_font(&mut g, s.font.as_deref());
            match load(source, g, s).await {
                Ok(r) => UserEvent::Ready(r),
                Err(e) => failed(e).await,
            }
        });
    }

    fn user_event(&mut self, el: &ActiveEventLoop, ev: UserEvent) {
        match ev {
            UserEvent::Ready(mut r) => {
                r.ctx.start();
                r.ctx.set_windowed(!self.display.fullscreen);
                r.pacer.start(Instant::now());
                self.window().request_redraw();
                self.shell = Shell::Running(r);
            }
            UserEvent::Failed { msg } => self.report_failure(el, &msg),
        }
    }

    fn about_to_wait(&mut self, el: &ActiveEventLoop) {
        if self.step.is_some() {
            return self.poll_step(el);
        }
        if let Shell::Running(r) = &mut self.shell {
            let due = r.wake.is_some_and(|t| t <= Instant::now());
            if due {
                r.wake = None;
            }
            let flow = r.wake.map_or(ControlFlow::Wait, ControlFlow::WaitUntil);
            if due {
                self.window().request_redraw();
            }
            return el.set_control_flow(flow);
        }
        el.set_control_flow(ControlFlow::Wait);
    }

    fn window_event(&mut self, el: &ActiveEventLoop, _: WindowId, ev: WindowEvent) {
        if let WindowEvent::ModifiersChanged(m) = &ev {
            self.display.alt = m.state().alt_key();
        }
        // Port-only F11 / Alt+Enter in every state: the one place fullscreen is toggled; the key reaches nothing else.
        if let WindowEvent::KeyboardInput { event, .. } = &ev
            && event.state == ElementState::Pressed
            && is_fullscreen_key(self.display.alt, event.physical_key)
        {
            if !event.repeat {
                self.set_fullscreen(!self.display.fullscreen);
            }
            return;
        }
        if let WindowEvent::Focused(f) = &ev {
            self.display.focused = *f;
            if !*f {
                self.display.alt = false;
            }
            self.sync_cursor();
        }
        match self.shell {
            Shell::Loading => {
                if matches!(ev, WindowEvent::CloseRequested) {
                    el.exit();
                }
            }
            Shell::Running(_) => self.game_event(el, ev),
        }
    }
}

impl WindowApp {
    fn new(source: Source, s: Settings) -> Self {
        let headless = s.headless;
        WindowApp {
            shell: Shell::Loading,
            window: None,
            step: None,
            display: Display {
                alt: false,
                fullscreen: !headless,
                focused: true,
            },
            setup: s,
            source,
        }
    }

    fn window(&self) -> &Arc<Window> {
        self.window.as_ref().expect("window")
    }

    // GameWindow::WindowProc WM_SETCURSOR: hide the pointer only in an active fullscreen window.
    fn sync_cursor(&self) {
        if self.setup.headless {
            return;
        }
        if let Some(w) = &self.window {
            w.set_cursor_visible(!(self.display.fullscreen && self.display.focused));
        }
    }

    // Runs a start-up step; its event arrives as a user event, polled from `about_to_wait` between window events.
    fn spawn(
        &mut self,
        el: &ActiveEventLoop,
        fut: impl std::future::Future<Output = UserEvent> + 'static,
    ) {
        self.step = Some(Box::pin(fut));
        self.poll_step(el);
    }

    // One poll of the start-up step: it runs to its next yield point; while it is pending the loop keeps polling.
    fn poll_step(&mut self, el: &ActiveEventLoop) {
        let Some(mut fut) = self.step.take() else {
            return;
        };
        let mut cx = std::task::Context::from_waker(std::task::Waker::noop());
        match fut.as_mut().poll(&mut cx) {
            std::task::Poll::Ready(ev) => {
                el.set_control_flow(ControlFlow::Wait);
                self.user_event(el, ev);
            }
            std::task::Poll::Pending => {
                self.step = Some(fut);
                el.set_control_flow(ControlFlow::Poll);
            }
        }
    }

    // Applies a display mode to the window/display state only; the game config stays the core's (see `set_fullscreen`).
    fn apply_fullscreen(&mut self, on: bool) {
        if self.setup.headless {
            return;
        }
        self.display.fullscreen = on;
        self.window()
            .set_fullscreen(on.then_some(Fullscreen::Borderless(None)));
        if !on {
            let _ = self
                .window()
                .request_inner_size(winit::dpi::PhysicalSize::new(WINDOWED_W, WINDOWED_H));
        }
        self.sync_cursor();
    }

    // The one fullscreen owner: F11 / Alt+Enter and the game's restart land here; the host/restart mode is recorded
    // in the game config (+ the option snapshot, so a host toggle never triggers result 2).
    fn set_fullscreen(&mut self, on: bool) {
        if self.setup.headless {
            return;
        }
        if on != self.display.fullscreen {
            self.apply_fullscreen(on);
        }
        if let Shell::Running(r) = &mut self.shell {
            r.ctx.set_windowed(!self.display.fullscreen);
        }
    }

    // Port: the Options `Mode` value (+0x22) applies to the live window as soon as it changes: "Window" becomes a
    // 1024×768 window and "FullScreen" borderless fullscreen. The option snapshot is left alone so leaving Options
    // with a changed mode still takes the original return-5 restart.
    fn sync_window_mode(&mut self) {
        if self.setup.headless {
            return;
        }
        let on = match &self.shell {
            Shell::Running(r) => r.ctx.w.game.cfg.windowed == 0,
            Shell::Loading => return,
        };
        if on != self.display.fullscreen {
            self.apply_fullscreen(on);
        }
    }

    // A start-up error: print it and exit. Tool runs report it and exit non-zero.
    fn report_failure(&mut self, el: &ActiveEventLoop, msg: &str) {
        let tool = self.setup.is_tool_run();
        if !tool {
            crate::crashlog::report("start-up failure", msg, None);
        }
        if tool {
            std::process::exit(1);
        }
        print_failure(&format!("The game could not start:\n{msg}"));
        el.exit();
    }

    fn game_event(&mut self, el: &ActiveEventLoop, ev: WindowEvent) {
        let window = self.window().clone();
        let Shell::Running(r) = &mut self.shell else {
            return;
        };
        match ev {
            WindowEvent::CloseRequested => close(r, el),
            WindowEvent::Resized(s) => {
                gfx(&mut r.ctx).resize(s.width, s.height);
                r.wake = Some(Instant::now());
                window.request_redraw();
            }
            WindowEvent::Occluded(false) => {
                r.wake = Some(Instant::now());
                window.request_redraw();
            }
            WindowEvent::Focused(f) => {
                if let Some(h) = r.ctx.host_as::<crate::platform::AppHost>() {
                    h.input.set_focus(f);
                }
            }
            WindowEvent::KeyboardInput { event, .. } => {
                if let (PhysicalKey::Code(k), Some(h)) = (
                    event.physical_key,
                    r.ctx.host_as::<crate::platform::AppHost>(),
                ) {
                    h.input
                        .keyboard
                        .key(k, event.state == ElementState::Pressed);
                }
            }
            WindowEvent::RedrawRequested => match frame(r, &window) {
                Frame::Continue => self.sync_window_mode(),
                Frame::Exit => el.exit(),
                Frame::Restarted(on) => {
                    self.set_fullscreen(on);
                    window.request_redraw();
                }
            },
            _ => {}
        }
    }
}

// In a stage (scene game): where pad Pause may pause the game.
fn in_stage(r: &Running) -> bool {
    r.ctx.w.game.scene == crate::core::types::SceneId::Game
}

// The key-config screen reads raw pad presses to assign buttons, so Start must not be remapped there.
fn key_config_open(r: &Running) -> bool {
    matches!(
        &r.ctx.w.scene,
        crate::unsorted445453::Scene::Menu(m) if m.key_config_open()
    )
}

// Closing the window mid-game: score.dat is written from a World clone (play time, card history, unlocks since the
// last save point). Tool `replay_save`: the recording is still written.
fn close(r: &mut Running, el: &ActiveEventLoop) {
    if r.ctx.core.replay_save.is_some() && r.ctx.w.game.scene == crate::core::types::SceneId::Game {
        crate::replay::finish(&mut r.ctx);
    }
    close_save(r);
    el.exit();
}

// The score.dat bytes written at a window close (None: tool runs write nothing).
fn close_save(r: &mut Running) -> Option<Vec<u8>> {
    if r.settings.is_tool_run() {
        return None;
    }
    let bytes = r.ctx.save_from_clone();
    log::info!(
        "close: score.dat saved from a World clone ({} bytes)",
        bytes.len()
    );
    Some(bytes)
}

// One redraw of the running game: GameWindow::RunFrame timing (00 §2, pacer.rs), the logic frames, draw and Present.
fn frame(r: &mut Running, window: &Window) -> Frame {
    let now = Instant::now();
    r.wake = None;
    let shot = r.settings.shot;
    let per_draw = match r.pacer.poll(now) {
        Tick::Run(frames) => frames,
        // Wait until shortly before the frame deadline, then poll in short sleeps.
        Tick::Wait(left) => {
            let deadline = r.pacer.next_deadline();
            if deadline > now + SPIN {
                r.wake = Some(deadline - SPIN);
                return Frame::Continue;
            }
            std::thread::sleep(std::time::Duration::from_secs_f64(left.min(0.001)));
            window.request_redraw();
            return Frame::Continue;
        }
    };
    let size = window.inner_size();
    if let Some(f) = logic_frames(r, per_draw) {
        return f;
    }
    gfx(&mut r.ctx).resize(size.width, size.height);
    r.ctx.draw();
    // Debug `TH08_SHOT`: exact-frame capture (fast-frame harness renders it offscreen without touching the swapchain;
    // `TH08_SHOT_SIZE=WxH` goes through the frame scaling blit).
    if shot.is_some_and(|f| r.ctx.w.frame >= f) {
        // Verification harness tool exit: `TH08_REPLAY_SAVE` still finishes the in-game recording before quitting.
        if r.settings.replay_save.is_some()
            && r.ctx.w.game.scene == crate::core::types::SceneId::Game
        {
            crate::replay::finish(&mut r.ctx);
        }
        let size = r.settings.shot_size;
        let (g, rec) = gfx_rec(&mut r.ctx);
        g.capture(rec, size)
            .save("/tmp/th08_shot.png")
            .expect("save shot");
        return Frame::Exit;
    }
    r.ctx.present();
    pace_log(r, now);
    crate::ascii::apply_pending_captures(&mut r.ctx.w.anm, &mut r.ctx.rec);
    // PresentFrame 0x442060: Home/P (`TH_BUTTON_HOME`) saves the last presented frame.
    if r.ctx.w.input.pressed(crate::unsorted::KEY_HOME) {
        save_snapshot(&mut r.ctx);
    }
    window.request_redraw();
    Frame::Continue
}

// GameWindow::Present: write the last presented 640×480 frame as snapshot/thNNN.bmp (24-bit, bottom-up, BI_RGB),
// choosing the first free name th000..th999.
fn save_snapshot(ctx: &mut Ctx) {
    let frame = gfx(ctx).read_frame();
    write_snapshot(&mut *ctx.host, &frame);
}

fn write_snapshot(
    host: &mut dyn crate::core::host::Host,
    frame: &image::RgbaImage,
) -> Option<String> {
    host.mkdir("snapshot");
    let names = host.list("snapshot/th");
    let path = (0..1000)
        .map(|i| format!("snapshot/th{i:03}.bmp"))
        .find(|p| !names.contains(p))?;
    host.write(&path, &snapshot_bmp(frame));
    Some(path)
}

// 40-byte BITMAPINFOHEADER + 14-byte file header, 24 bpp, bottom-up rows, no padding (640×3 is already aligned).
fn snapshot_bmp(frame: &image::RgbaImage) -> Vec<u8> {
    let (w, h) = (frame.width(), frame.height());
    let row = usize::try_from(w)
        .ok()
        .and_then(|w| w.checked_mul(3))
        .expect("snapshot width fits");
    let image_bytes = row.checked_mul(usize::try_from(h).expect("snapshot height fits")).expect("snapshot size fits");
    let file_size = u32::try_from(54 + image_bytes).expect("snapshot size fits u32");
    let mut out = Vec::with_capacity(54 + image_bytes);
    out.extend_from_slice(b"BM");
    out.extend_from_slice(&file_size.to_le_bytes());
    out.extend_from_slice(&0u32.to_le_bytes());
    out.extend_from_slice(&54u32.to_le_bytes());
    out.extend_from_slice(&40u32.to_le_bytes());
    out.extend_from_slice(&i32::try_from(w).expect("snapshot width fits i32").to_le_bytes());
    out.extend_from_slice(&i32::try_from(h).expect("snapshot height fits i32").to_le_bytes());
    out.extend_from_slice(&1u16.to_le_bytes());
    out.extend_from_slice(&24u16.to_le_bytes());
    out.extend_from_slice(&0u32.to_le_bytes());
    out.extend_from_slice(&u32::try_from(image_bytes).expect("snapshot image size fits u32").to_le_bytes());
    out.extend_from_slice(&[0u8; 16]);
    for y in (0..h).rev() {
        for x in 0..w {
            let p = frame.get_pixel(x, y);
            out.extend_from_slice(&[p.0[2], p.0[1], p.0[0]]);
        }
    }
    out
}

// Logic frames and presents per wall second, every 10 s (debug log).
fn pace_log(r: &mut Running, now: Instant) {
    if let Some((secs, frames, runs)) = r.pacer.take_stats(now, 10.0) {
        log::debug!(
            "pace: {:.2} logic frames/s, {:.2} presents/s over {secs:.1} s",
            frames as f64 / secs,
            runs as f64 / secs
        );
    }
}

// `n` logic frames before one draw (n > 1: debug `TH08_TURBO=<n>`, no frame pacing); Some: the frame ends here.
fn logic_frames(r: &mut Running, n: u32) -> Option<Frame> {
    let shot = r.settings.shot;
    for _ in 0..n {
        if shot.is_some_and(|f| r.ctx.w.frame >= f) && r.pacer.turbo() > 0 {
            break;
        }
        let can_pause = in_stage(r) && !r.ctx.w.ascii_mgr.as_ref().is_some_and(|m| m.is_paused());
        let pad_can_pause = can_pause || key_config_open(r);
        if let Some(h) = r.ctx.host_as::<crate::platform::AppHost>() {
            h.pad_can_pause = pad_can_pause;
        }
        let flow = r.ctx.calc();
        match flow {
            Flow::Continue => {}
            // GameWindow::RunFrame returns after the calc chain and SoundPlayer::PlayQueuedSounds: no draw, no Present (15 §2.2, 00 §2).
            Flow::Quit => {
                r.ctx.exit_save();
                return Some(Frame::Exit);
            }
            // Result 2 (00 §2): the program restarts in the live config's mode; this frame has no draw and no
            // Present. Port: window mode +0x22 is applied as the current fullscreen state.
            Flow::Error => {
                if let Err(e) = r.ctx.restart() {
                    log::error!("restart failed: {e:#}");
                    return Some(Frame::Exit);
                }
                // WinMain's restart loop resets the frame clock before the first frame.
                r.pacer.start(Instant::now());
                return Some(Frame::Restarted(r.ctx.w.game.cfg.windowed == 0));
            }
        }
    }
    None
}


// Time to sleep before the next frame's present deadline, measured from the pacer epoch.
const SPIN: std::time::Duration = std::time::Duration::from_micros(1500);

// Start-up error without a window to draw in.
fn print_failure(msg: &str) {
    eprintln!("th08: {msg}");
}

// Port-only fullscreen toggle keys: F11, or Enter / keypad Enter with Alt held.
fn is_fullscreen_key(alt: bool, key: PhysicalKey) -> bool {
    match key {
        PhysicalKey::Code(KeyCode::F11) => true,
        PhysicalKey::Code(KeyCode::Enter | KeyCode::NumpadEnter) => alt,
        _ => false,
    }
}

/// Canonical visible game title: kanji + U+3000 + U+FF5E + ASCII space + English subtitle + `.`.
pub const WINDOW_TITLE: &str = "東方永夜抄　～ Imperishable Night.";

// Fixed 1024×768 (4:3) windowed size; starts borderless fullscreen by default.
const WINDOWED_W: u32 = 1024;
const WINDOWED_H: u32 = 768;

fn window_attrs(fullscreen: bool, headless: bool) -> winit::window::WindowAttributes {
    let attrs = Window::default_attributes().with_title(WINDOW_TITLE);
    let attrs = crate::icon::attrs(attrs);
    let attrs = attrs
        .with_inner_size(winit::dpi::PhysicalSize::new(WINDOWED_W, WINDOWED_H))
        .with_resizable(false);
    if headless {
        // Verification harness only: keep the winit/Wayland window unmapped so it cannot cover the desktop; wgpu
        // still creates its surface from the hidden window.
        attrs.with_visible(false)
    } else {
        attrs.with_fullscreen(fullscreen.then_some(Fullscreen::Borderless(None)))
    }
}

// Game window that loads at once with these final settings (owned by the game, not installed globally).
pub fn run(source: Source, s: Settings) {
    run_app(source, s);
}

// Runs the app on the winit event loop.
fn run_app(source: Source, s: Settings) {
    let el = EventLoop::<UserEvent>::with_user_event()
        .build()
        .expect("event loop");
    run_on(el, source, s);
}

fn run_on(el: EventLoop<UserEvent>, source: Source, s: Settings) {
    let mut app = WindowApp::new(source, s);
    el.run_app(&mut app).expect("run");
}

// The app's `Ctx` always runs on a `Gfx` (resize, surface recovery, captures, screenshot).
fn gfx(ctx: &mut Ctx) -> &mut Gfx {
    gfx_rec(ctx).0
}

fn gfx_rec(ctx: &mut Ctx) -> (&mut Gfx, &mut crate::out::drawlist::Recorder) {
    let g = ctx
        .renderer
        .as_any_mut()
        .downcast_mut()
        .expect("app renderer is Gfx");
    (g, &mut ctx.rec)
}

// `TH08_DRAWLOG` in the game: plain-text draw log.
fn open_drawlog(v: &str) -> Option<crate::out::drawfmt::Writer> {
    let (path, range) = crate::out::drawfmt::parse_spec(v);
    if path.ends_with(".xz") {
        log::error!("TH08_DRAWLOG={path}: .xz draw logs are not supported; use a plain-text path");
        return None;
    }
    match std::fs::File::create(path) {
        Ok(f) => Some(crate::out::drawfmt::Writer::stream(
            Box::new(std::io::BufWriter::new(f)),
            range,
        )),
        Err(e) => {
            log::error!("TH08_DRAWLOG={path}: {e}");
            None
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    // A `Running` over the game files that plays demo 0's record as an ordinary replay; None without TH08_DIR.
    fn running(tag: &str) -> Option<Running> {
        let dir = crate::testkit::need(crate::settings::test_game_dir(), crate::testkit::NO_DATA)?;
        let src = crate::sources::native(dir);
        let base = crate::settings::get().clone();
        let load = |s: &Settings| {
            let io = s.tool_io(crate::out::drawlist::NullRenderer, &src);
            pollster::block_on(Ctx::load_with(src.clone(), io, s.core(), false)).unwrap()
        };
        let bytes = load(&base).archive.read("demorpy0.rpy").unwrap();
        let path =
            std::env::temp_dir().join(format!("th08_transport_{}_{tag}.rpy", std::process::id()));
        std::fs::write(&path, bytes).unwrap();
        let mut s = base;
        s.replay = Some(path.to_string_lossy().into_owned());
        // Own save dir per test: parallel tests would otherwise overwrite each other's score.dat.
        let saves =
            std::env::temp_dir().join(format!("th08_transport_{}_{tag}", std::process::id()));
        std::fs::create_dir_all(&saves).unwrap();
        s.save_dir = Some(saves);
        let ctx = load(&s);
        Some(Running {
            ctx,
            pacer: Pacer::new(0, false),
            settings: s,
            wake: None,
        })
    }

    // A run in stage 1 (game data and the user's settings), saving into a temp folder.
    fn stage_one(dir: std::path::PathBuf, tag: &str) -> (Running, std::path::PathBuf) {
        let src = crate::sources::native(dir);
        let mut s = crate::settings::get().clone();
        s.stage = Some(0);
        let saves = std::env::temp_dir().join(format!("th08_{tag}_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&saves);
        std::fs::create_dir_all(&saves).unwrap();
        s.save_dir = Some(saves.clone());
        let mut io = s.tool_io(crate::out::drawlist::NullRenderer, &src);
        io.host = s.app_host();
        let ctx = pollster::block_on(Ctx::load_with(src.clone(), io, s.core(), true)).unwrap();
        let r = Running {
            ctx,
            pacer: Pacer::new(0, false),
            settings: s,
            wake: None,
        };
        (r, saves)
    }

    fn state(r: &Running) -> (u64, i8, [i64; 22]) {
        let w = &r.ctx.w;
        (
            w.frame,
            w.skip_counter,
            crate::core::trace::demo_sample(&r.ctx, 0),
        )
    }

    // One presented frame as `frame` runs it, without the window.
    fn present(r: &mut Running) {
        assert!(logic_frames(r, 1).is_none());
        r.ctx.draw();
        r.ctx.present();
    }

    // The start-up load yields to the event loop: a no-op-waker poll comes back pending before it is ready.
    #[test]
    fn yield_now_is_pending_once() {
        let mut f = std::pin::pin!(crate::core::assets::yield_now());
        let mut cx = std::task::Context::from_waker(std::task::Waker::noop());
        assert!(f.as_mut().poll(&mut cx).is_pending());
        assert!(f.as_mut().poll(&mut cx).is_ready());
    }

    // A window close mid-stage writes score.dat from a clone: the game state (RNG included) is untouched.
    #[test]
    fn close_saves_from_clone() {
        let Some(mut r) = running("close") else {
            return;
        };
        for _ in 0..900 {
            present(&mut r);
        }
        assert_eq!(r.ctx.w.game.scene, crate::core::types::SceneId::Game);
        let before = state(&r);
        let rng = r.ctx.w.rng.clone();
        // Test loads skip the save files; a real run writes them, so this one does too.
        r.ctx.w.game.persist = true;
        let saved = close_save(&mut r).expect("not a tool run");
        assert_eq!(state(&r), before);
        assert_eq!(format!("{:?}", r.ctx.w.rng), format!("{rng:?}"));
        assert!(!saved.is_empty());
        // Play time comes from the wall clock, so a second save may differ; the written file must be these bytes.
        let file = r.ctx.host.read("score.dat");
        assert!(
            file.as_deref() == Some(&saved[..]),
            "score.dat {:?} bytes, saved {} bytes",
            file.as_ref().map(Vec::len),
            saved.len()
        );
        r.settings.shot = Some(1);
        assert!(close_save(&mut r).is_none());
    }

    #[test]
    fn stage_one_loads_without_assets() {
        let Some(dir) = crate::testkit::need(crate::settings::test_game_dir(), crate::testkit::NO_DATA)
        else {
            return;
        };
        let (mut r, saves) = stage_one(dir, "stage_one");
        for _ in 0..300 {
            assert!(logic_frames(&mut r, 1).is_none());
            r.ctx.draw();
            r.ctx.present();
        }
        assert_eq!(r.ctx.w.game.scene, crate::core::types::SceneId::Game);
        let _ = std::fs::remove_dir_all(&saves);
    }

    #[test]
    fn window_title_uses_canonical_unicode() {
        let t = WINDOW_TITLE;
        let chars: Vec<char> = t.chars().collect();
        assert_eq!(chars[5], '　');
        assert_eq!(chars[6], '～');
        assert_eq!(chars[7], ' ');
        assert!(t.ends_with('.'));
        assert_eq!(t, "東方永夜抄　～ Imperishable Night.");
    }

    #[test]
    fn snapshot_bmp_encoding_and_names() {
        let img = image::RgbaImage::from_fn(2, 2, |x, y| {
            image::Rgba([(x + y * 10) as u8, 20, 30, 255])
        });
        let b = snapshot_bmp(&img);
        assert_eq!(&b[..2], b"BM");
        assert_eq!(u32::from_le_bytes(b[2..6].try_into().unwrap()), 54 + 2 * 2 * 3);
        assert_eq!(u32::from_le_bytes(b[10..14].try_into().unwrap()), 54);
        assert_eq!(i32::from_le_bytes(b[18..22].try_into().unwrap()), 2);
        assert_eq!(i32::from_le_bytes(b[22..26].try_into().unwrap()), 2);
        assert_eq!(u16::from_le_bytes(b[28..30].try_into().unwrap()), 24);
        // Bottom-up BGR: bottom row first, left-to-right.
        assert_eq!(&b[54..], &[30, 20, 10, 30, 20, 11, 30, 20, 0, 30, 20, 1]);
        let mut host = crate::core::host::MemHost::default();
        assert_eq!(write_snapshot(&mut host, &img).as_deref(), Some("snapshot/th000.bmp"));
        assert_eq!(write_snapshot(&mut host, &img).as_deref(), Some("snapshot/th001.bmp"));
        assert!(host.files.contains_key("snapshot/th000.bmp"));
    }
}
