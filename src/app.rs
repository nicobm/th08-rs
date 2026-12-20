//! Window and message loop on winit (00 §1, §2: WinMain 0x4418C0, `Frame_Run` 0x441E70 pacing); plus debug run modes.

use crate::core::assets::Source;
use crate::core::game::{AudioState, Ctx};
use crate::core::task::Flow;
use crate::pacer::{Pacer, Tick};
use crate::render::gfx::Gfx;
use crate::settings::Settings;
use std::sync::Arc;
use std::sync::atomic::{AtomicU32, Ordering};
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
    // Grid origin of the debug `present_hz` vsync.
    vsync_epoch: Instant,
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
    // Start-up failed; shown in a message box.
    Failed { msg: String },
}

// The `Failed` event for a start-up error.
async fn failed(e: anyhow::Error) -> UserEvent {
    log::error!("startup failed: {e:#}");
    UserEvent::Failed {
        msg: format!("{e:#}"),
    }
}

struct App {
    shell: Shell,
    // Created at the first `Resumed`, with the event loop's display handle (every device's wgpu instance gets it).
    window: Option<Arc<Window>>,
    // Bumped at each `Suspended`: a device made before the native window changed has a dead surface.
    surface_gen: Arc<AtomicU32>,
    // `surface_gen` when the running start-up step began.
    step_gen: u32,
    // The start-up step, polled from the event loop so the load never blocks it.
    step: Option<std::pin::Pin<Box<dyn std::future::Future<Output = UserEvent>>>>,
    // The start-up settings, cloned into `Running`.
    setup: Settings,
    // The game data for this direct start.
    source: Source,
    // Between `Suspended` and the next `Resumed` (no surface, no logic frames).
    suspended: bool,
    // The refresh rate the window's monitor last reported (Hz), logged on change.
    refresh_hz: Option<Option<f64>>,
    display: Display,
}

// Port display: Alt held; the fullscreen state, owned here (`set_fullscreen`).
#[derive(Clone, Copy)]
struct Display {
    alt: bool,
    fullscreen: bool,
}

