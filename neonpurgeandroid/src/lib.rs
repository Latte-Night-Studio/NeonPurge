//! NEON PURGE for Android.
//!
//! This crate wraps the desktop game in a `NativeActivity`: it reuses every
//! shared module (gameplay, rendering, menus, language, sound synthesis) and
//! only replaces the window, the input source and the save-file location.
//!
//! The game draws into a software buffer whose width is chosen from the
//! device's aspect ratio, so a tall phone gets a wider playfield instead of a
//! stretched image. Each frame is then scaled uniformly to cover the whole
//! `ANativeWindow` surface: full screen, no black bars, no distortion. Touch
//! coordinates are mapped through the exact same transform.

// The shared modules are also compiled into the desktop host, which uses a
// few helpers (stats, display switching, forced death) that the Android build
// does not need. Silencing them crate-wide is more honest than scattering
// cfg_attr attributes through shared code.
#![allow(dead_code)]

#[path = "../../src/audio.rs"]
mod audio;
#[path = "../../src/canvas.rs"]
mod canvas;
#[path = "../../src/font.rs"]
mod font;
#[path = "../../src/game/mod.rs"]
mod game;
#[path = "../../src/lang.rs"]
mod lang;
#[path = "../../src/math.rs"]
mod math;
#[path = "../../src/settings.rs"]
mod settings;
#[path = "../../src/ui.rs"]
mod ui;

mod storage;
mod touch;

use std::time::{Duration, Instant};

use android_activity::input::{InputEvent, KeyAction, Keycode};
use android_activity::{AndroidApp, InputStatus, MainEvent, PollEvent};
use ndk::hardware_buffer_format::HardwareBufferFormat;
use ndk::native_window::NativeWindow;

use audio::Audio;
use canvas::Canvas;
use game::{Game, State, H, W};
use touch::Touch;

/// 60 updates per second, matching the desktop build's target frame rate.
const FRAME: Duration = Duration::from_nanos(1_000_000_000 / 60);
/// How long the event loop may sleep while the app is in the background.
const IDLE_WAIT: Duration = Duration::from_millis(100);

#[no_mangle]
fn android_main(app: AndroidApp) {
    // Settings and the high score live in the app's private data directory;
    // the shared code asks `crate::storage` for those paths.
    if let Some(dir) = app.internal_data_path() {
        storage::init(dir);
    }

    // The playfield width is chosen once, when the first real surface size is
    // known. Until then the game and its buffer stay unbuilt.
    let mut game: Option<Game> = None;
    let mut canvas: Option<Canvas> = None;
    let mut audio = Audio::new();
    let mut touch = Touch::new();
    let mut presenter = Presenter::new();

    let mut window: Option<NativeWindow> = None;
    let mut surface_size = (0, 0);
    let mut paused = false;
    let mut redraw = true;
    let mut running = true;
    let mut last = Instant::now();

    while running {
        let timeout = if paused || window.is_none() {
            IDLE_WAIT
        } else {
            FRAME
        };

        app.poll_events(Some(timeout), |event| match event {
            PollEvent::Main(MainEvent::InputAvailable) => {}
            PollEvent::Main(main_event) => match main_event {
                MainEvent::InitWindow { .. } => {
                    window = app.native_window();
                    surface_size = (0, 0);
                    redraw = true;
                }
                MainEvent::TerminateWindow { .. } => {
                    window = None;
                    surface_size = (0, 0);
                }
                MainEvent::WindowResized { .. }
                | MainEvent::RedrawNeeded { .. }
                | MainEvent::ContentRectChanged { .. }
                | MainEvent::InsetsChanged { .. } => redraw = true,
                MainEvent::Pause | MainEvent::Stop | MainEvent::LostFocus => {
                    paused = true;
                    touch.cancel();
                }
                MainEvent::Resume { .. } | MainEvent::Start | MainEvent::GainedFocus => {
                    paused = false;
                    redraw = true;
                }
                MainEvent::Destroy => running = false,
                _ => {}
            },
            _ => {}
        });

        // Input events are drained even while paused so that the queue never
        // backs up; the touch layer drops contacts when the activity sleeps.
        if let Some(win) = window.as_ref() {
            let (width, height) = (win.width(), win.height());
            if width > 0 && height > 0 {
                if (width, height) != surface_size {
                    // R8G8B8A8 maps to the 0xRRGGBB colours the software
                    // canvas already uses.
                    let _ = win.set_buffers_geometry(
                        width,
                        height,
                        Some(HardwareBufferFormat::R8G8B8A8_UNORM),
                    );
                    surface_size = (width, height);
                    redraw = true;
                }
                if game.is_none() {
                    // Match the playfield to the device so the frame can be
                    // scaled uniformly to full screen without stretching.
                    let content_w = content_width(width, height);
                    canvas = Some(Canvas::new(content_w, H));
                    game = Some(Game::with_width(content_w));
                }
                if let Some(active) = game.as_ref() {
                    touch.set_viewport(width as usize, height as usize, active.width());
                }
            }
        }
        let menu_state = game.as_ref().map_or(State::Title, |g| g.state());
        if let Ok(mut events) = app.input_events_iter() {
            loop {
                let read = events.next(|event| match event {
                    InputEvent::MotionEvent(motion) => {
                        touch.motion(motion, menu_state);
                        InputStatus::Handled
                    }
                    InputEvent::KeyEvent(key) => {
                        if key.action() == KeyAction::Down
                            && matches!(key.key_code(), Keycode::Back | Keycode::Escape)
                        {
                            // Android has no Esc key, so Back doubles as pause,
                            // back and quit depending on where the player is.
                            if menu_state == State::Title {
                                if let Some(active) = game.as_mut() {
                                    active.quit = true;
                                }
                            } else {
                                touch.press_pause();
                            }
                            InputStatus::Handled
                        } else {
                            InputStatus::Unhandled
                        }
                    }
                    _ => InputStatus::Unhandled,
                });
                if !read {
                    break;
                }
            }
        }

        if game.as_ref().map_or(false, |g| g.quit) {
            running = false;
        }
        if !running {
            break;
        }

        let Some(win) = window.as_ref() else {
            last = Instant::now();
            continue;
        };
        if paused {
            last = Instant::now();
            continue;
        }

        let now = Instant::now();
        let elapsed = now.saturating_duration_since(last);
        if elapsed < FRAME && !redraw {
            continue;
        }

        if elapsed >= FRAME {
            last = now;
            let mut quit = false;
            if let Some(active) = game.as_mut() {
                let input = touch.build_input(active);
                active.update(elapsed.as_secs_f32().min(1.0 / 20.0), &input);
                audio.set_muted(active.sound_muted());
                for sound in active.drain_sounds() {
                    audio.play(sound);
                }
                quit = active.quit;
            }
            if quit {
                break;
            }
        }

        let (Some(active), Some(frame)) = (game.as_mut(), canvas.as_mut()) else {
            last = Instant::now();
            continue;
        };
        active.draw(frame);
        if active.state() == State::Playing {
            touch.draw(
                frame,
                lang::text(active.settings().lang),
                active.weapon_index(),
            );
        }
        presenter.present(win, frame);
        redraw = false;
    }
}

