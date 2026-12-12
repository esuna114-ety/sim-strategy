//! The world map: a rectangle of hex tiles grouped into regions, each with a
//! visible surface (terrain, owner) and a hidden subsurface (a deposit that
//! only surveys reveal, and that mining depletes).

use rand::RngExt;
use rand_chacha::ChaCha8Rng;
use serde::{Deserialize, Serialize};

use crate::hash::Fnv1a;
use crate::hex::Hex;
use crate::nation::NationId;

/// Index of a tile in the map: `row * width + col`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub struct TileId(pub u32);

impl TileId {
    pub fn index(self) -> usize {
        self.0 as usize
    }
}

/// A group of neighbouring land tiles (a province). Ocean has none.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub struct RegionId(pub u16);

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum Terrain {
    Ocean,
    Plains,
    Forest,
    Wetland,
    Hills,
    Mountains,
}

impl Terrain {
    pub fn is_land(self) -> bool {
        self != Terrain::Ocean
    }

    /// Chance that a tile of this terrain holds any deposit.
    fn deposit_chance(self) -> f64 {
        match self {
            Terrain::Ocean => 0.0,
            Terrain::Plains => 0.08,
            Terrain::Forest => 0.06,
            Terrain::Wetland => 0.10,
            Terrain::Hills => 0.25,
            Terrain::Mountains => 0.30,
        }
    }

    /// Relative weights of each resource (in `Resource::ALL` order) here.
    fn resource_weights(self) -> [f64; Resource::COUNT] {
        //                          coal iron copper zinc lead nickel
        match self {
            Terrain::Ocean => [0.0; Resource::COUNT],
            Terrain::Plains => [5.0, 2.0, 1.0, 1.0, 1.0, 0.5],
            Terrain::Forest => [4.0, 2.0, 1.0, 1.0, 1.0, 0.5],
            Terrain::Wetland => [6.0, 1.0, 0.5, 0.5, 0.5, 0.5],
            Terrain::Hills => [3.0, 4.0, 2.0, 2.0, 2.0, 1.0],
            Terrain::Mountains => [1.0, 3.0, 4.0, 3.0, 3.0, 2.0],
        }
    }
}

/// Non-renewable raw resources. Grows with the tech tree.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub enum Resource {
    Coal,
    Iron,
    Copper,
    Zinc,
    Lead,
    Nickel,
}

impl Resource {
    pub const COUNT: usize = 6;
    pub const ALL: [Resource; Resource::COUNT] = [
        Resource::Coal,
        Resource::Iron,
        Resource::Copper,
        Resource::Zinc,
        Resource::Lead,
        Resource::Nickel,
    ];

    pub fn index(self) -> usize {
        self as usize
    }
}

/// What lies under a tile. Hidden: players see only survey estimates.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Deposit {
    pub resource: Resource,
    /// Size at the start of the game.
    pub initial: f64,
    /// What is left. Mining lowers it to 0, never below.
    pub remaining: f64,
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Tile {
    pub hex: Hex,
    pub terrain: Terrain,
    pub region: Option<RegionId>,
    pub owner: Option<NationId>,
    pub(crate) deposit: Option<Deposit>,
}

/// The whole map.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Map {
    width: u32,
    height: u32,
    tiles: Vec<Tile>,
    regions: u16,
    /// Connected land mass of each tile (`u16::MAX` for ocean): two tiles have
    /// a land path between them exactly when they share one.
    landmass: Vec<u16>,
}

/// Owned land around each capital, in steps.
pub const TERRITORY_RADIUS: u32 = 6;
/// Share of tiles that are ocean.
const OCEAN_SHARE: f64 = 0.4;

impl Map {
    pub fn width(&self) -> u32 {
        self.width
    }

    pub fn height(&self) -> u32 {
        self.height
    }

    /// Whether a land path joins two tiles (both land, same land mass).
    pub fn connected(&self, a: TileId, b: TileId) -> bool {
        match (self.landmass.get(a.index()), self.landmass.get(b.index())) {
            (Some(&x), Some(&y)) => x != u16::MAX && x == y,
            _ => false,
        }
    }

    /// The land mass a tile belongs to (`None` for ocean or off the map).
    pub fn landmass(&self, id: TileId) -> Option<u16> {
        self.landmass
            .get(id.index())
            .copied()
            .filter(|&l| l != u16::MAX)
    }

    /// Number of separate land masses.
    pub fn landmass_count(&self) -> usize {
        self.landmass
            .iter()
            .filter(|&&l| l != u16::MAX)
            .max()
            .map_or(0, |&m| usize::from(m) + 1)
    }

    pub fn region_count(&self) -> u16 {
        self.regions
    }

    pub fn tiles(&self) -> &[Tile] {
        &self.tiles
    }

    pub fn tile(&self, id: TileId) -> Option<&Tile> {
        self.tiles.get(id.index())
    }

