//! Goods, factories and the trade exchange.
//!
//! Phase 3 keeps logistics simple: each nation has one national stockpile,
//! factories draw from it and add to it, and nations trade through standing
//! orders on one exchange at fixed base prices. Every trade records who sold
//! to whom, so embargoes (Phase 6) can block pairs of nations. Phase 4 adds
//! the goods and factories that technologies unlock.

use serde::{Deserialize, Serialize};

use crate::map::{Resource, TileId};
use crate::nation::NationId;
use crate::tech::TechId;

/// Every good. The first six are the raw resources, in `Resource` order, so
/// `Good::from(resource).index() == resource.index()`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub enum Good {
    Coal,
    Iron,
    Copper,
    Zinc,
    Lead,
    Nickel,
    /// Iron smelted with coal.
    PigIron,
    /// Drawn copper wire.
    CopperWire,
    /// Zinc-copper (Daniell-type) cells, the first batteries.
    ZincCopperCell,
    /// A stretch of telegraph line: wire on iron fittings, powered by cells.
    TelegraphLine,
    /// Bessemer or open-hearth steel.
    Steel,
    /// Rechargeable lead-acid batteries (energy storage tier 2).
    LeadAcidBattery,
    /// Nickel-iron batteries (energy storage tier 3): long-lived, robust.
    NickelIronBattery,
    /// Telephone sets with their exchange share.
    TelephoneSet,
    /// Radio sets and transmitters.
    RadioSet,
}

impl Good {
    pub const COUNT: usize = 15;
    pub const ALL: [Good; Good::COUNT] = [
        Good::Coal,
        Good::Iron,
        Good::Copper,
        Good::Zinc,
        Good::Lead,
        Good::Nickel,
        Good::PigIron,
        Good::CopperWire,
        Good::ZincCopperCell,
        Good::TelegraphLine,
        Good::Steel,
        Good::LeadAcidBattery,
        Good::NickelIronBattery,
        Good::TelephoneSet,
        Good::RadioSet,
    ];

    pub fn index(self) -> usize {
        self as usize
    }

    pub fn is_raw(self) -> bool {
        self.index() < Resource::COUNT
    }

    /// Exchange price, in treasury units per unit of good.
    pub fn base_price(self) -> f64 {
        match self {
            Good::Coal | Good::Iron => 1.0,
            Good::Lead => 1.5,
            Good::Copper | Good::Zinc => 2.0,
            Good::Nickel => 3.0,
            Good::PigIron => 4.0,
            Good::CopperWire | Good::ZincCopperCell => 6.0,
            Good::Steel => 7.0,
            Good::LeadAcidBattery => 9.0,
            Good::NickelIronBattery => 16.0,
            Good::TelegraphLine => 20.0,
            Good::TelephoneSet => 24.0,
            Good::RadioSet => 40.0,
        }
    }

    /// How much a unit in stock adds to the nation's infrastructure, which
    /// speeds up growth (see `rules::economy`). 0 for goods that are only
    /// inputs.
    pub fn infrastructure_weight(self) -> f64 {
        match self {
            Good::TelegraphLine | Good::NickelIronBattery => 1.0,
            Good::LeadAcidBattery => 0.5,
            Good::Steel => 0.25,
            Good::TelephoneSet => 1.5,
            Good::RadioSet => 3.0,
            _ => 0.0,
        }
    }

    /// Final goods: kept, not consumed by any recipe.
    pub fn is_final(self) -> bool {
        matches!(
            self,
            Good::TelegraphLine | Good::NickelIronBattery | Good::TelephoneSet | Good::RadioSet
        )
    }
}

impl From<Resource> for Good {
    fn from(r: Resource) -> Self {
        match r {
            Resource::Coal => Good::Coal,
            Resource::Iron => Good::Iron,
            Resource::Copper => Good::Copper,
            Resource::Zinc => Good::Zinc,
            Resource::Lead => Good::Lead,
            Resource::Nickel => Good::Nickel,
        }
    }
}

/// A kind of factory: one recipe each.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub enum FactoryKind {
    IronWorks,
    WireMill,
    CellWorks,
    TelegraphWorks,
    SteelWorks,
    LeadAcidWorks,
    NickelIronWorks,
    TelephoneWorks,
    RadioWorks,
}

/// What one run of a factory takes and makes.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Recipe {
    pub inputs: &'static [(Good, f64)],
    pub output: (Good, f64),
}

