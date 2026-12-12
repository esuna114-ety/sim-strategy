//! The shared commons, crises and the end of the game (Phase 6).
//!
//! Every nation's emissions feed one climate track. Warming raises the
//! yearly flood risk of nations with exposed land (coasts, wetlands); green
//! spending buys clean energy (fewer emissions) and adaptation (smaller
//! flood damage). Past the tipping point everyone loses at once.
//!
//! Crises are telegraphed: each has a visible risk driven by choices.
//! - **Critical-mineral shortage:** when one nation mines most of the
//!   world's copper, zinc, lead or nickel, a disaster or strike can stop its
//!   mines of that mineral for a few years.
//! - **Embargo:** when a nation buys most of its imports from one partner,
//!   tension can make that partner cut all trade with it for a few years.
//!   Nations can also impose embargoes themselves, at a cost.
//!
//! The first victory is **Flourishing**: basic needs met, wealth fairly
//! shared, trust and calm, energy mostly clean, held for ten turns in a row
//! while warming stays under the ceiling. Every nation that gets there by
//! 2100 shares the win; the contribution score ranks them.

use serde::{Deserialize, Serialize};

use crate::hash::Fnv1a;
use crate::map::Resource;
use crate::nation::NationId;
use crate::society::UnrestLevel;

/// Cumulative emissions that warm the world by one degree.
pub const EMISSIONS_PER_DEGREE: f64 = 1500.0;
/// Warming the world must stay under for a shared win.
pub const WARMING_CEILING: f64 = 2.0;
/// Warming at which the climate tips and everyone loses.
pub const TIPPING_POINT: f64 = 3.0;
/// Yearly flood chance per degree of warming for a fully exposed nation.
pub const FLOOD_RATE: f64 = 0.15;
/// Share of output per person a flood destroys without adaptation.
pub const FLOOD_DAMAGE: f64 = 0.04;
/// Minerals a shortage can hit (coal and iron are found everywhere).
pub const CRITICAL: [Resource; 4] = [
    Resource::Copper,
    Resource::Zinc,
    Resource::Lead,
    Resource::Nickel,
];
/// Yearly shortage chance when one nation mines all of a mineral; zero at
/// half or less.
pub const SHORTAGE_RATE: f64 = 0.015;
pub const SHORTAGE_YEARS: u16 = 5;
/// Yearly embargo chance when one partner supplies all of a nation's
/// imports; zero at half or less, and below `EMBARGO_MIN_IMPORTS`.
pub const EMBARGO_RATE: f64 = 0.012;
pub const EMBARGO_MIN_IMPORTS: f64 = 5.0;
pub const EMBARGO_YEARS: u16 = 6;
/// Turns in a row a nation must hold every Flourishing condition.
pub const FLOURISHING_TURNS: u16 = 10;
/// Cumulative years at uprising after which a nation has collapsed and can
/// no longer win.
pub const COLLAPSE_UPRISING_YEARS: u16 = 15;

/// What every nation shares: the global commons.
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Commons {
    /// Cumulative emissions of all nations since 1850.
    pub cumulative_emissions: f64,
    /// World emissions in the last turn.
    pub yearly_emissions: f64,
    /// Degrees of warming since 1850.
    pub warming: f64,
}

impl Commons {
    pub(crate) fn add(&mut self, yearly: f64) {
        self.yearly_emissions = yearly;
        self.cumulative_emissions += yearly;
        self.warming = self.cumulative_emissions / EMISSIONS_PER_DEGREE;
    }

    pub(crate) fn hash_into(&self, h: &mut Fnv1a) {
        h.f64(self.cumulative_emissions);
        h.f64(self.yearly_emissions);
        h.f64(self.warming);
    }
}

/// The yearly flood chance for a nation with this exposure.
pub fn flood_risk(warming: f64, exposure: f64) -> f64 {
    (FLOOD_RATE * warming.max(0.0) * exposure).clamp(0.0, 0.9)
}

/// The yearly shortage chance for a mineral where one nation mines this
/// share of the world's output.
pub fn shortage_risk(top_share: f64) -> f64 {
    (SHORTAGE_RATE * 2.0 * (top_share - 0.5)).clamp(0.0, SHORTAGE_RATE)
}

/// The yearly embargo chance for a nation buying this share of its imports
/// from one partner, out of this much in total.
pub fn embargo_risk(top_share: f64, total_imports: f64) -> f64 {
    if total_imports < EMBARGO_MIN_IMPORTS {
        return 0.0;
    }
    (EMBARGO_RATE * 2.0 * (top_share - 0.5)).clamp(0.0, EMBARGO_RATE)
}

/// A mineral shortage in force: the supplier's mines of it stand still.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Shortage {
    pub resource: Resource,
    pub supplier: NationId,
    /// The first year it no longer applies.
    pub until: u16,
}

/// An embargo in force: no trade between the two nations either way.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Embargo {
    pub by: NationId,
    pub on: NationId,
    /// The first year it no longer applies; `None` for an embargo a nation
    /// imposed itself, which lasts until it lifts it.
    pub until: Option<u16>,
}

