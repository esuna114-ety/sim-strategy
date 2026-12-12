//! The tech tree with technology readiness levels (TRL).
//!
//! Every technology climbs TRL 1 to 9 in three bands, each driven by
//! something different:
//!
//! - **Lab (TRL 1 to 3):** research points from the research budget and the
//!   talent pool, spent on the nation's current research focus.
//! - **Pilot (TRL 4 to 6):** a pilot plant, paid from the treasury, that
//!   needs its inputs every turn it runs. TRL 6 allows the first factory.
//! - **Deployment (TRL 7 to 9):** cumulative output of the technology's
//!   product in the nation's own factories.
//!
//! Output also drives a learning curve: each doubling of what a nation has
//! made with a technology cuts the inputs per unit by 15%, down to half.

use serde::{Deserialize, Serialize};

use crate::economy::{FactoryKind, Good};
use crate::hash::Fnv1a;

/// A family of technologies that improve on each other.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum Domain {
    EnergyStorage,
    Steel,
    Communication,
}

impl Domain {
    pub fn name(self) -> &'static str {
        match self {
            Domain::EnergyStorage => "energy storage",
            Domain::Steel => "steel",
            Domain::Communication => "communication",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub enum TechId {
    /// Zinc-copper cell (Daniell, 1836): energy storage tier 1.
    DaniellCell,
    /// Lead-acid battery (Planté, 1859): tier 2, the first rechargeable.
    LeadAcid,
    /// Nickel-iron battery (Jungner and Edison, 1901): tier 3.
    NickelIron,
    /// Puddled wrought iron (Cort, 1784).
    Puddling,
    /// Bessemer converter (1856): the first cheap mass steel.
    Bessemer,
    /// Siemens-Martin open-hearth furnace (1865): more steel per charge.
    OpenHearth,
    /// Electric telegraph (Cooke and Wheatstone, Morse, 1837).
    Telegraph,
    /// Telephone (Bell, 1876).
    Telephone,
    /// Radio (Marconi, 1895).
    Radio,
}

/// How a technology changes the game once deployed.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub enum Effect {
    /// Allows building this factory kind from TRL 6.
    Unlocks(FactoryKind),
    /// From TRL 7, every factory of this kind makes this much more per run.
    Boosts(FactoryKind, f64),
}

/// The fixed data of one technology.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct TechInfo {
    pub name: &'static str,
    pub domain: Domain,
    /// When it was first demonstrated in our world, for the tech cards.
    pub real_year: u16,
    /// Needed at TRL 3 or more before lab research can start.
    pub prerequisites: &'static [TechId],
    /// Research points from TRL 0 to 3, a third per level.
    pub lab_cost: f64,
    /// Treasury cost of the pilot plant.
    pub pilot_cost: f64,
    /// What the pilot plant consumes each turn it runs.
    pub pilot_inputs: &'static [(Good, f64)],
    /// The good whose output counts towards TRL 7 to 9.
    pub product: Good,
    pub effect: Effect,
}

impl TechId {
    pub const COUNT: usize = 9;
    pub const ALL: [TechId; TechId::COUNT] = [
        TechId::DaniellCell,
        TechId::LeadAcid,
        TechId::NickelIron,
        TechId::Puddling,
        TechId::Bessemer,
        TechId::OpenHearth,
        TechId::Telegraph,
        TechId::Telephone,
        TechId::Radio,
    ];
    /// Known and deployed everywhere in 1850.
    pub const STARTING: [TechId; 3] = [TechId::DaniellCell, TechId::Puddling, TechId::Telegraph];

    pub fn index(self) -> usize {
        self as usize
    }

