//! Society: how wealth is spread, whether basic needs are met, trust, the
//! talent pool and unrest (Phase 5).
//!
//! People are split into five equal income bands (quintiles). Each band gets
//! a share of national output; social spending pulls the shares towards
//! equal and industrial spending concentrates them at the top. A band's
//! basic needs are covered by its income plus public services. Coverage
//! decides who can study (education and talent) and, with inequality and
//! trust, how much pressure builds up towards unrest. Unrest climbs a ladder
//! of levels, each slowing output, factories and science.

use serde::{Deserialize, Serialize};

use crate::Budget;
use crate::hash::Fnv1a;

/// Income bands: quintiles, poorest first.
pub const BANDS: usize = 5;
/// Output per person that covers one person's basic needs (food, housing,
/// health) in full.
pub const BASIC_NEED: f64 = 0.8;
/// Public services per person, as a share of output per person, at a fully
/// social budget. Shared equally by every band.
pub const SERVICE_SHARE: f64 = 0.3;
/// The share profile industry pulls towards: a Gilded Age spread.
pub const CONCENTRATED: [f64; BANDS] = [0.02, 0.04, 0.08, 0.16, 0.70];
/// Per turn, at a fully social or fully industrial budget, how far the band
/// shares move towards equal or towards `CONCENTRATED`.
pub const EQUALISING_RATE: f64 = 0.03;
pub const CONCENTRATING_RATE: f64 = 0.015;
/// Inequality people accept before it erodes trust and builds pressure.
pub const TOLERATED_GINI: f64 = 0.35;
/// How fast the unrest score follows the pressure (a share per turn), so
/// unrest builds up and calms down over several years.
pub const UNREST_INERTIA: f64 = 0.2;

/// The rungs of the unrest ladder.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub enum UnrestLevel {
    Calm,
    Grumbling,
    Strikes,
    Riots,
    Uprising,
}

impl UnrestLevel {
    pub const ALL: [UnrestLevel; 5] = [
        UnrestLevel::Calm,
        UnrestLevel::Grumbling,
        UnrestLevel::Strikes,
        UnrestLevel::Riots,
        UnrestLevel::Uprising,
    ];
    /// Unrest score at which each rung above Calm starts.
    pub const THRESHOLDS: [f64; 4] = [0.15, 0.3, 0.45, 0.6];

    pub fn from_score(score: f64) -> Self {
        let rung = Self::THRESHOLDS.iter().filter(|&&t| score >= t).count();
        Self::ALL[rung.min(Self::ALL.len() - 1)]
    }

    pub fn rung(self) -> u8 {
        self as u8
    }

    pub fn name(self) -> &'static str {
        match self {
            UnrestLevel::Calm => "calm",
            UnrestLevel::Grumbling => "grumbling",
            UnrestLevel::Strikes => "strikes",
            UnrestLevel::Riots => "riots",
            UnrestLevel::Uprising => "uprising",
        }
    }

    /// Research points are multiplied by this.
    pub fn research_factor(self) -> f64 {
        1.0 - 0.15 * f64::from(self.rung())
    }

    /// Taken off yearly output growth.
    pub fn growth_penalty(self) -> f64 {
        0.003 * f64::from(self.rung())
    }

    /// Factories run at most this share of their normal runs: strikes and
    /// worse stop work.
    pub fn work_factor(self) -> f64 {
        match self {
            UnrestLevel::Calm | UnrestLevel::Grumbling => 1.0,
            UnrestLevel::Strikes => 0.8,
            UnrestLevel::Riots => 0.6,
            UnrestLevel::Uprising => 0.3,
        }
    }
}

/// One nation's society.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Society {
    /// Share of national output going to each income band, poorest first.
    /// Always sums to 1.
    pub bands: [f64; BANDS],
    /// Share of each band's basic needs that are met, 0 to 1.
    pub coverage: [f64; BANDS],
    /// Trust in institutions, 0 to 1. Lowers unrest pressure and raises tax
    /// compliance.
    pub trust: f64,
    /// Pressure towards unrest this turn, from unmet needs, inequality and
    /// distrust.
    pub pressure: f64,
    /// The unrest score, which follows the pressure with some inertia.
    pub unrest: f64,
    pub level: UnrestLevel,
}

impl Society {
    pub(crate) fn starting(bands: [f64; BANDS]) -> Self {
        Self {
            bands,
            coverage: [0.0; BANDS],
            trust: 0.5,
            pressure: 0.0,
            unrest: 0.0,
            level: UnrestLevel::Calm,
        }
    }

