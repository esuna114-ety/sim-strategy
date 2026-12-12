//! Everything a player (human or bot) can do, as data.

use serde::{Deserialize, Serialize};

use crate::NationId;

/// How a nation splits its yearly budget. Shares are relative: they are
/// normalised to sum to 1 when applied, and bad values (negative, NaN) count
/// as 0. All zeros means an even split.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Budget {
    pub research: f64,
    pub social: f64,
    pub industry: f64,
}

impl Budget {
    pub const EVEN: Self = Self {
        research: 1.0 / 3.0,
        social: 1.0 / 3.0,
        industry: 1.0 / 3.0,
    };

    /// The same split, made safe: finite, non-negative, summing to 1.
    pub fn normalised(self) -> Self {
        let clean = |v: f64| if v.is_finite() && v > 0.0 { v } else { 0.0 };
        let (r, s, i) = (
            clean(self.research),
            clean(self.social),
            clean(self.industry),
        );
        let total = r + s + i;
        if total <= 0.0 || !total.is_finite() {
            return Self::EVEN;
        }
        Self {
            research: r / total,
            social: s / total,
            industry: i / total,
        }
    }
}

/// A request to change the game, applied at the start of the next turn.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub enum SimCommand {
    /// Sets a nation's budget split. Unknown nations are ignored.
    SetBudget { nation: NationId, budget: Budget },
}
