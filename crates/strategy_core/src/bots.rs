//! Simple AI players for balance runs (and later, the game's AI nations).
//! A bot only looks at the state and pushes commands, like a human player.

use serde::{Deserialize, Serialize};

use crate::{Budget, Nation, SimCommand, SimWorld};

/// A fixed play style.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum Strategy {
    Balanced,
    TechRush,
    SocialFirst,
    Industrial,
}

impl Strategy {
    pub const ALL: [Self; 4] = [
        Self::Balanced,
        Self::TechRush,
        Self::SocialFirst,
        Self::Industrial,
    ];

    pub fn name(self) -> &'static str {
        match self {
            Self::Balanced => "balanced",
            Self::TechRush => "tech-rush",
            Self::SocialFirst => "social-first",
            Self::Industrial => "industrial",
        }
    }

    /// This turn's budget for a nation.
    pub fn budget(self, nation: &Nation) -> Budget {
        let b = |research, social, industry| Budget {
            research,
            social,
            industry,
        };
        match self {
            Self::Balanced => {
                // Leans social when inequality runs high.
                if nation.inequality > 0.45 {
                    b(0.3, 0.45, 0.25)
                } else {
                    Budget::EVEN
                }
            }
            Self::TechRush => b(0.6, 0.15, 0.25),
            Self::SocialFirst => b(0.25, 0.55, 0.2),
            Self::Industrial => b(0.15, 0.1, 0.75),
        }
    }
}

/// Each nation's bot pushes its budget for the coming turn.
pub fn play_turn(world: &mut SimWorld, strategies: &[Strategy]) {
    let commands: Vec<SimCommand> = world
        .nations()
        .iter()
        .zip(strategies)
        .map(|(nation, strategy)| SimCommand::SetBudget {
            nation: nation.id,
            budget: strategy.budget(nation),
        })
        .collect();
    for command in commands {
        world.push_command(command);
    }
}
