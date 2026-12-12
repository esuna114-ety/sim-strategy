//! Simple AI players for balance runs (and later, the game's AI nations).
//! A bot only looks at the state and pushes commands, like a human player.

use serde::{Deserialize, Serialize};

use crate::{
    Budget, FactoryKind, Good, Knowledge, Nation, NationId, Side, SimCommand, SimWorld, TechId,
    TileId, UnitKind, UnrestLevel,
};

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

    /// Years between new factories.
    fn factory_interval(self) -> u16 {
        match self {
            Self::Industrial => 6,
            Self::Balanced => 10,
            Self::TechRush | Self::SocialFirst => 14,
        }
    }

    pub fn name(self) -> &'static str {
        match self {
            Self::Balanced => "balanced",
            Self::TechRush => "tech-rush",
            Self::SocialFirst => "social-first",
            Self::Industrial => "industrial",
        }
    }

    /// This turn's budget for a nation: its style, unless riots force
    /// concessions, with more green spending as the world warms.
    pub fn budget(self, nation: &Nation, warming: f64) -> Budget {
        let b = |research, social, industry, green| Budget {
            research,
            social,
            industry,
            green,
        };
        // Every government gives ground once riots break out.
        let mut budget = if nation.society.level >= UnrestLevel::Riots {
            b(0.2, 0.55, 0.15, 0.1)
        } else {
            match self {
                // Leans social when inequality runs high.
                Self::Balanced if nation.inequality > 0.35 => b(0.25, 0.4, 0.2, 0.15),
                Self::Balanced => b(0.25, 0.3, 0.3, 0.15),
                Self::TechRush => b(0.55, 0.15, 0.2, 0.1),
                Self::SocialFirst => b(0.2, 0.5, 0.15, 0.15),
                Self::Industrial => b(0.1, 0.1, 0.75, 0.05),
            }
        };
        // Past one degree, the climate climbs the agenda (half as much for
        // the industrial style).
        let alarm = (warming - 1.0).clamp(0.0, 1.0);
        let weight = if self == Self::Industrial { 0.15 } else { 0.3 };
        budget.green += weight * alarm;
        budget.normalised()
    }
}

/// Each nation's bot pushes its commands for the coming turn: its budget,
/// where its survey teams go, and which deposits to mine.
pub fn play_turn(world: &mut SimWorld, strategies: &[Strategy]) {
    play_turn_except(world, strategies, None);
}