async fn load(source: Source, gfx: Gfx, s: Settings) -> anyhow::Result<Box<Running>> {
    // `TH08_DRAWLOG`: the draw log writer is opened here and passed in.
    let drawlog = s.drawlog.as_deref().and_then(open_drawlog);
    // The system CJK font is read off the main thread while the game loads, so the first text frame does not wait.
    let font = {
        let f = s.font.clone();
        std::thread::spawn(move || {
            crate::render::text::system_font(f.as_deref());
        })
    };
    crate::core::assets::yield_now().await;
    let renderer: Box<dyn crate::core::drawlist::Renderer> = Box::new(gfx);
    crate::core::assets::yield_now().await;
    let device = crate::audio::audio::Audio::new(source.clone(), s.audio());
    let audio: Box<dyn crate::core::game::AudioOut> = Box::new(device);
    crate::core::assets::yield_now().await;
    let io = crate::core::game::Io {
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
        pacer: Pacer::new(s.turbo),
        vsync_epoch: Instant::now(),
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

impl ApplicationHandler<UserEvent> for App {
    fn resumed(&mut self, el: &ActiveEventLoop) {
        if self.window.is_some() {
            return self.reattach();
        }
        let window = Arc::new(
            el.create_window(window_attrs(self.display.fullscreen))
                .expect("window"),
        );
        self.window = Some(window.clone());
        let display = el.owned_display_handle();
        let vsync = self.setup.vsync;
        let s = self.setup.clone();
        let source = self.source.clone();
        let surface_gen = self.surface_gen.clone();
        let start_gen = surface_gen.load(Ordering::Relaxed);
        self.spawn(el, async move {
            let mut g = match Gfx::new(window.clone(), display.clone(), vsync).await {
                Ok(g) => g,
                Err(e) => return failed(e).await,
            };
            crate::out::drawlist::Renderer::set_font(&mut g, s.font.as_deref());
            // A suspend while the device was being made leaves no usable surface until `fix_surface` in `Ready`.
            if surface_gen.load(Ordering::Relaxed) == start_gen {
                // no extra start-up frame
            }
            match load(source, g, s).await {
                Ok(r) => UserEvent::Ready(r),
                Err(e) => failed(e).await,
            }
        });
    }

    // The native window is gone (suspended): drop the surface, freeze logic, pause audio and write score.dat from a
    // World clone (the process may be killed while suspended; a live save would draw RNG).
    fn suspended(&mut self, _: &ActiveEventLoop) {
        log::info!("lifecycle: suspended");
        self.suspended = true;
        self.surface_gen.fetch_add(1, Ordering::Relaxed);
        match &mut self.shell {
            Shell::Running(r) => {
                r.pacer.suspend();
                gfx(&mut r.ctx).detach();
                let n = r.ctx.save_from_clone().len();
                log::info!("suspend: score.dat saved from a World clone ({n} bytes)");
            }
            Shell::Loading => {}
        }
        self.sync_audio();
    }

    fn user_event(&mut self, el: &ActiveEventLoop, ev: UserEvent) {
        let fix = surface_fix(
            self.step_gen,
            self.surface_gen.load(Ordering::Relaxed),
            self.suspended,
        );
        match ev {
            UserEvent::Ready(mut r) => {
                self.fix_surface(gfx(&mut r.ctx), fix);
                r.ctx.start();
                r.ctx.set_windowed(!self.display.fullscreen);
                r.pacer.start(Instant::now());
                if self.suspended {
                    r.pacer.suspend();
                } else {
                    self.window().request_redraw();
                }
                self.shell = Shell::Running(r);
                self.refresh_display();
                self.sync_audio();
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
        match &ev {
            WindowEvent::Resized(_) | WindowEvent::ScaleFactorChanged { .. } | WindowEvent::Moved(_) => {
                self.refresh_display();
            }
            WindowEvent::Focused(f) => {
                if !*f {
                    self.display.alt = false;
                }
                self.sync_audio();
            }
            _ => {}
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

impl App {
    fn new(source: Source, s: Settings) -> Self {
        App {
            shell: Shell::Loading,
            window: None,
            surface_gen: Arc::new(AtomicU32::new(0)),
            step_gen: 0,
            step: None,
            display: Display {
                alt: false,
                fullscreen: true,
            },
            setup: s,
            source,
            suspended: false,
            refresh_hz: None,
        }
    }

    fn window(&self) -> &Arc<Window> {
        self.window.as_ref().expect("window")
    }

    // Runs a start-up step; its event arrives as a user event. Native: polled from `about_to_wait` between window
    // events.
    fn spawn(
        &mut self,
        el: &ActiveEventLoop,
        fut: impl std::future::Future<Output = UserEvent> + 'static,
    ) {
        self.step_gen = self.surface_gen.load(Ordering::Relaxed);
        {
            self.step = Some(Box::pin(fut));
            self.poll_step(el);
        }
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

    // A device from a start-up step: a native window that went away during the load left it a surface on the old
    // window.
    fn fix_surface(&self, g: &mut Gfx, fix: SurfaceFix) {
        match fix {
            SurfaceFix::Keep => {}
            SurfaceFix::Detach => g.detach(),
            SurfaceFix::Reattach => {
                log::info!("lifecycle: the window changed during start-up; new surface");
                g.detach();
                if let Err(e) = g.attach(self.window().clone()) {
                    log::error!("surface: {e:#}");
                }
            }
        }
    }

    // A second `Resumed`: a new surface for the native window on the same device; pacer deadline restarts at now.
    fn reattach(&mut self) {
        if !std::mem::take(&mut self.suspended) {
            return;
        }
        log::info!("lifecycle: resumed");
        let window = self.window().clone();
        let res = match &mut self.shell {
            Shell::Running(r) => gfx(&mut r.ctx).attach(window.clone()),
            Shell::Loading => Ok(()),
        };
        if let Err(e) = res {
            log::error!("surface: {e:#}");
        }
        if let Shell::Running(r) = &mut self.shell {
            r.pacer.resume(Instant::now());
        }
        self.sync_audio();
        self.refresh_display();
        window.request_redraw();
    }

    // What the output does: closed in the background, else playing.
    fn sync_audio(&mut self) {
        let state = if self.suspended {
            AudioState::Closed
        } else {
            AudioState::Playing
        };
        if let Shell::Running(r) = &mut self.shell {
            r.ctx.audio.set_state(state);
        }
    }

    // The window's monitor refresh rate: logged when it changes, handed to the game's pacer (`present_hz` overrides).
    fn refresh_display(&mut self) {
        let Some(w) = &self.window else { return };
        let hz = w
            .current_monitor()
            .and_then(|m| m.refresh_rate_millihertz())
            .map(|mhz| f64::from(mhz) / 1000.0);
        if self.refresh_hz != Some(hz) {
            match hz {
                Some(hz) => log::info!("display: {hz:.2} Hz"),
                None => log::info!("display: refresh rate unknown"),
            }
            self.refresh_hz = Some(hz);
        }
        if let Shell::Running(r) = &mut self.shell {
            let sim = r.settings.present_hz.map(f64::from);
            r.pacer.set_display_hz(sim.or(hz));
        }
    }

    // The one fullscreen owner: F11 / Alt+Enter and the game's restart land here.
    fn set_fullscreen(&mut self, on: bool) {
        self.display.fullscreen = on;
        self.window()
            .set_fullscreen(on.then_some(Fullscreen::Borderless(None)));
        if let Shell::Running(r) = &mut self.shell {
            r.ctx.set_windowed(!self.display.fullscreen);
        }
    }

    // A start-up error: a message box and exit. Tool runs only log it and exit.
    fn report_failure(&mut self, el: &ActiveEventLoop, msg: &str) {
        let tool = self.setup.is_tool_run();
        if !tool {
            crate::crashlog::report("start-up failure", msg, None);
        }
        if tool {
            std::process::exit(1);
        }
        message_box(&format!("El juego no pudo iniciarse:\n{msg}"));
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
                Frame::Continue => {}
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

// Closing the window mid-game: score.dat is written from a World clone (play time, card history, unlocks since the
// last save point). Tool `replay_save`: the recording is still written.
fn close(r: &mut Running, el: &ActiveEventLoop) {
    if r.ctx.core.replay_save.is_some() && r.ctx.w.game.scene == crate::core::types::SceneId::Game {
        crate::core::replay::finish(&mut r.ctx);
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

// One redraw of the running game: Frame_Run timing (00 §2, pacer.rs), the logic frames, draw and Present.
fn frame(r: &mut Running, window: &Window) -> Frame {
    let now = Instant::now();
    r.wake = None;
    let shot = r.settings.shot;
    let (per_draw, draws) = match r.pacer.poll(now) {
        Tick::Run { per_draw, draws } => (per_draw, draws),
        Tick::Suspended => return Frame::Continue,
        // Native: the event loop sleeps until SPIN before the deadline, then ≤ 1 ms sleeps for Sleep(0).
        Tick::Wait(left) => {
            {
                if let Some(d) = r.pacer.next_deadline()
                    && d > now + SPIN
                {
                    r.wake = Some(d - SPIN);
                    return Frame::Continue;
                }
                std::thread::sleep(std::time::Duration::from_secs_f64(left.min(0.001)));
            }
            window.request_redraw();
            return Frame::Continue;
        }
    };
    let frozen = false;
    let size = window.inner_size();
    if let Some(f) = run_batch(r, per_draw, draws, frozen) {
        return f;
    }
    gfx(&mut r.ctx).resize(size.width, size.height);
    r.ctx.draw();
    // Debug `TH08_SHOT` frame (`TH08_SHOT_SIZE=WxH`: through the window's scaling blit).
    if shot.is_some_and(|f| r.ctx.w.frame >= f) {
        let size = r.settings.shot_size;
        let (g, rec) = gfx_rec(&mut r.ctx);
        g.capture(rec, size)
            .save("/tmp/th08_shot.png")
            .expect("save shot");
        return Frame::Exit;
    }
    r.pacer
        .record_work(now.elapsed().as_secs_f64(), per_draw * draws);
    r.ctx.present();
    if let Some(hz) = r.settings.present_hz {
        sim_vsync(r.vsync_epoch, f64::from(hz));
    }
    pace_log(r, now);
    crate::core::ascii::apply_pending_captures(&mut r.ctx.w.anm, &mut r.ctx.rec);
    window.request_redraw();
    Frame::Continue
}

// Debug `present_hz`: the present blocks until the next tick of an `hz` grid, like Fifo on such a display.
fn sim_vsync(epoch: Instant, hz: f64) {
    let t = epoch.elapsed().as_secs_f64();
    let next = ((t * hz + 1e-6).floor() + 1.0) / hz;
    std::thread::sleep(std::time::Duration::from_secs_f64(next - t));
}

// Logic frames and presents per wall second, every 10 s (info with `present_hz`, else debug).
fn pace_log(r: &mut Running, now: Instant) {
    let Some((secs, frames, runs)) = r.pacer.take_stats(now, 10.0) else {
        return;
    };
    let level = if r.settings.present_hz.is_some() {
        log::Level::Info
    } else {
        log::Level::Debug
    };
    log::log!(
        level,
        "pace: {:.2} logic frames/s, {:.2} presents/s over {secs:.1} s{}",
        frames as f64 / secs,
        runs as f64 / secs,
        if r.pacer.is_catching_up() {
            " (catch-up)"
        } else {
            ""
        }
    );
}

// Pacer catch-up below 60 Hz: `draws` × (`per_draw` logic frames, draw); every draw but the last runs with emit
// off (draw-phase steps only), the last is the caller's, recorded and presented.
fn run_batch(
    r: &mut Running,
    per_draw: u32,
    draws: u32,
    frozen: bool,
) -> Option<Frame> {
    for d in 0..draws {
        if let Some(f) = logic_frames(r, per_draw, frozen) {
            return Some(f);
        }
        if d + 1 == draws {
            break;
        }
        r.ctx.set_emit(false);
        r.ctx.draw();
        r.ctx.set_emit(true);
    }
    None
}

// `n` logic frames before one draw (n > 1: debug `TH08_TURBO=<n>`, no frame pacing); Some: the frame ends here.
fn logic_frames(r: &mut Running, n: u32, frozen: bool) -> Option<Frame> {
    let shot = r.settings.shot;
    for _ in 0..n {
        if shot.is_some_and(|f| r.ctx.w.frame >= f) && r.pacer.turbo() > 0 {
            break;
        }
        let can_pause = in_stage(r) && !r.ctx.w.ascii_mgr.as_ref().is_some_and(|m| m.is_paused());
        if let Some(h) = r.ctx.host_as::<crate::platform::AppHost>() {
            h.pad_can_pause = can_pause;
        }
        let flow = if frozen { Flow::Continue } else { r.ctx.calc() };
        if let Some(h) = r.ctx.host_as::<crate::platform::AppHost>() {
            h.clock.frame();
        }
        match flow {
            Flow::Continue => {}
            // Frame_Run returns after the calc chain and Sound_Update: no draw, no Present (15 §2.2, 00 §2).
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
                return Some(Frame::Restarted(r.ctx.w.game.cfg.windowed == 0));
            }
        }
    }
    None
}

// A replay (not an attract demo) is playing.
#[cfg(test)]
fn replay_active(ctx: &Ctx) -> bool {
    let g = &ctx.w.game;
    g.replay() && g.rpy.is_some() && !g.has(crate::core::gamemgr::GameFlags::DEMO)
}

// Time to sleep before the next frame's present deadline, measured from the pacer epoch.
const SPIN: std::time::Duration = std::time::Duration::from_micros(1500);

// Start-up error without a window to draw in.
fn message_box(msg: &str) {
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

/// Original Japanese window title (without version suffix).
pub const WINDOW_TITLE: &str = "東方永夜抄 ～ Imperishable Night";

// Fixed 1024×768 (4:3) windowed size; starts borderless fullscreen by default.
fn window_attrs(fullscreen: bool) -> winit::window::WindowAttributes {
    let attrs = Window::default_attributes().with_title(WINDOW_TITLE);
    let attrs = crate::icon::attrs(attrs);
    attrs
        .with_inner_size(winit::dpi::LogicalSize::new(1024.0, 768.0))
        .with_resizable(false)
        .with_fullscreen(fullscreen.then_some(Fullscreen::Borderless(None)))
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum SurfaceFix {
    Keep,
    Detach,
    Reattach,
}

// What a device made by a start-up step that began at `made_at` needs now: none while suspended, a new one when a
// `Suspended` came in between.
fn surface_fix(made_at: u32, now: u32, suspended: bool) -> SurfaceFix {
    if suspended {
        SurfaceFix::Detach
    } else if made_at != now {
        SurfaceFix::Reattach
    } else {
        SurfaceFix::Keep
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
    let mut app = App::new(source, s);
    el.run_app(&mut app).expect("run");
}

// The app's `Ctx` always runs on a `Gfx` (resize, surface attach / detach, screenshot).
fn gfx(ctx: &mut Ctx) -> &mut Gfx {
    gfx_rec(ctx).0
}

fn gfx_rec(ctx: &mut Ctx) -> (&mut Gfx, &mut crate::core::drawlist::Recorder) {
    let g = ctx
        .renderer
        .as_any_mut()
        .downcast_mut()
        .expect("app renderer is Gfx");
    (g, &mut ctx.rec)
}

// `TH08_DRAWLOG` in the game: plain text only (`.xz` logs are written by the tools, which own liblzma).
fn open_drawlog(v: &str) -> Option<crate::core::drawfmt::Writer> {
    let (path, range) = crate::core::drawfmt::parse_spec(v);
    if path.ends_with(".xz") {
        log::error!(
            "TH08_DRAWLOG={path}: the game writes plain text; use the session / drawrun tools for .xz logs"
        );
        return None;
    }
    match std::fs::File::create(path) {
        Ok(f) => Some(crate::core::drawfmt::Writer::stream(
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
            let io = s.tool_io(crate::core::drawlist::NullRenderer, &src);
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
            pacer: Pacer::new(0),
            vsync_epoch: Instant::now(),
            settings: s,
            wake: None,
        })
    }

    // A run in stage 1 (game data and the user's settings), saving into a temp folder.
    fn stage_one(dir: std::path::PathBuf, tag: &str) -> (Running, std::path::PathBuf) {
        let src = crate::sources::native(dir);
        let mut s = crate::settings::get().clone();
        s.set_from(crate::settings::Origin::Cli, "stage", "1")
            .unwrap();
        let saves = std::env::temp_dir().join(format!("th08_{tag}_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&saves);
        std::fs::create_dir_all(&saves).unwrap();
        s.save_dir = Some(saves.clone());
        let mut io = s.tool_io(crate::core::drawlist::NullRenderer, &src);
        io.host = s.app_host();
        let ctx = pollster::block_on(Ctx::load_with(src.clone(), io, s.core(), true)).unwrap();
        let r = Running {
            ctx,
            pacer: Pacer::new(0),
            vsync_epoch: Instant::now(),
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
    fn present(r: &mut Running, per_draw: u32, draws: u32) {
        assert!(run_batch(r, per_draw, draws, false).is_none());
        r.ctx.draw();
        r.ctx.present();
    }

    // 4× catch-up: the same states as 1× at every fourth frame (each logic frame keeps its draw).
    #[test]
    fn four_x_matches_one_x() {
        const N: usize = 1600;
        let Some(mut a) = running("4x_a") else {
            return;
        };
        let mut b = running("4x_b").unwrap();
        let mut want = Vec::new();
        for _ in 0..N {
            present(&mut a, 1, 1);
            want.push(state(&a));
        }
        assert!(replay_active(&a.ctx) && a.ctx.w.game.scene == crate::core::types::SceneId::Game);
        for k in 0..N / 4 {
            present(&mut b, 1, 4);
            assert_eq!(state(&b), want[4 * k + 3], "4× batch {k}");
        }
        assert!(want[N - 1].2[0] > 600, "game frames {}", want[N - 1].2[0]);
    }

    #[test]
    fn surface_fix_after_suspend() {
        assert_eq!(surface_fix(0, 0, false), SurfaceFix::Keep);
        assert_eq!(surface_fix(0, 1, false), SurfaceFix::Reattach);
        assert_eq!(surface_fix(0, 1, true), SurfaceFix::Detach);
        assert_eq!(surface_fix(3, 3, true), SurfaceFix::Detach);
        assert_eq!(surface_fix(u32::MAX, 0, false), SurfaceFix::Reattach);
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
            present(&mut r, 1, 1);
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
            assert!(logic_frames(&mut r, 1, false).is_none());
            r.ctx.draw();
            r.ctx.present();
        }
        assert_eq!(r.ctx.w.game.scene, crate::core::types::SceneId::Game);
        let _ = std::fs::remove_dir_all(&saves);
    }
}