/// Something that happened last turn, for the gazette, the batch runner and
/// tests.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub enum Event {
    Flood {
        nation: NationId,
        damage: f64,
    },
    ShortageStarted(Shortage),
    EmbargoStarted(Embargo),
    /// A nation held every Flourishing condition for long enough.
    Flourished {
        nation: NationId,
    },
    /// A nation spent too long in uprising and can no longer win.
    Collapsed {
        nation: NationId,
    },
    /// The climate tipped: everyone loses.
    ClimateCollapse,
}

/// How the game stands or ended.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub enum Outcome {
    /// Still being played.
    Ongoing,
    /// The climate crossed the tipping point: everyone lost.
    ClimateCollapse { year: u16 },
    /// 2100 reached, warming under the ceiling, and these nations reached
    /// Flourishing: they share the win.
    SharedWin { winners: Vec<NationId> },
    /// 2100 reached without a shared win (nobody flourished, or warming
    /// broke the ceiling). The contribution score still ranks nations.
    TimeRanOut,
}

/// One nation's standing in the commons and the race to Flourishing.
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Standing {
    /// Share of the nation's energy that is clean, 0 to 1. Cuts emissions.
    pub clean_share: f64,
    /// Climate adaptation (dikes, defences), 0 to 1. Cuts flood damage.
    pub adaptation: f64,
    /// Share of its land exposed to floods (coast and wetland), fixed by
    /// the map.
    pub exposure: f64,
    /// Turns in a row it has held every Flourishing condition.
    pub streak: u16,
    /// The year it first reached Flourishing, if it did.
    pub flourished: Option<u16>,
    /// Cumulative years at uprising.
    pub uprising_years: u16,
    pub collapsed: bool,
    /// What it has given the world: emissions avoided, exports, technology
    /// others learnt from, years flourishing; minus embargoes it imposed.
    pub contribution: f64,
}

impl Standing {
    pub(crate) fn hash_into(&self, h: &mut Fnv1a) {
        h.f64(self.clean_share);
        h.f64(self.adaptation);
        h.f64(self.exposure);
        h.u64(u64::from(self.streak));
        h.u64(self.flourished.map_or(u64::MAX, u64::from));
        h.u64(u64::from(self.uprising_years));
        h.u64(u64::from(self.collapsed));
        h.f64(self.contribution);
    }
}

/// The Flourishing conditions of the first victory (design doc, first
/// guesses to tune with the batch runner).
pub const FLOURISHING_COVERAGE: f64 = 0.95;
pub const FLOURISHING_GINI: f64 = 0.30;
pub const FLOURISHING_TRUST: f64 = 0.6;
pub const FLOURISHING_CLEAN: f64 = 0.9;

/// Whether a nation meets every Flourishing condition this turn.
pub fn meets_flourishing(
    coverage: f64,
    gini: f64,
    trust: f64,
    level: UnrestLevel,
    clean_share: f64,
) -> bool {
    coverage >= FLOURISHING_COVERAGE
        && gini < FLOURISHING_GINI
        && trust >= FLOURISHING_TRUST
        && level <= UnrestLevel::Grumbling
        && clean_share >= FLOURISHING_CLEAN
}

/// Contribution score weights.
pub const CONTRIBUTION_PER_EMISSION_AVOIDED: f64 = 0.1;
pub const CONTRIBUTION_PER_EXPORT_VALUE: f64 = 0.01;
pub const CONTRIBUTION_PER_TECH_SHARED: f64 = 0.5;
pub const CONTRIBUTION_PER_FLOURISHING_YEAR: f64 = 5.0;
pub const CONTRIBUTION_PER_EMBARGO_YEAR: f64 = -2.0;
/// Trust an imposed embargo costs its nation every turn.
pub const EMBARGO_TRUST_COST: f64 = 0.01;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn risks_are_zero_until_dependence_passes_half_and_capped() {
        assert_eq!(shortage_risk(0.5), 0.0);
        assert!((shortage_risk(0.75) - SHORTAGE_RATE / 2.0).abs() < 1e-12);
        assert_eq!(shortage_risk(1.0), SHORTAGE_RATE);
        assert_eq!(embargo_risk(1.0, 1.0), 0.0, "too small to matter");
        assert_eq!(embargo_risk(1.0, 100.0), EMBARGO_RATE);
        assert_eq!(flood_risk(0.0, 1.0), 0.0);
        assert!(flood_risk(100.0, 1.0) <= 0.9);
    }

    #[test]
    fn warming_follows_cumulative_emissions() {
        let mut c = Commons::default();
        c.add(EMISSIONS_PER_DEGREE / 2.0);
        c.add(EMISSIONS_PER_DEGREE / 2.0);
        assert!((c.warming - 1.0).abs() < 1e-12);
        assert_eq!(c.yearly_emissions, EMISSIONS_PER_DEGREE / 2.0);
    }
}
