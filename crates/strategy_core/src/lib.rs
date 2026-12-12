//! The headless simulation core of the strategy game. Every rule lives here,
//! with no rendering, windowing, input or audio. The game client, the bots and
//! the batch runner all drive it the same way: push [`SimCommand`]s, call
//! [`SimWorld::end_turn`], read the state.
//!
//! Phase 1 economy rules are a deliberately small placeholder (see
//! `docs/ARCHITECTURE.md`), replaced phase by phase. Phase 2 adds the hex map,
//! hidden deposits, survey teams and mines. Phase 3 adds goods, factories and
//! the exchange; Phase 4 the tech tree with readiness levels (TRL); Phase 5
//! society (income bands, basic needs, trust, unrest); Phase 6 the climate,
//! crises and the Flourishing victory.

pub mod bots;
pub mod commands;
pub mod commons;
pub mod economy;
mod hash;
pub mod hex;
pub mod map;
pub mod nation;
mod rules;
pub mod society;
pub mod survey;
pub mod tech;

use rand::SeedableRng;
use rand_chacha::ChaCha8Rng;
use serde::{Deserialize, Serialize};

pub use commands::{Budget, SimCommand};
pub use commons::{Commons, Embargo, Event, Outcome, Shortage, Standing};
pub use economy::{Factory, FactoryKind, Good, Order, Side, Trade};
pub use hex::Hex;
pub use map::{Deposit, Map, RegionId, Resource, Terrain, Tile, TileId};
pub use nation::{Archetype, Nation, NationId};
pub use society::{Society, UnrestLevel};
pub use survey::{Knowledge, Mine, Unit, UnitId, UnitKind};
pub use tech::{Domain, Effect, NationTech, TechId, TechInfo, TechProgress};

/// The first year of every game.
pub const START_YEAR: u16 = 1850;
/// The last year of every game: the turn that reaches it ends the game.
pub const END_YEAR: u16 = 2100;

/// How a new game starts.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct SimConfig {
    /// Seeds every random choice: same seed + same commands = same game.
    pub seed: u64,
    /// Number of nations, 1 to 16. Archetypes cycle social, tech, resource.
    pub nations: u8,
    /// The game ends once this year is reached (clamped to `START_YEAR..=END_YEAR`).
    pub end_year: u16,
    /// Map size in hex tiles (each clamped to 8..=512).
    pub map_width: u32,
    pub map_height: u32,
}

impl Default for SimConfig {
    fn default() -> Self {
        Self {
            seed: 0,
            nations: 3,
            end_year: END_YEAR,
            map_width: 40,
            map_height: 28,
        }
    }
}

/// The whole game state, which the rules work on.
#[derive(Clone, Serialize, Deserialize)]
pub(crate) struct State {
    pub year: u16,
    pub end_year: u16,
    pub map: Map,
    pub nations: Vec<Nation>,
    pub units: Vec<Unit>,
    pub mines: Vec<Mine>,
    pub factories: Vec<Factory>,
    /// Standing orders, kept sorted by (good, side, nation) so matching
    /// always runs in the same order.
    pub orders: Vec<Order>,
    /// Trades filled in the last turn, in the order they were filled.
    pub trades: Vec<Trade>,
    /// `intel[nation][tile]`: what each nation knows of each tile.
    pub intel: Vec<Vec<Knowledge>>,
    /// `unknown_land[nation][landmass]`: land tiles that nation has not
    /// surveyed yet, per land mass (derived from `intel`, kept for speed).
    pub unknown_land: Vec<Vec<u32>>,
    /// `discoveries[nation]`: tiles where that nation found a deposit, in the
    /// order found (derived from `intel`, kept for speed).
    pub discoveries: Vec<Vec<TileId>>,
    /// `tech[nation]`: research focus and TRL of every technology.
    pub tech: Vec<NationTech>,
    pub commons: Commons,
    /// Mineral shortages in force, in the order they started.
    pub shortages: Vec<Shortage>,
    /// Embargoes in force, in the order they started.
    pub embargoes: Vec<Embargo>,
    /// What happened last turn, in order.
    pub events: Vec<Event>,
    /// `mined[nation][resource]`: what each nation mined last turn.
    pub mined: Vec<[f64; Resource::COUNT]>,
    /// The year the climate tipped, if it did: the game is over.
    pub collapse_year: Option<u16>,
    pub rng: ChaCha8Rng,
}

