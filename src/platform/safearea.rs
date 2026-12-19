//! Window safe area: `screen_margin` insets around the game viewport.

pub use crate::render::gfx::SafeArea;
use winit::window::Window;

// Insets of the window plus `margin_dp` (dp, × the scale factor) on every edge.
#[expect(
    clippy::cast_sign_loss,
    reason = "margin and scale factor are positive"
)]
pub fn read(window: &Window, margin_dp: u32) -> SafeArea {
    let m = (f64::from(margin_dp) * window.scale_factor()).round() as u32;
    SafeArea {
        left: m,
        top: m,
        right: m,
        bottom: m,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sa(l: u32, t: u32, r: u32, b: u32) -> SafeArea {
        SafeArea {
            left: l,
            top: t,
            right: r,
            bottom: b,
        }
    }

    #[test]
    fn safe_rect() {
        assert_eq!(sa(0, 0, 0, 0).rect(640, 480), [0.0, 0.0, 640.0, 480.0]);
        assert_eq!(
            sa(106, 0, 32, 72).rect(2712, 1220),
            [106.0, 0.0, 2574.0, 1148.0]
        );
        assert_eq!(sa(900, 0, 900, 0).rect(1000, 10), [900.0, 0.0, 1.0, 10.0]);
    }
}
