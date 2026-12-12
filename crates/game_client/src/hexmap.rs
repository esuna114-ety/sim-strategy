//! The placeholder painted map: pointy-top hexes in one mesh with vertex
//! colours, owner tints, borders, and markers for capitals, deposits, mines,
//! factories and survey teams.
//!
//! Screen maths is `f32` and lives only here, in the client; the simulation
//! never sees it.

use bevy::asset::RenderAssetUsages;
use bevy::mesh::{Indices, PrimitiveTopology};
use bevy::prelude::*;
use strategy_core::{
    FactoryKind, Hex, Knowledge, Map, NationId, Resource, SimWorld, Terrain, TileId,
};

/// Centre-to-corner radius of a hex, in world units.
pub const HEX_SIZE: f32 = 30.0;
const SQRT_3: f32 = 1.732_050_8;
const MAP_Z: f32 = 0.0;
const FOG_Z: f32 = 1.0;
const MARKER_Z: f32 = 2.0;
const ICON_Z: f32 = 3.0;

/// World position of a hex centre (y up, row 0 at the top).
pub fn hex_to_world(hex: Hex) -> Vec2 {
    let (q, r) = (hex.q as f32, hex.r as f32);
    Vec2::new(HEX_SIZE * SQRT_3 * (q + r / 2.0), -HEX_SIZE * 1.5 * r)
}

/// The hex under a world position, rounding to the nearest centre.
pub fn world_to_hex(p: Vec2) -> Hex {
    let r = -p.y / (1.5 * HEX_SIZE);
    let q = p.x / (SQRT_3 * HEX_SIZE) - r / 2.0;
    // Cube rounding: round all three, then fix the one that moved most.
    let s = -q - r;
    let (mut rq, mut rr, rs) = (q.round(), r.round(), s.round());
    let (dq, dr, ds) = ((rq - q).abs(), (rr - r).abs(), (rs - s).abs());
    if dq > dr && dq > ds {
        rq = -rr - rs;
    } else if dr > ds {
        rr = -rq - rs;
    }
    Hex::new(rq as i32, rr as i32)
}

/// The six corners of a hex around `centre`, starting at the top, clockwise.
pub fn corners(centre: Vec2, size: f32) -> [Vec2; 6] {
    // Pointy-top: corners at 90, 30, -30, -90, -150, 150 degrees.
    let half = size * SQRT_3 / 2.0;
    [
        centre + Vec2::new(0.0, size),
        centre + Vec2::new(half, size / 2.0),
        centre + Vec2::new(half, -size / 2.0),
        centre + Vec2::new(0.0, -size),
        centre + Vec2::new(-half, -size / 2.0),
        centre + Vec2::new(-half, size / 2.0),
    ]
}

/// The middle of the map in world units, for the camera's start.
pub fn map_centre(map: &Map) -> Vec2 {
    let ids: Vec<Vec2> = map
        .tile_ids()
        .filter_map(|t| map.tile(t).map(|x| hex_to_world(x.hex)))
        .collect();
    if ids.is_empty() {
        return Vec2::ZERO;
    }
    let (min, max) = ids.iter().fold(
        (Vec2::splat(f32::MAX), Vec2::splat(f32::MIN)),
        |(lo, hi), p| (lo.min(*p), hi.max(*p)),
    );
    (min + max) / 2.0
}

/// A soft, painterly palette (Monet-like) per terrain.
pub fn terrain_color(t: Terrain) -> [f32; 3] {
    match t {
        Terrain::Ocean => [0.42, 0.56, 0.66],
        Terrain::Plains => [0.80, 0.76, 0.54],
        Terrain::Forest => [0.42, 0.54, 0.36],
        Terrain::Wetland => [0.52, 0.62, 0.52],
        Terrain::Hills => [0.70, 0.63, 0.47],
        Terrain::Mountains => [0.62, 0.60, 0.60],
    }
}

