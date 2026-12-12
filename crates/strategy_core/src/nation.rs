//! A nation: its economy, society and stockpile.

use rand::RngExt;
use rand_chacha::ChaCha8Rng;
use serde::{Deserialize, Serialize};

use crate::Budget;
use crate::commons::Standing;
use crate::economy::Good;
use crate::hash::Fnv1a;
use crate::map::{Resource, TileId};
use crate::society::{BANDS, Society};

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub struct NationId(pub u8);

/// Money every nation starts with.
pub const STARTING_TREASURY: f64 = 60.0;
/// Share of yearly output that flows into the treasury.
pub const TAX_SHARE: f64 = 0.1;

/// Which way a starting nation leans.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum Archetype {
    Social,
    Tech,
    Resource,
}

impl Archetype {
    pub fn cycle(index: u8) -> Self {
        match index % 3 {
            0 => Self::Social,
            1 => Self::Tech,
            _ => Self::Resource,
        }
    }
}

/// One nation's state. Units are placeholders until the real economy lands.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Nation {
    pub id: NationId,
    pub archetype: Archetype,
    pub budget: Budget,
    /// People, in millions.
    pub population: f64,
    /// Output per person, placeholder units.
    pub output_per_person: f64,
    /// Wealth inequality: the Gini index of the income bands in `society`,
    /// 0 (equal) to 0.8.
    pub inequality: f64,
    /// Share of people with education, 0 to 1. Feeds the talent pool, and
    /// cannot outgrow basic-needs coverage for long.
    pub education: f64,
    /// Income bands, basic needs, trust and unrest.
    pub society: Society,
    /// Clean energy, adaptation, the race to Flourishing and the
    /// contribution score.
    pub standing: Standing,
    /// Accumulated knowledge. Lowers the carbon intensity of output.
    pub knowledge: f64,
    /// Emissions per unit of output.
    pub carbon_intensity: f64,
    /// Emissions this turn.
    pub emissions: f64,
    /// The hint a nation starts with: the resources its land is rich in.
    /// Nothing more (no amounts, no places).
    pub rich_in: [Option<Resource>; 2],
    /// Where its capital stands.
    pub capital: TileId,
    /// The national stockpile of every good, by `Good::index` (raw
    /// resources share their `Resource::index`).
    pub stock: [f64; Good::COUNT],
    /// Money for building and buying, in treasury units.
    pub treasury: f64,
}

impl Nation {
    /// Picks the resources a nation of this archetype is rich in: two for a
    /// resource nation, one for the others.
    pub(crate) fn roll_rich_in(
        archetype: Archetype,
        rng: &mut ChaCha8Rng,
    ) -> [Option<Resource>; 2] {
        let first = Resource::ALL[rng.random_range(0..Resource::COUNT)];
        let second = if archetype == Archetype::Resource {
            let mut r = Resource::ALL[rng.random_range(0..Resource::COUNT - 1)];
            if r >= first {
                r = Resource::ALL[r.index() + 1];
            }
            Some(r)
        } else {
            None
        };
        [Some(first), second]
    }

    pub(crate) fn starting(
        id: NationId,
        archetype: Archetype,
        rich_in: [Option<Resource>; 2],
        capital: TileId,
        rng: &mut ChaCha8Rng,
    ) -> Self {
        // Archetype leanings, then a little seeded variety.
        let (bands, education, output): ([f64; BANDS], f64, f64) = match archetype {
            Archetype::Social => ([0.09, 0.14, 0.18, 0.24, 0.35], 0.30, 0.9),
            Archetype::Tech => ([0.06, 0.11, 0.16, 0.23, 0.44], 0.22, 1.1),
            Archetype::Resource => ([0.05, 0.09, 0.14, 0.22, 0.50], 0.12, 1.0),
        };
        let mut society = Society::starting(bands);
        let output_per_person = output * (0.9 + rng.random_range(0.0..0.2));
        society.update_coverage(output_per_person, Budget::EVEN);
        Self {
            id,
            archetype,
            budget: Budget::EVEN,
            population: 10.0 + rng.random_range(0.0..20.0),
            output_per_person,
            inequality: society.gini(),
            education,
            society,
            standing: Standing::default(),
            knowledge: 0.0,
            carbon_intensity: 1.0,
            emissions: 0.0,
            rich_in,
            capital,
            stock: [0.0; Good::COUNT],
            treasury: STARTING_TREASURY,
        }
    }

    /// Yearly output: people times output per person.
    pub fn output(&self) -> f64 {
        self.population * self.output_per_person
    }

    /// The talent pool: educated people whose basic needs are met. Unmet
    /// needs in the poorer bands waste talent.
    pub fn talent(&self) -> f64 {
        self.population * self.education * self.society.mean_coverage()
    }

    pub(crate) fn hash_into(&self, h: &mut Fnv1a) {
        h.u64(u64::from(self.id.0));
        for v in [
            self.budget.research,
            self.budget.social,
            self.budget.industry,
            self.budget.green,
            self.population,
            self.output_per_person,
            self.inequality,
            self.education,
            self.knowledge,
            self.carbon_intensity,
            self.emissions,
        ] {
            h.f64(v);
        }
        self.society.hash_into(h);
        self.standing.hash_into(h);
        for r in self.rich_in {
            h.u64(r.map_or(u64::MAX, |r| r as u64));
        }
        h.u64(u64::from(self.capital.0));
        for v in self.stock {
            h.f64(v);
        }
        h.f64(self.treasury);
    }
}