    /// The Gini index of the band shares: 0 when equal, 0.8 when the top
    /// band holds everything (the most five bands can show).
    pub fn gini(&self) -> f64 {
        gini(&self.bands)
    }

    /// Mean basic-needs coverage over all people.
    pub fn mean_coverage(&self) -> f64 {
        self.coverage.iter().sum::<f64>() / BANDS as f64
    }

    /// Recomputes coverage for this output per person and budget.
    pub(crate) fn update_coverage(&mut self, output_per_person: f64, budget: Budget) {
        let services = SERVICE_SHARE * budget.social * output_per_person;
        for (c, share) in self.coverage.iter_mut().zip(self.bands) {
            let income = share * BANDS as f64 * output_per_person;
            *c = ((income + services) / BASIC_NEED).clamp(0.0, 1.0);
        }
    }

    /// Moves band shares with the budget: social spending equalises,
    /// industrial spending concentrates. Each step is a blend of shares that
    /// sum to 1, so the total stays 1.
    pub(crate) fn redistribute(&mut self, budget: Budget) {
        let to_equal = (EQUALISING_RATE * budget.social).clamp(0.0, 1.0);
        let to_top = (CONCENTRATING_RATE * budget.industry).clamp(0.0, 1.0);
        for (share, top) in self.bands.iter_mut().zip(CONCENTRATED) {
            *share += to_equal * (1.0 / BANDS as f64 - *share);
            *share += to_top * (top - *share);
        }
    }

    /// Trust and unrest for this turn, from coverage and inequality.
    pub(crate) fn update_mood(&mut self) {
        let coverage = self.mean_coverage();
        let gini = self.gini();
        self.trust = (self.trust + 0.03 * (coverage - 0.7) - 0.05 * (gini - TOLERATED_GINI)
            + if self.level >= UnrestLevel::Riots {
                -0.02
            } else {
                0.0
            })
        .clamp(0.0, 1.0);
        self.pressure =
            ((1.0 - coverage) + 3.0 * (gini - TOLERATED_GINI).max(0.0) + 0.5 * (0.5 - self.trust))
                .max(0.0);
        self.unrest = (self.unrest + UNREST_INERTIA * (self.pressure - self.unrest)).max(0.0);
        self.level = UnrestLevel::from_score(self.unrest);
    }

    pub(crate) fn hash_into(&self, h: &mut Fnv1a) {
        for v in self.bands.iter().chain(&self.coverage) {
            h.f64(*v);
        }
        h.f64(self.trust);
        h.f64(self.pressure);
        h.f64(self.unrest);
        h.u64(u64::from(self.level.rung()));
    }
}

/// Gini index of equal-sized bands from their income shares (poorest
/// first): one minus twice the area under the Lorenz curve.
pub fn gini(bands: &[f64; BANDS]) -> f64 {
    let mut cumulative = 0.0;
    let mut area = 0.0;
    for share in bands {
        let next = cumulative + share;
        area += (cumulative + next) / BANDS as f64;
        cumulative = next;
    }
    1.0 - area
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn gini_is_zero_when_equal_and_point_eight_when_the_top_has_all() {
        assert!(gini(&[0.2; BANDS]).abs() < 1e-12);
        assert!((gini(&[0.0, 0.0, 0.0, 0.0, 1.0]) - 0.8).abs() < 1e-12);
        let g = gini(&CONCENTRATED);
        assert!(g > 0.5 && g < 0.7, "{g}");
    }

    #[test]
    fn the_ladder_has_a_rung_per_threshold() {
        assert_eq!(UnrestLevel::from_score(0.0), UnrestLevel::Calm);
        assert_eq!(UnrestLevel::from_score(0.15), UnrestLevel::Grumbling);
        assert_eq!(UnrestLevel::from_score(0.44), UnrestLevel::Strikes);
        assert_eq!(UnrestLevel::from_score(0.5), UnrestLevel::Riots);
        assert_eq!(UnrestLevel::from_score(9.0), UnrestLevel::Uprising);
    }

    #[test]
    fn redistribution_keeps_shares_summing_to_one() {
        let mut s = Society::starting([0.05, 0.1, 0.15, 0.25, 0.45]);
        for social in [0.0, 0.3, 1.0] {
            for _ in 0..50 {
                s.redistribute(Budget {
                    research: 0.0,
                    social,
                    industry: 1.0 - social,
                    green: 0.0,
                });
                assert!((s.bands.iter().sum::<f64>() - 1.0).abs() < 1e-9);
            }
        }
    }
}
