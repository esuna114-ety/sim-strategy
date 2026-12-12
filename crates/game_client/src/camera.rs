//! Pan (WASD, arrows, or drag with the right or middle mouse button), zoom
//! (scroll wheel), and picking a tile with a left click.

use bevy::input::mouse::{AccumulatedMouseMotion, AccumulatedMouseScroll, MouseScrollUnit};
use bevy::picking::hover::HoverMap;
use bevy::prelude::*;

use crate::display;
use crate::game::{Action, Actions, Game};
use crate::hexmap;

pub const MIN_ZOOM: f32 = 0.4;
pub const MAX_ZOOM: f32 = 3.0;
/// World units per second when panning with the keyboard, at zoom 1.
const PAN_SPEED: f32 = 800.0;

/// The new orthographic scale after `notches` of scrolling (up zooms in).
/// One step per notch, whatever the platform reports per notch.
pub fn zoomed(scale: f32, notches: f32) -> f32 {
    let step = if notches > 0.0 {
        0.85
    } else if notches < 0.0 {
        1.0 / 0.85
    } else {
        1.0
    };
    (scale * step).clamp(MIN_ZOOM, MAX_ZOOM)
}

pub fn control_camera(
    time: Res<Time>,
    keys: Res<ButtonInput<KeyCode>>,
    buttons: Res<ButtonInput<MouseButton>>,
    motion: Res<AccumulatedMouseMotion>,
    scroll: Res<AccumulatedMouseScroll>,
    windows: Query<&Window>,
    mut cameras: Query<(&mut Transform, &mut Projection), With<Camera2d>>,
) {
    let window_height = windows
        .iter()
        .next()
        .map_or(display::REFERENCE_HEIGHT, Window::height);
    for (mut transform, mut projection) in &mut cameras {
        let Projection::Orthographic(ortho) = projection.as_mut() else {
            continue;
        };
        if scroll.delta.y != 0.0 {
            let notches = match scroll.unit {
                MouseScrollUnit::Line => scroll.delta.y,
                MouseScrollUnit::Pixel => scroll.delta.y / 40.0,
            };
            ortho.scale = zoomed(ortho.scale, notches);
        }
        let key = |a: KeyCode, b: KeyCode| f32::from(u8::from(keys.pressed(a) || keys.pressed(b)));
        let dir = Vec2::new(
            key(KeyCode::KeyD, KeyCode::ArrowRight) - key(KeyCode::KeyA, KeyCode::ArrowLeft),
            key(KeyCode::KeyW, KeyCode::ArrowUp) - key(KeyCode::KeyS, KeyCode::ArrowDown),
        )
        .normalize_or_zero();
        let mut delta = dir * PAN_SPEED * time.delta_secs() * ortho.scale;
        if buttons.pressed(MouseButton::Middle) || buttons.pressed(MouseButton::Right) {
            let per_pixel = display::world_per_pixel(window_height, ortho.scale);
            delta += Vec2::new(-motion.delta.x, motion.delta.y) * per_pixel;
        }
        transform.translation += delta.extend(0.0);
    }
}

/// A left click on the map (not on a panel) selects the tile under it.
pub fn pick_tile(
    buttons: Res<ButtonInput<MouseButton>>,
    windows: Query<&Window>,
    cameras: Query<(&Camera, &GlobalTransform), With<Camera2d>>,
    hover: Option<Res<HoverMap>>,
    ui_nodes: Query<(), With<Node>>,
    game: Res<Game>,
    mut actions: ResMut<Actions>,
) {
    if !buttons.just_pressed(MouseButton::Left) {
        return;
    }
    let over_ui = hover.is_some_and(|h| {
        h.values()
            .any(|hits| hits.keys().any(|e| ui_nodes.contains(*e)))
    });
    if over_ui {
        return;
    }
    let Some(world) = windows
        .iter()
        .find_map(Window::cursor_position)
        .and_then(|cursor| {
            cameras
                .iter()
                .find_map(|(camera, t)| camera.viewport_to_world_2d(t, cursor).ok())
        })
    else {
        return;
    };
    let tile = game.sim.map().id_of(hexmap::world_to_hex(world));
    actions.0.push(Action::Select(tile));
}

/// Outlines the selected tile.
pub fn draw_selection(game: Res<Game>, mut gizmos: Gizmos) {
    let Some(tile) = game.selected.and_then(|t| game.sim.map().tile(t)) else {
        return;
    };
    let c = hexmap::corners(hexmap::hex_to_world(tile.hex), hexmap::HEX_SIZE * 0.9);
    for k in 0..6 {
        gizmos.line_2d(c[k], c[(k + 1) % 6], Color::WHITE);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn one_zoom_step_per_notch_within_limits() {
        assert!(zoomed(1.0, 1.0) < 1.0);
        assert_eq!(zoomed(1.0, 2.0), zoomed(1.0, 1.0));
        assert!(zoomed(1.0, -1.0) > 1.0);
        assert_eq!(zoomed(MIN_ZOOM, 5.0), MIN_ZOOM);
        assert_eq!(zoomed(MAX_ZOOM, -5.0), MAX_ZOOM);
    }
}
