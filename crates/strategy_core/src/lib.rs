//! The headless simulation core of the strategy game. Every rule lives here,
//! with no rendering, windowing, input or audio. The game client, the bots and
//! the batch runner all drive it the same way: push [`SimCommand`]s, call
//! [`SimWorld::end_turn`], read the state.
//!
//! Phase 1 rules are a deliberately small placeholder economy (see
//! `docs/ARCHITECTURE.md`): they exist to prove the turn pipeline, determinism
//! and the batch runner, and are replaced phase by phase.

pub mod bots;
pub mod commands;
mod hash;
pub mod nation;
mod rules;

use rand::SeedableRng;
use rand_chacha::ChaCha8Rng;
use serde::{Deserialize, Serialize};

pub use commands::{Budget, SimCommand};
pub use nation::{Archetype, Nation, NationId};

/// The first year of every game.
pub const START_YEAR: u16 = 1850;
/// The last year of every game: the turn that reaches it ends the game.
pub const END_YEAR: u16 = 2100;

/// How a new game starts.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct SimConfig {
    /// Seeds every random choice: same seed + same commands = same game.
    pub seed: u64,
    /// Number of nations, at least 1. Archetypes cycle social, tech, resource.
    pub nations: u8,
    /// The game ends once this year is reached (clamped to `START_YEAR..=END_YEAR`).
    pub end_year: u16,
}

impl Default for SimConfig {
    fn default() -> Self {
        Self {
            seed: 0,
            nations: 3,
            end_year: END_YEAR,
        }
    }
}

/// What every nation shares: the global commons.
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Commons {
    /// Cumulative emissions of all nations since 1850, in placeholder units.
    pub cumulative_emissions: f64,
}

/// One running game.
pub struct SimWorld {
    year: u16,
    end_year: u16,
    nations: Vec<Nation>,
    commons: Commons,
    queue: Vec<SimCommand>,
    rng: ChaCha8Rng,
}

impl SimWorld {
    pub fn new(config: SimConfig) -> Self {
        let mut rng = ChaCha8Rng::seed_from_u64(config.seed);
        let count = config.nations.max(1);
        let nations = (0..count)
            .map(|i| Nation::starting(NationId(i), Archetype::cycle(i), &mut rng))
            .collect();
        Self {
            year: START_YEAR,
            end_year: config.end_year.clamp(START_YEAR, END_YEAR),
            nations,
            commons: Commons::default(),
            queue: Vec::new(),
            rng,
        }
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
            rules::apply_command(&mut self.nations, command);
        }
        rules::run_turn(&mut self.nations, &mut self.commons, &mut self.rng);
        self.year += 1;
    }

    /// Plays turns until the game is over.
    pub fn run_to_end(&mut self) {
        while !self.is_over() {
            self.end_turn();
        }
    }

    pub fn year(&self) -> u16 {
        self.year
    }

    pub fn is_over(&self) -> bool {
        self.year >= self.end_year
    }

    pub fn nations(&self) -> &[Nation] {
        &self.nations
    }

    pub fn commons(&self) -> &Commons {
        &self.commons
    }

    /// A hash of the whole game state, identical on every platform for the
    /// same seed and commands. The golden-hash test pins it.
    pub fn state_hash(&self) -> u64 {
        let mut h = hash::Fnv1a::new();
        h.u64(u64::from(self.year));
        h.f64(self.commons.cumulative_emissions);
        for nation in &self.nations {
            nation.hash_into(&mut h);
        }
        h.finish()
    }
}