    pub fn tile_ids(&self) -> impl Iterator<Item = TileId> + '_ {
        (0..self.tiles.len() as u32).map(TileId)
    }

    /// The tile at a hex, if it is on the map.
    pub fn id_of(&self, hex: Hex) -> Option<TileId> {
        let (col, row) = hex.to_offset();
        if col < 0 || row < 0 || col >= self.width as i32 || row >= self.height as i32 {
            return None;
        }
        Some(TileId(row as u32 * self.width + col as u32))
    }

    /// Neighbouring tiles on the map, in a fixed order.
    pub fn neighbours(&self, id: TileId) -> impl Iterator<Item = TileId> + '_ {
        let hex = self.tiles.get(id.index()).map(|t| t.hex);
        hex.into_iter()
            .flat_map(|h| h.neighbours())
            .filter_map(|h| self.id_of(h))
    }

    pub fn distance(&self, a: TileId, b: TileId) -> u32 {
        match (self.tile(a), self.tile(b)) {
            (Some(a), Some(b)) => a.hex.distance(b.hex),
            _ => u32::MAX,
        }
    }

    /// God view of a deposit: for tests, the batch runner and debugging.
    /// Players and the client must use survey estimates instead.
    pub fn true_deposit(&self, id: TileId) -> Option<Deposit> {
        self.tile(id).and_then(|t| t.deposit)
    }

    pub(crate) fn deposit_mut(&mut self, id: TileId) -> Option<&mut Deposit> {
        self.tiles
            .get_mut(id.index())
            .and_then(|t| t.deposit.as_mut())
    }

    /// Shortest land path from `from` to `to` (both excluded/included as
    /// `[next, …, to]`), or `None` if unreachable. Breadth-first, neighbours in
    /// fixed order, so the same path every time.
    pub fn land_path(&self, from: TileId, to: TileId) -> Option<Vec<TileId>> {
        if from == to {
            return Some(Vec::new());
        }
        if !self.connected(from, to) {
            return None;
        }
        let land = |id: TileId| self.tile(id).is_some_and(|t| t.terrain.is_land());
        let mut came_from: Vec<u32> = vec![u32::MAX; self.tiles.len()];
        came_from[from.index()] = from.0;
        let mut queue = std::collections::VecDeque::from([from]);
        while let Some(current) = queue.pop_front() {
            if current == to {
                let mut path = vec![to];
                let mut at = to;
                while came_from[at.index()] != from.0 {
                    at = TileId(came_from[at.index()]);
                    path.push(at);
                }
                path.reverse();
                return Some(path);
            }
            for next in self.neighbours(current) {
                if came_from[next.index()] == u32::MAX && land(next) {
                    came_from[next.index()] = current.0;
                    queue.push_back(next);
                }
            }
        }
        None
    }

    pub(crate) fn hash_into(&self, h: &mut Fnv1a) {
        h.u64(u64::from(self.width));
        h.u64(u64::from(self.height));
        for t in &self.tiles {
            h.u64(t.terrain as u64);
            h.u64(t.region.map_or(u64::MAX, |r| u64::from(r.0)));
            h.u64(t.owner.map_or(u64::MAX, |o| u64::from(o.0)));
            if let Some(d) = t.deposit {
                h.u64(d.resource as u64);
                h.f64(d.initial);
                h.f64(d.remaining);
            }
        }
    }
}

/// Flood-fills land into connected masses, numbered in tile order.
fn label_landmasses(map: &Map) -> Vec<u16> {
    let mut label = vec![u16::MAX; map.tiles.len()];
    let mut next: u16 = 0;
    for start in map.tile_ids() {
        if label[start.index()] != u16::MAX || !map.tiles[start.index()].terrain.is_land() {
            continue;
        }
        label[start.index()] = next;
        let mut stack = vec![start];
        while let Some(t) = stack.pop() {
            for n in map.neighbours(t) {
                if label[n.index()] == u16::MAX && map.tiles[n.index()].terrain.is_land() {
                    label[n.index()] = next;
                    stack.push(n);
                }
            }
        }
        next = next.saturating_add(1);
    }
    label
}

/// What generation hands back besides the map.
pub(crate) struct Generated {
    pub map: Map,
    pub capitals: Vec<TileId>,
}