/// Version of the save file layout; bump it when `State` changes shape so
/// old saves are refused cleanly instead of loading wrong.
pub const SAVE_FORMAT: u32 = 1;

/// Why a save file could not be loaded.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum LoadError {
    /// Written by a different version of the game.
    WrongFormat(u32),
    /// Not a save file, or damaged.
    Corrupt(String),
}

impl std::fmt::Display for LoadError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::WrongFormat(v) => write!(
                f,
                "save format {v} is from another version (this game reads {SAVE_FORMAT})"
            ),
            Self::Corrupt(e) => write!(f, "not a readable save file: {e}"),
        }
    }
}

impl std::error::Error for LoadError {}

#[derive(Serialize)]
struct SaveRef<'a> {
    format: u32,
    world: &'a SimWorld,
}

#[derive(Deserialize)]
struct SaveProbe {
    format: u32,
}

#[derive(Deserialize)]
struct SaveOwned {
    #[allow(dead_code)]
    format: u32,
    world: SimWorld,
}

/// One running game.
#[derive(Clone, Serialize, Deserialize)]
pub struct SimWorld {
    state: State,
    queue: Vec<SimCommand>,
}

impl SimWorld {
    pub fn new(config: SimConfig) -> Self {
        let mut rng = ChaCha8Rng::seed_from_u64(config.seed);
        let count = config.nations.clamp(1, 16);
        let archetypes: Vec<Archetype> = (0..count).map(Archetype::cycle).collect();
        let rich_in: Vec<_> = archetypes
            .iter()
            .map(|&a| Nation::roll_rich_in(a, &mut rng))
            .collect();
        let generated = map::generate(&mut rng, config.map_width, config.map_height, &rich_in);
        let nations: Vec<Nation> = (0..count)
            .map(|i| {
                let n = usize::from(i);
                Nation::starting(
                    NationId(i),
                    archetypes[n],
                    rich_in[n],
                    generated.capitals[n],
                    &mut rng,
                )
            })
            .collect();
        let units = nations
            .iter()
            .enumerate()
            .map(|(i, n)| Unit {
                id: UnitId(i as u16),
                owner: n.id,
                kind: UnitKind::SurveyTeam,
                at: n.capital,
                moved: false,
                surveyed: false,
            })
            .collect();
        let tiles = generated.map.tiles().len();
        let mut per_landmass = vec![0u32; generated.map.landmass_count()];
        for t in generated.map.tile_ids() {
            if let Some(l) = generated.map.landmass(t) {
                per_landmass[usize::from(l)] += 1;
            }
        }
        let mut state = State {
            year: START_YEAR,
            end_year: config.end_year.clamp(START_YEAR, END_YEAR),
            map: generated.map,
            nations,
            units,
            mines: Vec::new(),
            factories: Vec::new(),
            orders: Vec::new(),
            trades: Vec::new(),
            intel: vec![vec![Knowledge::Unknown; tiles]; usize::from(count)],
            unknown_land: vec![per_landmass; usize::from(count)],
            discoveries: vec![Vec::new(); usize::from(count)],
            tech: vec![NationTech::starting(); usize::from(count)],
            commons: Commons::default(),
            shortages: Vec::new(),
            embargoes: Vec::new(),
            events: Vec::new(),
            mined: vec![[0.0; Resource::COUNT]; usize::from(count)],
            collapse_year: None,
            rng,
        };
        // Flood exposure: the share of each nation's land on the coast or in
        // wetland.
        for i in 0..state.nations.len() {
            let id = state.nations[i].id;
            let map = &state.map;
            let (mut land, mut exposed) = (0u32, 0u32);
            for t in map.tile_ids() {
                let Some(tile) = map.tile(t) else { continue };
                if tile.owner != Some(id) || !tile.terrain.is_land() {
                    continue;
                }
                land += 1;
                let coastal = map
                    .neighbours(t)
                    .any(|n| map.tile(n).is_some_and(|x| !x.terrain.is_land()));
                if coastal || tile.terrain == Terrain::Wetland {
                    exposed += 1;
                }
            }
            state.nations[i].standing.exposure = f64::from(exposed) / f64::from(land.max(1));
        }
        // Every nation knows the ground around its own capital.
        for i in 0..state.nations.len() {
            let (id, capital) = (state.nations[i].id, state.nations[i].capital);
            rules::survey_around(&mut state, id, capital);
        }
        Self {
            state,
            queue: Vec::new(),
        }
    }