    pub fn info(self) -> TechInfo {
        use Good as G;
        match self {
            TechId::DaniellCell => TechInfo {
                name: "Daniell cell",
                domain: Domain::EnergyStorage,
                real_year: 1836,
                prerequisites: &[],
                lab_cost: 0.0,
                pilot_cost: 0.0,
                pilot_inputs: &[],
                product: G::ZincCopperCell,
                effect: Effect::Unlocks(FactoryKind::CellWorks),
            },
            TechId::LeadAcid => TechInfo {
                name: "Lead-acid battery",
                domain: Domain::EnergyStorage,
                real_year: 1859,
                prerequisites: &[TechId::DaniellCell],
                lab_cost: 8.0,
                pilot_cost: 20.0,
                pilot_inputs: &[(G::Lead, 1.0)],
                product: G::LeadAcidBattery,
                effect: Effect::Unlocks(FactoryKind::LeadAcidWorks),
            },
            TechId::NickelIron => TechInfo {
                name: "Nickel-iron battery",
                domain: Domain::EnergyStorage,
                real_year: 1901,
                prerequisites: &[TechId::LeadAcid, TechId::Bessemer],
                lab_cost: 30.0,
                pilot_cost: 40.0,
                pilot_inputs: &[(G::Nickel, 0.5), (G::Steel, 0.5)],
                product: G::NickelIronBattery,
                effect: Effect::Unlocks(FactoryKind::NickelIronWorks),
            },
            TechId::Puddling => TechInfo {
                name: "Puddling furnace",
                domain: Domain::Steel,
                real_year: 1784,
                prerequisites: &[],
                lab_cost: 0.0,
                pilot_cost: 0.0,
                pilot_inputs: &[],
                product: G::PigIron,
                effect: Effect::Unlocks(FactoryKind::IronWorks),
            },
            TechId::Bessemer => TechInfo {
                name: "Bessemer converter",
                domain: Domain::Steel,
                real_year: 1856,
                prerequisites: &[TechId::Puddling],
                lab_cost: 6.0,
                pilot_cost: 25.0,
                pilot_inputs: &[(G::PigIron, 1.0)],
                product: G::Steel,
                effect: Effect::Unlocks(FactoryKind::SteelWorks),
            },
            TechId::OpenHearth => TechInfo {
                name: "Open-hearth furnace",
                domain: Domain::Steel,
                real_year: 1865,
                prerequisites: &[TechId::Bessemer],
                lab_cost: 12.0,
                pilot_cost: 30.0,
                pilot_inputs: &[(G::PigIron, 1.0), (G::Coal, 0.5)],
                product: G::Steel,
                effect: Effect::Boosts(FactoryKind::SteelWorks, 1.25),
            },
            TechId::Telegraph => TechInfo {
                name: "Electric telegraph",
                domain: Domain::Communication,
                real_year: 1837,
                prerequisites: &[],
                lab_cost: 0.0,
                pilot_cost: 0.0,
                pilot_inputs: &[],
                product: G::TelegraphLine,
                effect: Effect::Unlocks(FactoryKind::TelegraphWorks),
            },
            TechId::Telephone => TechInfo {
                name: "Telephone",
                domain: Domain::Communication,
                real_year: 1876,
                prerequisites: &[TechId::Telegraph],
                lab_cost: 16.0,
                pilot_cost: 30.0,
                pilot_inputs: &[(G::CopperWire, 0.5), (G::ZincCopperCell, 0.5)],
                product: G::TelephoneSet,
                effect: Effect::Unlocks(FactoryKind::TelephoneWorks),
            },
            TechId::Radio => TechInfo {
                name: "Radio",
                domain: Domain::Communication,
                real_year: 1895,
                prerequisites: &[TechId::Telephone, TechId::LeadAcid],
                lab_cost: 36.0,
                pilot_cost: 45.0,
                pilot_inputs: &[(G::CopperWire, 0.5), (G::LeadAcidBattery, 0.5)],
                product: G::RadioSet,
                effect: Effect::Unlocks(FactoryKind::RadioWorks),
            },
        }
    }
}

/// The TRL a technology must reach before its factories can be built.
pub const FIRST_FACTORY_TRL: u8 = 6;
/// Turns a running pilot plant needs per TRL step (4, 5, 6).
pub const PILOT_TURNS_PER_LEVEL: f64 = 3.0;
/// Cumulative output needed to reach TRL 7, 8 and 9.
pub const DEPLOYMENT_OUTPUT: [f64; 3] = [3.0, 12.0, 40.0];
/// Research points per unit of research budget times the square root of
/// talent.
pub const RESEARCH_SPEED: f64 = 2.5;
/// Lab research goes this much faster once another nation has deployed the
/// technology (TRL 7+): published science and visiting engineers.
pub const SPILLOVER: f64 = 4.0 / 3.0;
/// Output that counts as the first "doubling" of the learning curve.
pub const LEARNING_BASE: f64 = 10.0;
/// Input factor per doubling of cumulative output, and its floor.
pub const LEARNING_RATE: f64 = 0.85;
pub const LEARNING_FLOOR: f64 = 0.5;