/// Builds a map from the seeded RNG. `rich_in[n]` lists the resources nation
/// `n` is biased towards: more and bigger deposits of them in its territory.
pub(crate) fn generate(
    rng: &mut ChaCha8Rng,
    width: u32,
    height: u32,
    rich_in: &[[Option<Resource>; 2]],
) -> Generated {
    let (width, height) = (width.clamp(8, 512), height.clamp(8, 512));
    let mut tiles: Vec<Tile> = (0..height as i32)
        .flat_map(|row| (0..width as i32).map(move |col| (col, row)))
        .map(|(col, row)| Tile {
            hex: Hex::from_offset(col, row),
            terrain: Terrain::Ocean,
            region: None,
            owner: None,
            deposit: None,
        })
        .collect();
    let mut map = Map {
        width,
        height,
        tiles: Vec::new(),
        regions: 0,
        landmass: Vec::new(),
    };

    // 1. Elevation: random values smoothed by averaging with neighbours.
    let mut elevation: Vec<f64> = (0..tiles.len())
        .map(|_| rng.random_range(0.0..1.0))
        .collect();
    map.tiles = tiles.clone();
    for _ in 0..4 {
        elevation = map
            .tile_ids()
            .map(|id| {
                let (sum, count) = map
                    .neighbours(id)
                    .fold((elevation[id.index()], 1.0), |(s, c), n| {
                        (s + elevation[n.index()], c + 1.0)
                    });
                sum / count
            })
            .collect();
    }
    // Edges sink a little so continents sit inside the frame.
    for (id, e) in elevation.iter_mut().enumerate() {
        let (col, row) = (id as u32 % width, id as u32 / width);
        let edge = col.min(row).min(width - 1 - col).min(height - 1 - row);
        if edge < 2 {
            *e -= 0.15 * f64::from(2 - edge);
        }
    }

    // 2. Terrain from elevation rank, so land share is the same on every map.
    let mut ranked: Vec<usize> = (0..tiles.len()).collect();
    ranked.sort_by(|&a, &b| elevation[a].total_cmp(&elevation[b]).then(a.cmp(&b)));
    let n = tiles.len() as f64;
    for (rank, &i) in ranked.iter().enumerate() {
        let share = rank as f64 / n;
        tiles[i].terrain = if share < OCEAN_SHARE {
            Terrain::Ocean
        } else if share >= 0.95 {
            Terrain::Mountains
        } else if share >= 0.85 {
            Terrain::Hills
        } else if share < OCEAN_SHARE + 0.06 {
            Terrain::Wetland
        } else if rng.random_range(0.0..1.0) < 0.3 {
            Terrain::Forest
        } else {
            Terrain::Plains
        };
    }
    map.tiles = tiles;
    map.landmass = label_landmasses(&map);
    let land: Vec<TileId> = map
        .tile_ids()
        .filter(|&id| map.tiles[id.index()].terrain.is_land())
        .collect();

    // 3. Regions: land tiles join the nearest of a few seeded centres.
    let region_count = (land.len() / 40)
        .clamp(rich_in.len() * 3, u16::MAX as usize)
        .max(1);
    let centres: Vec<TileId> = (0..region_count)
        .map(|_| land[rng.random_range(0..land.len())])
        .collect();
    for &id in &land {
        let nearest = centres
            .iter()
            .enumerate()
            .min_by_key(|(i, c)| (map.distance(id, **c), *i))
            .map(|(i, _)| i);
        map.tiles[id.index()].region = nearest.map(|i| RegionId(i as u16));
    }
    map.regions = region_count as u16;

    // 4. Capitals spread out: each next one is the land tile farthest from
    // those already placed.
    let mut capitals: Vec<TileId> = Vec::new();
    for _ in 0..rich_in.len() {
        let next = if capitals.is_empty() {
            land[rng.random_range(0..land.len())]
        } else {
            let mut best = land[0];
            let mut best_d = 0;
            for &id in &land {
                let d = capitals
                    .iter()
                    .map(|&c| map.distance(id, c))
                    .min()
                    .unwrap_or(0);
                if d > best_d {
                    best = id;
                    best_d = d;
                }
            }
            best
        };
        capitals.push(next);
    }

    // 5. Territory: land within reach of a capital goes to the nearest one.
    for &id in &land {
        let nearest = capitals
            .iter()
            .enumerate()
            .map(|(i, &c)| (map.distance(id, c), i))
            .min();
        if let Some((d, i)) = nearest
            && d <= TERRITORY_RADIUS
        {
            map.tiles[id.index()].owner = Some(NationId(i as u8));
        }
    }

    // 6. Hidden deposits, biased towards each owner's rich resources.
    for &id in &land {
        let tile = map.tiles[id.index()];
        let rich = tile
            .owner
            .and_then(|o| rich_in.get(usize::from(o.0)))
            .copied()
            .unwrap_or([None; 2]);
        let is_rich = |r: Resource| rich.contains(&Some(r));
        if rng.random_range(0.0..1.0) >= tile.terrain.deposit_chance() {
            continue;
        }
        let mut weights = tile.terrain.resource_weights();
        for r in Resource::ALL {
            if is_rich(r) {
                weights[r.index()] *= 4.0;
            }
        }
        let total: f64 = weights.iter().sum();
        let mut pick = rng.random_range(0.0..total);
        let mut resource = Resource::Coal;
        for r in Resource::ALL {
            if pick < weights[r.index()] {
                resource = r;
                break;
            }
            pick -= weights[r.index()];
        }
        let mut size = 100.0 + rng.random_range(0.0..400.0);
        if is_rich(resource) {
            size *= 1.5;
        }
        map.tiles[id.index()].deposit = Some(Deposit {
            resource,
            initial: size,
            remaining: size,
        });
    }

    Generated { map, capitals }
}