    /// Writes the whole game (state, random generator and queued commands)
    /// as a save file. [`load`](Self::load) restores it exactly: the loaded
    /// game plays on identically to one that was never saved. The same
    /// snapshot is what a multiplayer host will send to a joining player.
    pub fn save(&self) -> String {
        let file = SaveRef {
            format: SAVE_FORMAT,
            world: self,
        };
        // Serialising plain data to a string cannot fail; fall back to an
        // empty string rather than panic if it somehow does.
        serde_json::to_string(&file).unwrap_or_default()
    }

    /// Restores a game written by [`save`](Self::save).
    pub fn load(text: &str) -> Result<Self, LoadError> {
        let probe: SaveProbe =
            serde_json::from_str(text).map_err(|e| LoadError::Corrupt(e.to_string()))?;
        if probe.format != SAVE_FORMAT {
            return Err(LoadError::WrongFormat(probe.format));
        }
        let file: SaveOwned =
            serde_json::from_str(text).map_err(|e| LoadError::Corrupt(e.to_string()))?;
        Ok(file.world)
    }

    /// Queues a command; the next [`end_turn`](Self::end_turn) applies it.
    /// This is the only way to change the game from outside.
    pub fn push_command(&mut self, command: SimCommand) {
        self.queue.push(command);
    }

    /// Resolves one turn (one year): applies queued commands in the order they
    /// were pushed, then runs every rule in a fixed order. Does nothing once
    /// the game is over.
    pub fn end_turn(&mut self) {
        if self.is_over() {
            self.queue.clear();
            return;
        }
        for command in std::mem::take(&mut self.queue) {
            rules::apply_command(&mut self.state, command);
        }
        rules::run_turn(&mut self.state);
        self.state.year += 1;
    }

    /// Plays turns until the game is over.
    pub fn run_to_end(&mut self) {
        while !self.is_over() {
            self.end_turn();
        }
    }

    pub fn year(&self) -> u16 {
        self.state.year
    }

    /// Over once the end year is reached or the climate has tipped.
    pub fn is_over(&self) -> bool {
        self.state.year >= self.state.end_year || self.state.collapse_year.is_some()
    }

    /// How the game stands, or how it ended.
    pub fn outcome(&self) -> Outcome {
        if let Some(year) = self.state.collapse_year {
            return Outcome::ClimateCollapse { year };
        }
        if !self.is_over() {
            return Outcome::Ongoing;
        }
        let winners: Vec<NationId> = self
            .state
            .nations
            .iter()
            .filter(|n| n.standing.flourished.is_some() && !n.standing.collapsed)
            .map(|n| n.id)
            .collect();
        if self.state.commons.warming < commons::WARMING_CEILING && !winners.is_empty() {
            Outcome::SharedWin { winners }
        } else {
            Outcome::TimeRanOut
        }
    }

    /// Mineral shortages in force.
    pub fn shortages(&self) -> &[Shortage] {
        &self.state.shortages
    }

    /// Embargoes in force.
    pub fn embargoes(&self) -> &[Embargo] {
        &self.state.embargoes
    }

    /// Whether trade between two nations is blocked (either direction).
    pub fn embargoed(&self, a: NationId, b: NationId) -> bool {
        rules::embargoed(&self.state.embargoes, a, b)
    }

    /// What happened during the last turn.
    pub fn last_events(&self) -> &[Event] {
        &self.state.events
    }

