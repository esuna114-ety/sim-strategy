//! Simple AI players for balance runs (and later, the game's AI nations).
//! A bot only looks at the state and pushes commands, like a human player.

use serde::{Deserialize, Serialize};

use crate::{Budget, Knowledge, Nation, SimCommand, SimWorld, TileId, UnitKind};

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

/// Each nation's bot pushes its commands for the coming turn: its budget,
/// where its survey teams go, and which deposits to mine.
pub fn play_turn(world: &mut SimWorld, strategies: &[Strategy]) {
    let mut commands = Vec::new();
    for (nation, strategy) in world.nations().iter().zip(strategies) {
        commands.push(SimCommand::SetBudget {
            nation: nation.id,
            budget: strategy.budget(nation),
        });
        survey_orders(world, nation, &mut commands);
        mine_orders(world, nation, &mut commands);
    }
    for command in commands {
        world.push_command(command);
    }
}

/// Send each survey team to the nearest unsurveyed land it can walk to (own
/// land wins a tie), then survey there.
fn survey_orders(world: &SimWorld, nation: &Nation, out: &mut Vec<SimCommand>) {
    let map = world.map();
    let max_radius = map.width() + map.height();
    for unit in world.units() {
        if unit.owner != nation.id || unit.kind != UnitKind::SurveyTeam {
            continue;
        }
        let Some(landmass) = map.landmass(unit.at) else {
            continue;
        };
        let Some(centre) = map.tile(unit.at).map(|t| t.hex) else {
            continue;
        };
        let mut target = None;
        if world.unknown_land(nation.id, landmass) > 0 {
            // Search outwards ring by ring; stop at the first ring with a hit.
            for radius in 1..=max_radius {
                target = centre
                    .ring(radius)
                    .into_iter()
                    .filter_map(|h| map.id_of(h))
                    .filter(|&t| {
                        map.connected(unit.at, t)
                            && world.knowledge(nation.id, t) == Knowledge::Unknown
                    })
                    .map(|t| (map.tile(t).is_none_or(|x| x.owner != Some(nation.id)), t))
                    .min()
                    .map(|(_, t)| t);
                if target.is_some() {
                    break;
                }
            }
        }
        if let Some(to) = target {
            out.push(SimCommand::MoveUnit {
                nation: nation.id,
                unit: unit.id,
                to,
            });
            out.push(SimCommand::Survey {
                nation: nation.id,
                unit: unit.id,
            });
        }
    }
}

/// One more mine every ten years, on the biggest known deposit on own land.
fn mine_orders(world: &SimWorld, nation: &Nation, out: &mut Vec<SimCommand>) {
    let owned = world
        .mines()
        .iter()
        .filter(|m| m.owner == nation.id)
        .count();
    let allowed = usize::from((world.year() - crate::START_YEAR) / 10) + 1;
    if owned >= allowed {
        return;
    }
    let map = world.map();
    let mut best: Option<(f64, TileId)> = None;
    for &t in world.discoveries(nation.id) {
        let Knowledge::Deposit { low, high, .. } = world.knowledge(nation.id, t) else {
            continue;
        };
        if map.tile(t).is_none_or(|tile| tile.owner != Some(nation.id))
            || world.mines().iter().any(|m| m.tile == t)
        {
            continue;
        }
        {
            let size = (low + high) / 2.0;
            if best.is_none_or(|(b, _)| size > b) {
                best = Some((size, t));
            }
        }
    }
    if let Some((_, tile)) = best {
        out.push(SimCommand::BuildMine {
            nation: nation.id,
            tile,
        });
    }
}