/// Each nation's colour: muted pigments, first is the player.
pub fn nation_color(n: NationId) -> [f32; 3] {
    const COLORS: [[f32; 3]; 8] = [
        [0.80, 0.33, 0.25], // vermilion
        [0.27, 0.40, 0.70], // ultramarine
        [0.85, 0.66, 0.20], // ochre
        [0.45, 0.30, 0.55], // violet
        [0.25, 0.55, 0.50], // viridian
        [0.70, 0.45, 0.30], // sienna
        [0.55, 0.55, 0.25], // olive
        [0.60, 0.35, 0.45], // madder
    ];
    COLORS[usize::from(n.0) % COLORS.len()]
}

pub fn resource_color(r: Resource) -> Color {
    match r {
        Resource::Coal => Color::srgb(0.12, 0.12, 0.12),
        Resource::Iron => Color::srgb(0.55, 0.30, 0.22),
        Resource::Copper => Color::srgb(0.85, 0.50, 0.25),
        Resource::Zinc => Color::srgb(0.70, 0.75, 0.80),
        Resource::Lead => Color::srgb(0.40, 0.42, 0.50),
        Resource::Nickel => Color::srgb(0.65, 0.70, 0.55),
    }
}

fn mix(a: [f32; 3], b: [f32; 3], t: f32) -> [f32; 3] {
    [
        a[0] + (b[0] - a[0]) * t,
        a[1] + (b[1] - a[1]) * t,
        a[2] + (b[2] - a[2]) * t,
    ]
}

/// One mesh for the whole map: six triangles per hex, owned land tinted with
/// its nation's colour, every tile a touch lighter or darker for texture.
pub fn map_mesh(map: &Map) -> Mesh {
    let mut positions = Vec::with_capacity(map.tiles().len() * 7);
    let mut colors = Vec::with_capacity(map.tiles().len() * 7);
    let mut indices = Vec::with_capacity(map.tiles().len() * 18);
    for (i, tile) in map.tiles().iter().enumerate() {
        let centre = hex_to_world(tile.hex);
        let mut c = terrain_color(tile.terrain);
        if let Some(owner) = tile.owner {
            c = mix(c, nation_color(owner), 0.22);
        }
        // A little per-tile variation, like brush strokes.
        let shade = 0.96 + 0.04 * ((i * 7919) % 13) as f32 / 12.0;
        let c = [c[0] * shade, c[1] * shade, c[2] * shade, 1.0];
        let base = positions.len() as u32;
        positions.push([centre.x, centre.y, MAP_Z]);
        colors.push(c);
        for corner in corners(centre, HEX_SIZE * 0.97) {
            positions.push([corner.x, corner.y, MAP_Z]);
            colors.push(c);
        }
        for k in 0..6u32 {
            // Corners run clockwise; counter-clockwise triangles face the camera.
            indices.extend([base, base + 1 + (k + 1) % 6, base + 1 + k]);
        }
    }
    Mesh::new(
        PrimitiveTopology::TriangleList,
        RenderAssetUsages::RENDER_WORLD,
    )
    .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, positions)
    .with_inserted_attribute(Mesh::ATTRIBUTE_COLOR, colors)
    .with_inserted_indices(Indices::U32(indices))
}

pub fn spawn_map(
    commands: &mut Commands,
    meshes: &mut Assets<Mesh>,
    materials: &mut Assets<ColorMaterial>,
    map: &Map,
) {
    commands.spawn((
        Mesh2d(meshes.add(map_mesh(map))),
        MeshMaterial2d(materials.add(ColorMaterial::default())),
        Transform::default(),
    ));
}

/// Border segments between tiles of different owners (one per shared
/// edge), computed once: territory never changes.
#[derive(Resource, Default)]
pub struct Borders(pub Vec<(Vec2, Vec2, Color)>);