    /// What each nation mined last turn, by `Resource::index`.
    pub fn mined_last_turn(&self, nation: NationId) -> [f64; Resource::COUNT] {
        self.state
            .mined
            .get(usize::from(nation.0))
            .copied()
            .unwrap_or_default()
    }

    pub fn nations(&self) -> &[Nation] {
        &self.state.nations
    }

    pub fn map(&self) -> &Map {
        &self.state.map
    }

    pub fn units(&self) -> &[Unit] {
        &self.state.units
    }

    pub fn mines(&self) -> &[Mine] {
        &self.state.mines
    }

    pub fn factories(&self) -> &[Factory] {
        &self.state.factories
    }

    /// Standing orders on the exchange.
    pub fn orders(&self) -> &[Order] {
        &self.state.orders
    }

    /// Trades filled during the last turn.
    pub fn last_trades(&self) -> &[Trade] {
        &self.state.trades
    }

    /// What `nation` knows about a tile's subsurface.
    pub fn knowledge(&self, nation: NationId, tile: TileId) -> Knowledge {
        self.state
            .intel
            .get(usize::from(nation.0))
            .and_then(|k| k.get(tile.index()))
            .copied()
            .unwrap_or(Knowledge::Unknown)
    }

    /// How many land tiles `nation` has not surveyed on a land mass.
    pub fn unknown_land(&self, nation: NationId, landmass: u16) -> u32 {
        self.state
            .unknown_land
            .get(usize::from(nation.0))
            .and_then(|v| v.get(usize::from(landmass)))
            .copied()
            .unwrap_or(0)
    }

    /// Tiles where `nation` has found a deposit, in the order found.
    pub fn discoveries(&self, nation: NationId) -> &[TileId] {
        self.state
            .discoveries
            .get(usize::from(nation.0))
            .map_or(&[], Vec::as_slice)
    }

    /// A nation's research focus and the TRL of every technology.
    pub fn tech(&self, nation: NationId) -> Option<&NationTech> {
        self.state.tech.get(usize::from(nation.0))
    }

    /// The TRL `nation` has reached in `tech` (0 for an unknown nation).
    pub fn trl(&self, nation: NationId, tech: TechId) -> u8 {
        self.tech(nation).map_or(0, |t| t.trl(tech))
    }

    pub fn commons(&self) -> &Commons {
        &self.state.commons
    }

    /// Scenario setup, not a player action: sets a nation's stock of a good.
    /// For tests, tutorials and hand-made scenarios; players change stocks
    /// only through mines, factories and trade.
    pub fn scenario_set_stock(&mut self, nation: NationId, good: Good, amount: f64) {
        if let Some(n) = self.state.nations.get_mut(usize::from(nation.0)) {
            n.stock[good.index()] = if amount.is_finite() {
                amount.max(0.0)
            } else {
                0.0
            };
        }
    }

    /// Scenario setup, not a player action: sets a nation's treasury.
    pub fn scenario_set_treasury(&mut self, nation: NationId, amount: f64) {
        if let Some(n) = self.state.nations.get_mut(usize::from(nation.0)) {
            n.treasury = if amount.is_finite() {
                amount.max(0.0)
            } else {
                0.0
            };
        }
    }

    /// Scenario setup, not a player action: sets a nation's income band
    /// shares (poorest first; bad values count as 0, then normalised to sum
    /// to 1; all zeros means equal) and its output per person, and
    /// recomputes inequality and coverage.
    pub fn scenario_set_society(
        &mut self,
        nation: NationId,
        bands: [f64; society::BANDS],
        output_per_person: f64,
    ) {
        let Some(n) = self.state.nations.get_mut(usize::from(nation.0)) else {
            return;
        };
        let clean = bands.map(|v| if v.is_finite() && v > 0.0 { v } else { 0.0 });
        let total: f64 = clean.iter().sum();
        n.society.bands = if total > 0.0 {
            clean.map(|v| v / total)
        } else {
            [1.0 / society::BANDS as f64; society::BANDS]
        };
        if output_per_person.is_finite() && output_per_person > 0.0 {
            n.output_per_person = output_per_person;
        }
        n.inequality = n.society.gini();
        let budget = n.budget;
        n.society.update_coverage(n.output_per_person, budget);
    }