impl FactoryKind {
    pub const ALL: [FactoryKind; 9] = [
        FactoryKind::IronWorks,
        FactoryKind::WireMill,
        FactoryKind::CellWorks,
        FactoryKind::TelegraphWorks,
        FactoryKind::SteelWorks,
        FactoryKind::LeadAcidWorks,
        FactoryKind::NickelIronWorks,
        FactoryKind::TelephoneWorks,
        FactoryKind::RadioWorks,
    ];

    /// The technology that allows building it (at TRL 6).
    pub fn tech(self) -> TechId {
        match self {
            FactoryKind::IronWorks => TechId::Puddling,
            FactoryKind::WireMill | FactoryKind::TelegraphWorks => TechId::Telegraph,
            FactoryKind::CellWorks => TechId::DaniellCell,
            FactoryKind::SteelWorks => TechId::Bessemer,
            FactoryKind::LeadAcidWorks => TechId::LeadAcid,
            FactoryKind::NickelIronWorks => TechId::NickelIron,
            FactoryKind::TelephoneWorks => TechId::Telephone,
            FactoryKind::RadioWorks => TechId::Radio,
        }
    }

    pub fn recipe(self) -> Recipe {
        match self {
            FactoryKind::IronWorks => Recipe {
                inputs: &[(Good::Iron, 2.0), (Good::Coal, 1.0)],
                output: (Good::PigIron, 1.0),
            },
            FactoryKind::WireMill => Recipe {
                inputs: &[(Good::Copper, 2.0), (Good::Coal, 0.5)],
                output: (Good::CopperWire, 1.0),
            },
            FactoryKind::CellWorks => Recipe {
                inputs: &[(Good::Zinc, 1.0), (Good::Copper, 1.0)],
                output: (Good::ZincCopperCell, 2.0),
            },
            FactoryKind::TelegraphWorks => Recipe {
                inputs: &[
                    (Good::CopperWire, 2.0),
                    (Good::ZincCopperCell, 1.0),
                    (Good::PigIron, 1.0),
                ],
                output: (Good::TelegraphLine, 1.0),
            },
            FactoryKind::SteelWorks => Recipe {
                inputs: &[(Good::PigIron, 1.0), (Good::Coal, 1.0)],
                output: (Good::Steel, 1.0),
            },
            FactoryKind::LeadAcidWorks => Recipe {
                inputs: &[(Good::Lead, 3.0)],
                output: (Good::LeadAcidBattery, 1.0),
            },
            FactoryKind::NickelIronWorks => Recipe {
                inputs: &[(Good::Nickel, 1.0), (Good::Steel, 1.0)],
                output: (Good::NickelIronBattery, 1.0),
            },
            FactoryKind::TelephoneWorks => Recipe {
                inputs: &[
                    (Good::CopperWire, 1.0),
                    (Good::ZincCopperCell, 1.0),
                    (Good::PigIron, 0.5),
                ],
                output: (Good::TelephoneSet, 1.0),
            },
            FactoryKind::RadioWorks => Recipe {
                inputs: &[
                    (Good::CopperWire, 1.0),
                    (Good::LeadAcidBattery, 1.0),
                    (Good::Steel, 1.0),
                ],
                output: (Good::RadioSet, 1.0),
            },
        }
    }

    /// Treasury cost to build one.
    pub fn build_cost(self) -> f64 {
        match self {
            FactoryKind::IronWorks => 20.0,
            FactoryKind::WireMill | FactoryKind::CellWorks => 25.0,
            FactoryKind::LeadAcidWorks => 30.0,
            FactoryKind::SteelWorks => 35.0,
            FactoryKind::TelegraphWorks
            | FactoryKind::NickelIronWorks
            | FactoryKind::TelephoneWorks => 40.0,
            FactoryKind::RadioWorks => 50.0,
        }
    }
}

/// Recipe runs a factory can do per turn, inputs allowing.
pub const RUNS_PER_TURN: f64 = 1.0;

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Factory {
    pub tile: TileId,
    pub owner: NationId,
    pub kind: FactoryKind,
    /// Runs done last turn (0 means it sat idle).
    pub last_runs: f64,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub enum Side {
    Buy,
    Sell,
}

/// A standing order on the exchange: buy or sell up to `amount` of a good
/// every turn until replaced. Setting `amount` to 0 cancels it.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Order {
    pub nation: NationId,
    pub good: Good,
    pub side: Side,
    pub amount: f64,
}

/// One filled trade, for metrics and (later) embargoes.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Trade {
    pub seller: NationId,
    pub buyer: NationId,
    pub good: Good,
    pub amount: f64,
    pub price: f64,
}
