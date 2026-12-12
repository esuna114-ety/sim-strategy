#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]
//! The Bevy client: a placeholder painted hex map, panels and the turn loop
//! around `strategy_core`. You play the first nation; bots play the others,
//! from 1850 to 1950.
//!
//! The client never changes the simulation directly: it pushes `SimCommand`s
//! and the next end of turn applies them.

mod camera;
mod display;
mod fonts;
mod game;
mod help;
mod hexmap;
mod icons;
mod save;
mod ui;

use bevy::prelude::*;

use game::{Actions, Dirty, Game};

fn main() {
    // A new map every launch; `SIM_STRATEGY_SEED` replays one.
    let seed = std::env::var("SIM_STRATEGY_SEED")
        .ok()
        .and_then(|s| s.parse().ok())
        .unwrap_or_else(|| {
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map_or(1, |d| d.as_secs())
        });
    App::new()
        .add_plugins(DefaultPlugins.set(WindowPlugin {
            primary_window: Some(Window {
                title: "sim-strategy".into(),
                ..default()
            }),
            ..default()
        }))
        .insert_resource(ClearColor(Color::srgb(0.20, 0.26, 0.31)))
        .insert_resource(Game::new(seed))
        .init_resource::<Actions>()
        .init_resource::<Dirty>()
        .init_resource::<hexmap::Borders>()
        .add_systems(
            Startup,
            (
                fonts::load_fonts,
                setup_world,
                ui::spawn_panels,
                display::maximize_window,
            ),
        )
        .add_systems(
            Update,
            (
                game::turn_hotkeys,
                camera::pick_tile,
                game::handle_actions,
                refresh_markers,
                ui::rebuild_panels,
                camera::control_camera,
                display::fit_ui_to_window,
                hexmap::draw_borders,
                camera::draw_selection,
            )
                .chain(),
        )
        .run();
}

fn setup_world(
    mut commands: Commands,
    game: Res<Game>,
    mut borders: ResMut<hexmap::Borders>,
    mut dirty: ResMut<Dirty>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<ColorMaterial>>,
) {
    let map = game.sim.map();
    commands.spawn((
        Camera2d,
        display::camera_projection(),
        Transform::from_translation(hexmap::map_centre(map).extend(0.0)),
    ));
    hexmap::spawn_map(&mut commands, &mut meshes, &mut materials, map);
    borders.0 = hexmap::border_segments(map);
    dirty.markers = true;
}

fn refresh_markers(
    mut commands: Commands,
    mut dirty: ResMut<Dirty>,
    game: Res<Game>,
    markers: Query<Entity, With<hexmap::Marker>>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<ColorMaterial>>,
) {
    if !dirty.markers {
        return;
    }
    dirty.markers = false;
    for e in &markers {
        commands.entity(e).despawn();
    }
    hexmap::spawn_markers(
        &mut commands,
        &mut meshes,
        &mut materials,
        &game.sim,
        game.player,
    );
}
