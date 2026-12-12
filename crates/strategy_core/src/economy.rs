//! Goods, factories and the trade exchange.
//!
//! Phase 3 keeps logistics simple: each nation has one national stockpile,
//! factories draw from it and add to it, and nations trade through standing
//! orders on one exchange at fixed base prices. Every trade records who sold
//! to whom, so embargoes (Phase 6) can block pairs of nations.

use serde::{Deserialize, Serialize};

use crate::map::{Resource, TileId};
use crate::nation::NationId;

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
}

impl Good {
    pub const COUNT: usize = 10;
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
            Good::TelegraphLine => 20.0,
        }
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
}

/// What one run of a factory takes and makes.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Recipe {
    pub inputs: &'static [(Good, f64)],
    pub output: (Good, f64),
}

impl FactoryKind {
    pub const ALL: [FactoryKind; 4] = [
        FactoryKind::IronWorks,
        FactoryKind::WireMill,
        FactoryKind::CellWorks,
        FactoryKind::TelegraphWorks,
    ];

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
        }
    }

    /// Treasury cost to build one.
    pub fn build_cost(self) -> f64 {
        match self {
            FactoryKind::IronWorks => 20.0,
            FactoryKind::WireMill | FactoryKind::CellWorks => 25.0,
            FactoryKind::TelegraphWorks => 40.0,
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