/// Like [`play_turn`], but the `human` nation's bot stays silent: a person
/// plays it.
pub fn play_turn_except(world: &mut SimWorld, strategies: &[Strategy], human: Option<NationId>) {
    let mut commands = Vec::new();
    for (nation, strategy) in world.nations().iter().zip(strategies) {
        if Some(nation.id) == human {
            continue;
        }
        commands.push(SimCommand::SetBudget {
            nation: nation.id,
            budget: strategy.budget(nation, world.commons().warming),
        });
        survey_orders(world, nation, &mut commands);
        mine_orders(world, nation, &mut commands);
        research_orders(world, nation, &mut commands);
        factory_orders(world, nation, *strategy, &mut commands);
        trade_orders(world, nation, &mut commands);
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

/// One more mine every five years, on own land, favouring big deposits of
/// resources its factories need and it holds little of.
fn mine_orders(world: &SimWorld, nation: &Nation, out: &mut Vec<SimCommand>) {
    let owned = world
        .mines()
        .iter()
        .filter(|m| m.owner == nation.id)
        .count();
    let allowed = usize::from((world.year() - crate::START_YEAR) / 5) + 1;
    if owned >= allowed {
        return;
    }
    let map = world.map();
    let need = input_needs(world, nation);
    let mut best: Option<(f64, TileId)> = None;
    for &t in world.discoveries(nation.id) {
        let Knowledge::Deposit {
            resource,
            low,
            high,
        } = world.knowledge(nation.id, t)
        else {
            continue;
        };
        if map.tile(t).is_none_or(|tile| tile.owner != Some(nation.id))
            || world.mines().iter().any(|m| m.tile == t)
        {
            continue;
        }
        // Big deposits of what its factories need and it holds little of
        // come first.
        let good = Good::from(resource).index();
        let score = (low + high) / 2.0 * (1.0 + need[good]) / (1.0 + nation.stock[good]);
        if best.is_none_or(|(b, _)| score > b) {
            best = Some((score, t));
        }
    }
    if let Some((_, tile)) = best {
        out.push(SimCommand::BuildMine {
            nation: nation.id,
            tile,
        });
    }
}

/// Keeps lab research on the technology closest to TRL 3 (least research
/// left, tech order breaks ties), and builds a pilot plant for a technology
/// waiting at TRL 3 once the treasury can spare it.
fn research_orders(world: &SimWorld, nation: &Nation, out: &mut Vec<SimCommand>) {
    let Some(tech) = world.tech(nation.id) else {
        return;
    };
    let left = |t: TechId| {
        let p = tech.get(t);
        t.info().lab_cost * (3.0 - f64::from(p.trl)) / 3.0 - p.progress
    };
    let focus = TechId::ALL
        .into_iter()
        .filter(|&t| tech.can_research(t))
        .min_by(|&a, &b| left(a).total_cmp(&left(b)).then(a.cmp(&b)));
    if focus != tech.focus {
        out.push(SimCommand::SetResearch {
            nation: nation.id,
            tech: focus,
        });
    }
    if let Some(t) = TechId::ALL.into_iter().find(|&t| {
        let p = tech.get(t);
        p.trl == 3 && !p.pilot && nation.treasury >= t.info().pilot_cost + 10.0
    }) {
        out.push(SimCommand::BuildPilot {
            nation: nation.id,
            tech: t,
        });
    }
}

/// Builds its production chains step by step: the unlocked kind it has
/// fewest of next (chain order breaks ties), skipping kinds that already sit
/// idle, on the free owned tile nearest the capital.
fn factory_orders(
    world: &SimWorld,
    nation: &Nation,
    strategy: Strategy,
    out: &mut Vec<SimCommand>,
) {
    let owned: Vec<_> = world
        .factories()
        .iter()
        .filter(|f| f.owner == nation.id)
        .collect();
    let allowed = usize::from((world.year() - crate::START_YEAR) / strategy.factory_interval()) + 1;
    if owned.len() >= allowed {
        return;
    }
    let Some(tech) = world.tech(nation.id) else {
        return;
    };
    let Some(kind) = FactoryKind::ALL
        .iter()
        .filter(|k| tech.allows(**k))
        // No more of a kind that already sits idle for want of inputs.
        .filter(|k| !owned.iter().any(|f| f.kind == **k && f.last_runs < 0.5))
        .min_by_key(|k| owned.iter().filter(|f| f.kind == **k).count())
        .copied()
    else {
        return;
    };
    if nation.treasury < kind.build_cost() + 10.0 {
        return;
    }
    let map = world.map();
    let busy = |t: TileId| {
        world.mines().iter().any(|m| m.tile == t) || world.factories().iter().any(|f| f.tile == t)
    };
    let tile = map
        .tile_ids()
        .filter(|&t| map.tile(t).is_some_and(|x| x.owner == Some(nation.id)) && !busy(t))
        .min_by_key(|&t| (map.distance(t, nation.capital), t));
    if let Some(tile) = tile {
        out.push(SimCommand::BuildFactory {
            nation: nation.id,
            tile,
            kind,
        });
    }
}

/// The survey orders a bot would give `nation`'s survey teams this turn:
/// an assistant for human players.
pub fn assist_survey(world: &SimWorld, nation: NationId) -> Vec<SimCommand> {
    let mut out = Vec::new();
    if let Some(n) = world.nations().iter().find(|n| n.id == nation) {
        survey_orders(world, n, &mut out);
    }
    out
}

/// The trade orders a bot would place for `nation` this turn: an assistant
/// for human players who leave the exchange to their ministry.
pub fn assist_trade(world: &SimWorld, nation: NationId) -> Vec<SimCommand> {
    let mut out = Vec::new();
    if let Some(n) = world.nations().iter().find(|n| n.id == nation) {
        trade_orders(world, n, &mut out);
    }
    out
}

/// Buys what its factories and pilot plants lack and sells the surplus of
/// everything but final goods.
fn trade_orders(world: &SimWorld, nation: &Nation, out: &mut Vec<SimCommand>) {
    let need = input_needs(world, nation);
    for good in Good::ALL {
        if good.is_final() {
            continue;
        }
        let (n, stock) = (need[good.index()], nation.stock[good.index()]);
        let buy = if stock < 2.0 * n { n } else { 0.0 };
        // Surplus beyond three turns of need goes on sale, intermediate
        // goods included (others' pilot plants and factories need them).
        let sell = (stock - 3.0 * n).max(0.0);
        for (side, amount) in [(Side::Buy, buy), (Side::Sell, sell)] {
            let current = world
                .orders()
                .iter()
                .find(|o| o.nation == nation.id && o.good == good && o.side == side)
                .map_or(0.0, |o| o.amount);
            if current != amount {
                out.push(SimCommand::SetOrder {
                    nation: nation.id,
                    good,
                    side,
                    amount,
                });
            }
        }
    }
}

/// What one turn of its factories and pilot plants consumes, per good.
fn input_needs(world: &SimWorld, nation: &Nation) -> [f64; Good::COUNT] {
    let mut need = [0.0; Good::COUNT];
    for f in world.factories().iter().filter(|f| f.owner == nation.id) {
        for &(good, qty) in f.kind.recipe().inputs {
            need[good.index()] += qty;
        }
    }
    if let Some(tech) = world.tech(nation.id) {
        for t in TechId::ALL.into_iter().filter(|&t| tech.get(t).pilot) {
            for &(good, qty) in t.info().pilot_inputs {
                need[good.index()] += qty;
            }
        }
    }
    need
}
