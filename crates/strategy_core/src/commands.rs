//! Everything a player (human or bot) can do, as data. Every command names
//! the nation issuing it; commands for things that nation does not own are
//! ignored.

use serde::{Deserialize, Serialize};

use crate::NationId;
use crate::economy::{FactoryKind, Good, Side};
use crate::map::TileId;
use crate::survey::UnitId;
use crate::tech::TechId;

/// How a nation splits its yearly budget. Shares are relative: they are
/// normalised to sum to 1 when applied, and bad values (negative, NaN) count
/// as 0. All zeros means an even split.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Budget {
    pub research: f64,
    pub social: f64,
    pub industry: f64,
    /// Clean energy and climate adaptation (dikes, flood defences).
    #[serde(default)]
    pub green: f64,
}

impl Budget {
    pub const EVEN: Self = Self {
        research: 0.25,
        social: 0.25,
        industry: 0.25,
        green: 0.25,
    };

    /// The same split, made safe: finite, non-negative, summing to 1.
    pub fn normalised(self) -> Self {
        let clean = |v: f64| if v.is_finite() && v > 0.0 { v } else { 0.0 };
        let (r, s, i, g) = (
            clean(self.research),
            clean(self.social),
            clean(self.industry),
            clean(self.green),
        );
        let total = r + s + i + g;
        if total <= 0.0 || !total.is_finite() {
            return Self::EVEN;
        }
        Self {
            research: r / total,
            social: s / total,
            industry: i / total,
            green: g / total,
        }
    }
}

/// A request to change the game, applied at the start of the next turn, in
/// the order pushed.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub enum SimCommand {
    /// Sets a nation's budget split.
    SetBudget { nation: NationId, budget: Budget },
    /// Moves a unit towards a tile over land, as far as its moves allow this
    /// turn. Once per unit per turn.
    MoveUnit {
        nation: NationId,
        unit: UnitId,
        to: TileId,
    },
    /// A survey team surveys the tile it stands on and its neighbours. Once
    /// per unit per turn, after any move.
    Survey { nation: NationId, unit: UnitId },
    /// Opens a mine on an owned tile the nation has surveyed and found a
    /// deposit on. One mine per tile.
    BuildMine { nation: NationId, tile: TileId },
    /// Builds a factory on an owned land tile with no mine or factory, paid
    /// from the treasury.
    BuildFactory {
        nation: NationId,
        tile: TileId,
        kind: FactoryKind,
    },
    /// Places or replaces the nation's standing order to buy or sell up to
    /// `amount` of a good each turn. 0 (or a bad number) cancels it.
    SetOrder {
        nation: NationId,
        good: Good,
        side: Side,
        amount: f64,
    },
    /// Points the nation's lab research at a technology (TRL below 3, every
    /// prerequisite at TRL 3 or more), or stops it with `None`. Progress
    /// already made is kept when the focus changes.
    SetResearch {
        nation: NationId,
        tech: Option<TechId>,
    },
    /// Builds the pilot plant for a technology at TRL 3, paid from the
    /// treasury. It runs every turn its inputs are in stock and takes the
    /// technology to TRL 6.
    BuildPilot { nation: NationId, tech: TechId },
    /// Starts (`active: true`) or lifts an embargo by `nation` on `target`:
    /// no trade between the two either way. It costs the nation imposing it
    /// trust and contribution score every turn it lasts. Only embargoes the
    /// nation imposed itself can be lifted.
    Embargo {
        nation: NationId,
        target: NationId,
        active: bool,
    },
}
