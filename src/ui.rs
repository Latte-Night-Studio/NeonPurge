//! Shared geometry for the mouse-driven menus.
//!
//! Both the update code (hit testing) and the renderer (hover / pressed state)
//! use these rectangles, so a button can never react in one place and be drawn
//! in another.

use crate::lang::Lang;
use crate::math::Vec2;
use crate::settings::{DisplayMode, Resolution};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Rect {
    pub x: i32,
    pub y: i32,
    pub w: i32,
    pub h: i32,
}

impl Rect {
    pub const fn new(x: i32, y: i32, w: i32, h: i32) -> Self {
        Self { x, y, w, h }
    }

    pub fn contains(self, p: Vec2) -> bool {
        p.is_finite()
            && p.x >= self.x as f32
            && p.y >= self.y as f32
            && p.x < (self.x + self.w) as f32
            && p.y < (self.y + self.h) as f32
    }

    pub fn cx(self) -> i32 {
        self.x + self.w / 2
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Action {
    Start,
    OpenSettings,
    Quit,
    Resume,
    Restart,
    MainMenu,
    Back,
    Display(DisplayMode),
    Resolution(Resolution),
    Language(Lang),
    Sound(bool),
}

/// Buttons on the title screen (right-hand column).
///
/// `screen_w` is the logical playfield width: `W` on desktop, wider on phones.
pub fn title_buttons(screen_w: i32) -> [(Rect, Action); 3] {
    let x = screen_w - 540;
    let w = 430;
    let h = 56;
    [
        (Rect::new(x, 300, w, h), Action::Start),
        (Rect::new(x, 370, w, h), Action::OpenSettings),
        (Rect::new(x, 440, w, h), Action::Quit),
    ]
}

/// Buttons on the pause screen.
pub fn pause_buttons(screen_w: i32) -> [(Rect, Action); 4] {
    let x = (screen_w - 360) / 2;
    let w = 360;
    let h = 54;
    [
        (Rect::new(x, 300, w, h), Action::Resume),
        (Rect::new(x, 366, w, h), Action::OpenSettings),
        (Rect::new(x, 432, w, h), Action::Restart),
        (Rect::new(x, 498, w, h), Action::MainMenu),
    ]
}

/// Buttons on the death screen.
pub fn dead_buttons(screen_w: i32) -> [(Rect, Action); 3] {
    let x = (screen_w - 360) / 2;
    let w = 360;
    let h = 52;
    [
        (Rect::new(x, 390, w, h), Action::Restart),
        (Rect::new(x, 452, w, h), Action::OpenSettings),
        (Rect::new(x, 514, w, h), Action::MainMenu),
    ]
}

/// Display-mode selector: windowed / borderless / fullscreen.
pub fn settings_display_buttons(screen_w: i32) -> [(Rect, Action); 3] {
    let y = 174;
    let w = 280;
    let h = 48;
    // Three 280 px buttons with 20 px gaps.
    let x = (screen_w - 880) / 2;
    [
        (Rect::new(x, y, w, h), Action::Display(DisplayMode::Windowed)),
        (
            Rect::new(x + 300, y, w, h),
            Action::Display(DisplayMode::Borderless),
        ),
        (
            Rect::new(x + 600, y, w, h),
            Action::Display(DisplayMode::Fullscreen),
        ),
    ]
}

/// Resolution selector. Fullscreen ignores it (the monitor decides), but the
/// value is remembered for windowed and borderless modes.
pub fn settings_resolution_buttons(screen_w: i32) -> [(Rect, Action); 5] {
    let y = 286;
    let w = 184;
    let h = 46;
    // Five 184 px buttons with 8 px gaps: 952 px in total.
    let x = (screen_w - 952) / 2;
    let mut buttons = [(Rect::new(0, 0, 0, 0), Action::Back); 5];
    for (i, resolution) in Resolution::ALL.iter().enumerate() {
        buttons[i] = (
            Rect::new(x + i as i32 * 192, y, w, h),
            Action::Resolution(*resolution),
        );
    }
    buttons
}

pub fn settings_language_buttons(screen_w: i32) -> [(Rect, Action); 2] {
    // The Android screen skips the display and resolution rows, so the
    // remaining controls move up into the free space.
    let y = if cfg!(target_os = "android") { 292 } else { 392 };
    let w = 280;
    let h = 48;
    // Two 280 px buttons with a 20 px gap.
    let x = (screen_w - 580) / 2;
    [
        (Rect::new(x, y, w, h), Action::Language(Lang::Uk)),
        (Rect::new(x + 300, y, w, h), Action::Language(Lang::En)),
    ]
}

pub fn settings_sound_buttons(screen_w: i32) -> [(Rect, Action); 2] {
    let y = if cfg!(target_os = "android") { 426 } else { 500 };
    let w = 200;
    let h = 46;
    // Two 200 px buttons with a 40 px gap.
    let x = (screen_w - 440) / 2;
    [
        (Rect::new(x, y, w, h), Action::Sound(true)),
        (Rect::new(x + 240, y, w, h), Action::Sound(false)),
    ]
}

pub fn settings_back_button(screen_w: i32) -> (Rect, Action) {
    let y = if cfg!(target_os = "android") { 520 } else { 580 };
    (Rect::new((screen_w - 300) / 2, y, 300, 50), Action::Back)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::game::{H, W};

    fn all_menus(screen_w: i32) -> Vec<Vec<(Rect, Action)>> {
        vec![
            title_buttons(screen_w).to_vec(),
            pause_buttons(screen_w).to_vec(),
            dead_buttons(screen_w).to_vec(),
            settings_display_buttons(screen_w).to_vec(),
            settings_resolution_buttons(screen_w).to_vec(),
            settings_language_buttons(screen_w).to_vec(),
            settings_sound_buttons(screen_w).to_vec(),
            vec![settings_back_button(screen_w)],
        ]
    }

    /// Desktop width plus a wide phone in landscape.
    const WIDTHS: [i32; 2] = [W, 1600];

    #[test]
    fn buttons_stay_on_screen() {
        for screen_w in WIDTHS {
            for menu in all_menus(screen_w) {
                for (r, _) in menu {
                    assert!(r.x >= 0 && r.y >= 0, "button starts off-screen: {r:?}");
                    assert!(
                        r.x + r.w <= screen_w,
                        "button overflows right: {r:?} (width {screen_w})"
                    );
                    assert!(r.y + r.h <= H, "button overflows bottom: {r:?}");
                }
            }
        }
    }

    #[test]
    fn buttons_inside_one_menu_do_not_overlap() {
        for screen_w in WIDTHS {
            for menu in all_menus(screen_w) {
                for i in 0..menu.len() {
                    for j in (i + 1)..menu.len() {
                        let a = menu[i].0;
                        let b = menu[j].0;
                        let overlap = a.x < b.x + b.w
                            && b.x < a.x + a.w
                            && a.y < b.y + b.h
                            && b.y < a.y + a.h;
                        assert!(!overlap, "buttons overlap: {a:?} and {b:?}");
                    }
                }
            }
        }
    }

    #[test]
    fn every_resolution_has_a_button() {
        let buttons = settings_resolution_buttons(W);
        for (i, resolution) in Resolution::ALL.iter().enumerate() {
            assert_eq!(buttons[i].1, Action::Resolution(*resolution));
        }
        assert!(buttons
            .iter()
            .all(|(rect, _)| rect.w > 0 && rect.h > 0));
    }

    #[test]
    fn hit_testing_uses_the_whole_rectangle() {
        let r = Rect::new(10, 20, 100, 50);
        assert!(r.contains(Vec2::new(10.0, 20.0)));
        assert!(r.contains(Vec2::new(109.9, 69.9)));
        assert!(!r.contains(Vec2::new(110.0, 40.0)));
        assert!(!r.contains(Vec2::new(40.0, 70.0)));
        assert!(!r.contains(Vec2::new(f32::NAN, 40.0)));
    }
}