pub fn border_segments(map: &Map) -> Vec<(Vec2, Vec2, Color)> {
    let mut out = Vec::new();
    for t in map.tile_ids() {
        let Some(tile) = map.tile(t) else { continue };
        let Some(owner) = tile.owner else { continue };
        let centre = hex_to_world(tile.hex);
        let c = corners(centre, HEX_SIZE);
        let col = nation_color(owner);
        for n in map.neighbours(t) {
            let Some(other) = map.tile(n) else { continue };
            if other.owner == Some(owner) {
                continue;
            }
            // The shared edge is the one whose midpoint faces the neighbour.
            let dir = (hex_to_world(other.hex) - centre).normalize_or_zero();
            let edge = (0..6).map(|k| (c[k], c[(k + 1) % 6])).max_by(|a, b| {
                let da = ((a.0 + a.1) / 2.0 - centre).dot(dir);
                let db = ((b.0 + b.1) / 2.0 - centre).dot(dir);
                da.total_cmp(&db)
            });
            if let Some((a, b)) = edge {
                // Pull the line slightly inside so neighbours' lines sit side by side.
                let inset = |p: Vec2| centre + (p - centre) * 0.93;
                out.push((inset(a), inset(b), Color::srgb(col[0], col[1], col[2])));
            }
        }
    }
    out
}

pub fn draw_borders(borders: Res<Borders>, mut gizmos: Gizmos) {
    for &(a, b, c) in &borders.0 {
        gizmos.line_2d(a, b, c);
    }
}

/// Land the player has not surveyed, drawn as a pale haze over the map so
/// surveyed ground stands out. One mesh, rebuilt after every turn.
pub fn fog_mesh(sim: &SimWorld, player: NationId) -> Mesh {
    let map = sim.map();
    let mut positions = Vec::new();
    let mut colors = Vec::new();
    let mut indices = Vec::new();
    for t in map.tile_ids() {
        let Some(tile) = map.tile(t) else { continue };
        if !tile.terrain.is_land() || sim.knowledge(player, t) != Knowledge::Unknown {
            continue;
        }
        let centre = hex_to_world(tile.hex);
        let base = positions.len() as u32;
        let c = [0.60, 0.62, 0.65, 0.55];
        positions.push([centre.x, centre.y, 0.0]);
        colors.push(c);
        for corner in corners(centre, HEX_SIZE * 0.97) {
            positions.push([corner.x, corner.y, 0.0]);
            colors.push(c);
        }
        for k in 0..6u32 {
            indices.extend([base, base + 1 + (k + 1) % 6, base + 1 + k]);
        }
    }
    Mesh::new(
        PrimitiveTopology::TriangleList,
        RenderAssetUsages::RENDER_WORLD,
    )
    .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, positions)
    .with_inserted_attribute(Mesh::ATTRIBUTE_COLOR, colors)
    .with_inserted_indices(Indices::U32(indices))
}

/// Marks entities rebuilt after every turn.
#[derive(Component)]
pub struct Marker;