/// Logical playfield width that matches the surface aspect, so the frame can
/// fill the screen uniformly instead of being stretched.
///
/// The logical height stays at `H`; the width follows the device ratio. Very
/// narrow surfaces fall back to the desktop width so the arena never shrinks
/// below the layout the shared HUD and menus expect.
fn content_width(surface_w: i32, surface_h: i32) -> i32 {
    if surface_w <= 0 || surface_h <= 0 {
        return W;
    }
    let width = (H as f32 * surface_w as f32 / surface_h as f32).round() as i32;
    width.max(W)
}

/// Blits the logical canvas into the native window with a uniform "cover"
/// scale: the frame fills the surface edge to edge and keeps its aspect ratio,
/// so nothing is stretched. Because the playfield width already matches the
/// device aspect, the amount cropped is at most a pixel.
struct Presenter {
    xmap: Vec<usize>,
    ymap: Vec<usize>,
}

impl Presenter {
    fn new() -> Self {
        Self {
            xmap: Vec::new(),
            ymap: Vec::new(),
        }
    }

    fn present(&mut self, window: &NativeWindow, canvas: &Canvas) {
        let mut buffer = match window.lock(None) {
            Ok(buffer) => buffer,
            Err(_) => return,
        };
        let width = buffer.width();
        let height = buffer.height();
        let stride = buffer.stride();
        if width == 0 || height == 0 || stride < width {
            return;
        }

        let bits = buffer.bits();
        if bits.is_null() {
            return;
        }
        let pixels = unsafe { std::slice::from_raw_parts_mut(bits as *mut u32, stride * height) };

        let cw = canvas.w.max(1) as usize;
        let ch = canvas.h.max(1) as usize;
        let scale = (width as f32 / cw as f32).max(height as f32 / ch as f32);
        if !scale.is_finite() || scale <= 0.0 {
            return;
        }
        // Source rectangle that ends up on screen; any surplus is cropped
        // evenly from both sides.
        let src_w = width as f32 / scale;
        let src_h = height as f32 / scale;
        let off_x = (cw as f32 - src_w) * 0.5;
        let off_y = (ch as f32 - src_h) * 0.5;

        self.xmap.resize(width, 0);
        for (x, slot) in self.xmap.iter_mut().enumerate() {
            let sx = ((x as f32 + 0.5) / scale + off_x) as usize;
            *slot = sx.min(cw - 1);
        }
        self.ymap.resize(height, 0);
        for (y, slot) in self.ymap.iter_mut().enumerate() {
            let sy = ((y as f32 + 0.5) / scale + off_y) as usize;
            *slot = sy.min(ch - 1);
        }

        for (dy, &sy) in self.ymap.iter().enumerate() {
            let row = dy * stride;
            let src = sy * cw;
            for (dx, &sx) in self.xmap.iter().enumerate() {
                let colour = canvas.px[src + sx];
                // The native buffer is RGBA8888 in memory: R, G, B, A bytes.
                pixels[row + dx] = 0xFF00_0000
                    | ((colour & 0xFF) << 16)
                    | (colour & 0x00FF_00)
                    | ((colour >> 16) & 0xFF);
            }
            // The surface can be wider than the visible area (stride padding).
            pixels[row + width..row + stride].fill(0xFF00_0000);
        }
    }
}
