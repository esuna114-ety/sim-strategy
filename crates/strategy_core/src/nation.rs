//! A nation and its placeholder Phase 1 metrics.

use rand::RngExt;
use rand_chacha::ChaCha8Rng;
use serde::{Deserialize, Serialize};

use crate::Budget;
use crate::hash::Fnv1a;

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub struct NationId(pub u8);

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
    /// Wealth inequality as a Gini-like index, 0 (equal) to 1.
    pub inequality: f64,
    /// Share of people with education, 0 to 1. Feeds the talent pool.
    pub education: f64,
    /// Accumulated knowledge. Lowers the carbon intensity of output.
    pub knowledge: f64,
    /// Emissions per unit of output.
    pub carbon_intensity: f64,
    /// Emissions this turn.
    pub emissions: f64,
}

impl Nation {
    pub(crate) fn starting(id: NationId, archetype: Archetype, rng: &mut ChaCha8Rng) -> Self {
        // Archetype leanings, then a little seeded variety.
        let (inequality, education, output) = match archetype {
            Archetype::Social => (0.32, 0.30, 0.9),
            Archetype::Tech => (0.48, 0.22, 1.1),
            Archetype::Resource => (0.55, 0.12, 1.0),
        };
        Self {
            id,
            archetype,
            budget: Budget::EVEN,
            population: 10.0 + rng.random_range(0.0..20.0),
            output_per_person: output * (0.9 + rng.random_range(0.0..0.2)),
            inequality,
            education,
            knowledge: 0.0,
            carbon_intensity: 1.0,
            emissions: 0.0,
        }
    }

    /// The talent pool: educated people, held back by inequality.
    pub fn talent(&self) -> f64 {
        self.population * self.education * (1.0 - self.inequality)
    }

    pub(crate) fn hash_into(&self, h: &mut Fnv1a) {
        h.u64(u64::from(self.id.0));
        for v in [
            self.budget.research,
            self.budget.social,
            self.budget.industry,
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
    }
}