/// Rebuilds the markers: capitals, deposits the player knows, mines,
/// factories and survey teams.
pub fn spawn_markers(
    commands: &mut Commands,
    meshes: &mut Assets<Mesh>,
    materials: &mut Assets<ColorMaterial>,
    sim: &SimWorld,
    player: NationId,
) {
    commands.spawn((
        Marker,
        Mesh2d(meshes.add(fog_mesh(sim, player))),
        MeshMaterial2d(materials.add(ColorMaterial::default())),
        // Transparent meshes are sorted by their transform's z, not their
        // vertices': lift the haze above the map.
        Transform::from_xyz(0.0, 0.0, FOG_Z),
    ));
    let map = sim.map();
    let mut icon = |p: Vec2, offset: Vec2, s: &str| {
        commands.spawn((
            Marker,
            Text2d::new(s),
            TextFont {
                font: crate::fonts::regular(),
                font_size: 20.0.into(),
                ..default()
            },
            TextColor(Color::srgb(0.05, 0.04, 0.03)),
            Transform::from_translation((p + offset).extend(ICON_Z)),
        ));
    };
    for m in sim.mines() {
        if let Some(p) = map.tile(m.tile).map(|x| hex_to_world(x.hex)) {
            icon(p, Vec2::new(0.0, -14.0), crate::icons::MINE);
        }
    }
    for f in sim.factories() {
        if let Some(p) = map.tile(f.tile).map(|x| hex_to_world(x.hex)) {
            icon(p, Vec2::new(0.0, -14.0), crate::icons::factory(f.kind));
        }
    }
    let at = |t: TileId| map.tile(t).map(|x| hex_to_world(x.hex));
    let mut put = |p: Vec2, offset: Vec2, color: Color, size: f32, z: f32| {
        commands.spawn((
            Marker,
            Sprite::from_color(color, Vec2::splat(size)),
            Transform::from_translation((p + offset).extend(MARKER_Z + z)),
        ));
    };
    for n in sim.nations() {
        if let Some(p) = at(n.capital) {
            let c = nation_color(n.id);
            put(p, Vec2::ZERO, Color::srgb(0.15, 0.13, 0.1), 18.0, 0.0);
            put(p, Vec2::ZERO, Color::srgb(c[0], c[1], c[2]), 13.0, 0.1);
        }
    }
    for &t in sim.discoveries(player) {
        if let (Some(p), Knowledge::Deposit { resource, .. }) = (at(t), sim.knowledge(player, t)) {
            put(p, Vec2::new(-10.0, 8.0), resource_color(resource), 7.0, 0.0);
        }
    }
    for m in sim.mines() {
        if let Some(p) = at(m.tile) {
            put(
                p,
                Vec2::new(0.0, -2.0),
                Color::srgb(0.2, 0.18, 0.16),
                12.0,
                0.2,
            );
            if let Some(d) = map.true_deposit(m.tile).filter(|_| m.owner == player) {
                put(
                    p,
                    Vec2::new(0.0, -2.0),
                    resource_color(d.resource),
                    6.0,
                    0.3,
                );
            }
        }
    }
    for f in sim.factories() {
        if let Some(p) = at(f.tile) {
            let idle = f.last_runs < 0.5;
            put(p, Vec2::ZERO, Color::srgb(0.18, 0.15, 0.12), 16.0, 0.2);
            let c = factory_color(f.kind);
            let c = if idle { c.with_alpha(0.45) } else { c };
            put(p, Vec2::ZERO, c, 11.0, 0.3);
        }
    }
    for u in sim.units() {
        if let Some(p) = at(u.at) {
            let c = nation_color(u.owner);
            put(p, Vec2::new(10.0, 9.0), Color::WHITE, 9.0, 0.4);
            put(
                p,
                Vec2::new(10.0, 9.0),
                Color::srgb(c[0], c[1], c[2]),
                6.0,
                0.5,
            );
        }
    }
}

pub fn factory_color(kind: FactoryKind) -> Color {
    match kind {
        FactoryKind::IronWorks | FactoryKind::SteelWorks => Color::srgb(0.55, 0.35, 0.30),
        FactoryKind::WireMill | FactoryKind::TelegraphWorks => Color::srgb(0.85, 0.55, 0.30),
        FactoryKind::TelephoneWorks | FactoryKind::RadioWorks => Color::srgb(0.90, 0.80, 0.45),
        FactoryKind::CellWorks | FactoryKind::LeadAcidWorks | FactoryKind::NickelIronWorks => {
            Color::srgb(0.45, 0.70, 0.60)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_hex_centre_maps_back_to_its_hex() {
        for q in -5..30 {
            for r in -3..30 {
                let h = Hex::new(q, r);
                assert_eq!(world_to_hex(hex_to_world(h)), h);
                // Anywhere well inside the hex picks it too.
                let p = hex_to_world(h) + Vec2::new(HEX_SIZE * 0.5, -HEX_SIZE * 0.3);
                assert_eq!(world_to_hex(p), h, "{h:?}");
            }
        }
    }

    #[test]
    fn neighbours_are_one_hex_width_apart() {
        let c = hex_to_world(Hex::new(3, 4));
        for n in Hex::new(3, 4).neighbours() {
            let d = hex_to_world(n).distance(c);
            assert!((d - HEX_SIZE * SQRT_3).abs() < 1e-3, "{d}");
        }
    }
}
