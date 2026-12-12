//! Looks the same on a laptop, a 3440x1440 ultrawide or a 4K screen: the
//! layout is designed for a 1080-pixel-high window and scaled to its height
//! (logical pixels, so Windows' own display scaling is already included).

use bevy::camera::ScalingMode;
use bevy::prelude::*;

/// The window height the layout is designed for.
pub const REFERENCE_HEIGHT: f32 = 1080.0;

/// UI scale for a window `height` logical pixels high.
pub fn ui_scale_for(height: f32) -> f32 {
    if !height.is_finite() || height <= 0.0 {
        return 1.0;
    }
    (height / REFERENCE_HEIGHT).clamp(0.75, 3.0)
}

/// World units per mouse pixel, so dragging moves the map with the cursor.
pub fn world_per_pixel(window_height: f32, zoom: f32) -> f32 {
    if !window_height.is_finite() || window_height <= 0.0 {
        return zoom;
    }
    REFERENCE_HEIGHT / window_height * zoom
}

/// A 2D camera that always shows `REFERENCE_HEIGHT` world units of height.
pub fn camera_projection() -> Projection {
    Projection::Orthographic(OrthographicProjection {
        scaling_mode: ScalingMode::FixedVertical {
            viewport_height: REFERENCE_HEIGHT,
        },
        scale: 1.25,
        ..OrthographicProjection::default_2d()
    })
}

pub fn maximize_window(mut windows: Query<&mut Window>) {
    for mut window in &mut windows {
        window.set_maximized(true);
    }
}

pub fn fit_ui_to_window(windows: Query<&Window>, mut ui_scale: ResMut<UiScale>) {
    if let Some(window) = windows.iter().next() {
        let scale = ui_scale_for(window.height());
        if (ui_scale.0 - scale).abs() > 0.001 {
            ui_scale.0 = scale;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ui_grows_with_the_screen() {
        assert_eq!(ui_scale_for(1080.0), 1.0);
        assert!((ui_scale_for(1440.0) - 1.333).abs() < 0.001);
        assert_eq!(ui_scale_for(2160.0), 2.0);
        assert_eq!(ui_scale_for(400.0), 0.75);
        assert_eq!(ui_scale_for(f32::NAN), 1.0);
        assert_eq!(world_per_pixel(1440.0, 1.0), 0.75);
        assert_eq!(world_per_pixel(0.0, 2.0), 2.0);
    }
}