/// Where one nation stands with one technology.
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct TechProgress {
    /// Technology readiness level, 0 (unknown) to 9 (mature).
    pub trl: u8,
    /// Progress towards the next level: research points in the lab band,
    /// pilot turns in the pilot band.
    pub progress: f64,
    /// A pilot plant is built and runs while inputs allow (TRL 3 to 5).
    pub pilot: bool,
    /// Cumulative output of the product since TRL 6 (all output for the
    /// starting technologies). Drives TRL 7 to 9 and the learning curve.
    pub produced: f64,
}

impl TechProgress {
    /// Input factor from the learning curve: `LEARNING_RATE` per doubling of
    /// cumulative output past `LEARNING_BASE`, never below `LEARNING_FLOOR`.
    pub fn learning_factor(&self) -> f64 {
        let mut factor = 1.0;
        let mut threshold = LEARNING_BASE;
        while self.produced >= threshold && factor > LEARNING_FLOOR {
            factor *= LEARNING_RATE;
            threshold *= 2.0;
        }
        factor.max(LEARNING_FLOOR)
    }

    pub(crate) fn hash_into(&self, h: &mut Fnv1a) {
        h.u64(u64::from(self.trl));
        h.f64(self.progress);
        h.u64(u64::from(self.pilot));
        h.f64(self.produced);
    }
}

/// One nation's whole tech state.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct NationTech {
    /// The technology lab research goes to, if any.
    pub focus: Option<TechId>,
    pub techs: [TechProgress; TechId::COUNT],
}

impl NationTech {
    pub(crate) fn starting() -> Self {
        let mut techs = [TechProgress::default(); TechId::COUNT];
        for t in TechId::STARTING {
            techs[t.index()].trl = 9;
        }
        Self { focus: None, techs }
    }

    pub fn get(&self, tech: TechId) -> &TechProgress {
        &self.techs[tech.index()]
    }

    pub fn trl(&self, tech: TechId) -> u8 {
        self.techs[tech.index()].trl
    }

    /// Lab research on `tech` is possible: not past the lab band yet and
    /// every prerequisite at TRL 3 or more.
    pub fn can_research(&self, tech: TechId) -> bool {
        self.trl(tech) < 3 && tech.info().prerequisites.iter().all(|&p| self.trl(p) >= 3)
    }

    /// Factories of this kind may be built.
    pub fn allows(&self, kind: FactoryKind) -> bool {
        self.trl(kind.tech()) >= FIRST_FACTORY_TRL
    }

    /// Output multiplier for a factory kind from deployed improvements.
    pub fn output_bonus(&self, kind: FactoryKind) -> f64 {
        let mut bonus = 1.0;
        for t in TechId::ALL {
            if let Effect::Boosts(k, b) = t.info().effect
                && k == kind
                && self.trl(t) >= 7
            {
                bonus *= b;
            }
        }
        bonus
    }

    pub(crate) fn hash_into(&self, h: &mut Fnv1a) {
        h.u64(self.focus.map_or(u64::MAX, |t| t as u64));
        for t in &self.techs {
            t.hash_into(h);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_tech_that_unlocks_a_factory_is_the_one_that_gates_it() {
        for t in TechId::ALL {
            if let Effect::Unlocks(kind) = t.info().effect {
                assert_eq!(kind.tech(), t);
            }
        }
        // Every new kind is gated by a tech that does not start deployed,
        // apart from the telegraph chain of 1850.
        for kind in FactoryKind::ALL {
            let starting = TechId::STARTING.contains(&kind.tech());
            assert_eq!(starting, FactoryKind::ALL[..4].contains(&kind), "{kind:?}");
        }
    }

    #[test]
    fn prerequisites_come_from_earlier_or_starting_techs_and_never_loop() {
        // Each prerequisite is either a starting tech or needs fewer steps.
        fn depth(t: TechId, guard: usize) -> usize {
            assert!(guard < TechId::COUNT, "prerequisite loop at {t:?}");
            t.info()
                .prerequisites
                .iter()
                .map(|&p| depth(p, guard + 1) + 1)
                .max()
                .unwrap_or(0)
        }
        for t in TechId::ALL {
            depth(t, 0);
        }
    }

    #[test]
    fn the_learning_curve_cuts_inputs_per_doubling_down_to_half() {
        let at = |produced| {
            TechProgress {
                produced,
                ..TechProgress::default()
            }
            .learning_factor()
        };
        assert_eq!(at(0.0), 1.0);
        assert_eq!(at(9.9), 1.0);
        assert!((at(10.0) - 0.85).abs() < 1e-12);
        assert!((at(20.0) - 0.85 * 0.85).abs() < 1e-12);
        assert_eq!(at(1e9), LEARNING_FLOOR);
    }
}