    /// Scenario setup, not a player action: sets cumulative world
    /// emissions (and so warming).
    pub fn scenario_set_emissions(&mut self, cumulative: f64) {
        let c = &mut self.state.commons;
        c.cumulative_emissions = if cumulative.is_finite() {
            cumulative.max(0.0)
        } else {
            0.0
        };
        c.warming = c.cumulative_emissions / commons::EMISSIONS_PER_DEGREE;
    }

    /// Scenario setup, not a player action: sets a nation's clean energy
    /// share, adaptation and flood exposure (each clamped to 0..=1).
    pub fn scenario_set_standing(
        &mut self,
        nation: NationId,
        clean_share: f64,
        adaptation: f64,
        exposure: f64,
    ) {
        let unit = |v: f64| {
            if v.is_finite() {
                v.clamp(0.0, 1.0)
            } else {
                0.0
            }
        };
        if let Some(n) = self.state.nations.get_mut(usize::from(nation.0)) {
            n.standing.clean_share = unit(clean_share);
            n.standing.adaptation = unit(adaptation);
            n.standing.exposure = unit(exposure);
        }
    }

    /// Scenario setup, not a player action: sets a nation's TRL in a
    /// technology (clamped to 0..=9), clearing its progress and pilot.
    pub fn scenario_set_trl(&mut self, nation: NationId, tech: TechId, trl: u8) {
        if let Some(t) = self.state.tech.get_mut(usize::from(nation.0)) {
            t.techs[tech.index()] = TechProgress {
                trl: trl.min(9),
                ..TechProgress::default()
            };
        }
    }

    /// A hash of the whole game state, identical on every platform for the
    /// same seed and commands. The golden-hash test pins it.
    pub fn state_hash(&self) -> u64 {
        let s = &self.state;
        let mut h = hash::Fnv1a::new();
        h.u64(u64::from(s.year));
        s.commons.hash_into(&mut h);
        h.u64(s.collapse_year.map_or(u64::MAX, u64::from));
        for sh in &s.shortages {
            h.u64(sh.resource as u64);
            h.u64(u64::from(sh.supplier.0));
            h.u64(u64::from(sh.until));
        }
        for e in &s.embargoes {
            h.u64(u64::from(e.by.0));
            h.u64(u64::from(e.on.0));
            h.u64(e.until.map_or(u64::MAX, u64::from));
        }
        s.map.hash_into(&mut h);
        for nation in &s.nations {
            nation.hash_into(&mut h);
        }
        for u in &s.units {
            h.u64(u64::from(u.id.0));
            h.u64(u64::from(u.at.0));
        }
        for m in &s.mines {
            h.u64(u64::from(m.tile.0));
            h.u64(u64::from(m.owner.0));
        }
        for f in &s.factories {
            h.u64(u64::from(f.tile.0));
            h.u64(u64::from(f.owner.0));
            h.u64(f.kind as u64);
            h.f64(f.last_runs);
        }
        for o in &s.orders {
            h.u64(u64::from(o.nation.0));
            h.u64(o.good as u64);
            h.u64(o.side as u64);
            h.f64(o.amount);
        }
        for t in &s.trades {
            h.u64(u64::from(t.seller.0));
            h.u64(u64::from(t.buyer.0));
            h.u64(t.good as u64);
            h.f64(t.amount);
            h.f64(t.price);
        }
        for t in &s.tech {
            t.hash_into(&mut h);
        }
        for known in &s.intel {
            for k in known {
                match *k {
                    Knowledge::Unknown => h.u64(0),
                    Knowledge::Empty => h.u64(1),
                    Knowledge::Deposit {
                        resource,
                        low,
                        high,
                    } => {
                        h.u64(2 + resource as u64);
                        h.f64(low);
                        h.f64(high);
                    }
                }
            }
        }
        h.finish()
    }
}
