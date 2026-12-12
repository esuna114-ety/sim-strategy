//! What each nation knows about the subsurface, its units, and its mines.

use serde::{Deserialize, Serialize};

use crate::map::{Resource, TileId};
use crate::nation::NationId;

/// One nation's knowledge of one tile's subsurface.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub enum Knowledge {
    /// Never surveyed.
    Unknown,
    /// Surveyed: nothing worth mining.
    Empty,
    /// Surveyed: a deposit of this resource, with a size range that contains
    /// the true size at the time of the survey.
    Deposit {
        resource: Resource,
        low: f64,
        high: f64,
    },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub struct UnitId(pub u16);

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum UnitKind {
    /// Finds deposits: surveys the tile it stands on and its neighbours.
    SurveyTeam,
}

impl UnitKind {
    /// Steps per turn over land.
    pub fn moves(self) -> usize {
        match self {
            UnitKind::SurveyTeam => 3,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Unit {
    pub id: UnitId,
    pub owner: NationId,
    pub kind: UnitKind,
    pub at: TileId,
    /// Already moved this turn.
    pub moved: bool,
    /// Already surveyed this turn.
    pub surveyed: bool,
}

/// A mine on a deposit, extracting into its owner's stockpile each turn.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Mine {
    pub tile: TileId,
    pub owner: NationId,
}

/// Units extracted per mine per turn (less when the deposit runs low).
pub const MINE_RATE: f64 = 2.0;
/// How far a survey sees: the tile and its neighbours.
pub const SURVEY_RADIUS: u32 = 1;
