//! The rules of one turn, run in a fixed order. Only `+ - * /`, `sqrt`,
//! `min`/`max` and comparisons, so results are the same on every platform
//! (no `powf`, `exp`, `ln`, trigonometry).

use rand::RngExt;

use crate::economy::{Factory, Good, Order, RUNS_PER_TURN, Side, Trade};
use crate::map::TileId;
use crate::nation::TAX_SHARE;
use crate::survey::{Knowledge, MINE_RATE, Mine, SURVEY_RADIUS};
use crate::{Nation, NationId, SimCommand, State, UnitKind};

pub(crate) fn apply_command(s: &mut State, command: SimCommand) {
    match command {
        SimCommand::SetBudget { nation, budget } => {
            if let Some(n) = s.nations.iter_mut().find(|n| n.id == nation) {
                n.budget = budget.normalised();
            }
        }
        SimCommand::MoveUnit { nation, unit, to } => {
            let Some(i) = s
                .units
                .iter()
                .position(|u| u.id == unit && u.owner == nation)
            else {
                return;
            };
            let u = s.units[i];
            if u.moved {
                return;
            }
            if let Some(path) = s.map.land_path(u.at, to) {
                let steps = u.kind.moves().min(path.len());
                if steps > 0
                    && let Some(&last) = path.get(steps - 1)
                {
                    s.units[i].at = last;
                }
                s.units[i].moved = true;
            }
        }
        SimCommand::Survey { nation, unit } => {
            let Some(i) = s
                .units
                .iter()
                .position(|u| u.id == unit && u.owner == nation)
            else {
                return;
            };
            let u = s.units[i];
            if u.surveyed || u.kind != UnitKind::SurveyTeam {
                return;
            }
            s.units[i].surveyed = true;
            survey_around(s, nation, u.at);
        }
        SimCommand::BuildMine { nation, tile } => {
            let owned = s.map.tile(tile).is_some_and(|t| t.owner == Some(nation));
            let known = matches!(
                s.intel
                    .get(usize::from(nation.0))
                    .and_then(|k| k.get(tile.index())),
                Some(Knowledge::Deposit { .. })
            );
            if owned && known && tile_is_free(s, tile) {
                s.mines.push(Mine {
                    tile,
                    owner: nation,
                });
            }
        }
        SimCommand::BuildFactory { nation, tile, kind } => {
            let owned = s
                .map
                .tile(tile)
                .is_some_and(|t| t.owner == Some(nation) && t.terrain.is_land());
            let cost = kind.build_cost();
            let Some(n) = s.nations.get(usize::from(nation.0)) else {
                return;
            };
            if owned && n.treasury >= cost && tile_is_free(s, tile) {
                s.nations[usize::from(nation.0)].treasury -= cost;
                s.factories.push(Factory {
                    tile,
                    owner: nation,
                    kind,
                    last_runs: 0.0,
                });
            }
        }
        SimCommand::SetOrder {
            nation,
            good,
            side,
            amount,
        } => {
            if usize::from(nation.0) >= s.nations.len() {
                return;
            }
            let key = |o: &Order| (o.good, o.side, o.nation);
            let order = Order {
                nation,
                good,
                side,
                amount: if amount.is_finite() && amount > 0.0 {
                    amount
                } else {
                    0.0
                },
            };
            match s.orders.binary_search_by_key(&key(&order), key) {
                Ok(i) if order.amount > 0.0 => s.orders[i] = order,
                Ok(i) => {
                    s.orders.remove(i);
                }
                Err(i) if order.amount > 0.0 => s.orders.insert(i, order),
                Err(_) => {}
            }
        }
    }
}

/// No mine and no factory on the tile.
fn tile_is_free(s: &State, tile: TileId) -> bool {
    !s.mines.iter().any(|m| m.tile == tile) && !s.factories.iter().any(|f| f.tile == tile)
}

/// Surveys `centre` and the tiles within `SURVEY_RADIUS` for `nation`: each
/// deposit gets a size range around its true size (always containing it),
/// each empty tile is marked empty.
pub(crate) fn survey_around(s: &mut State, nation: NationId, centre: TileId) {
    let n = usize::from(nation.0);
    if n >= s.intel.len() {
        return;
    }
    let mut targets = vec![centre];
    if SURVEY_RADIUS >= 1 {
        targets.extend(s.map.neighbours(centre));
    }
    for tile in targets {
        let Some(t) = s.map.tile(tile) else { continue };
        if !t.terrain.is_land() {
            continue;
        }
        let first_time = s.intel[n][tile.index()] == Knowledge::Unknown;
        let knowledge = match s.map.true_deposit(tile) {
            Some(d) if d.remaining > 0.0 => {
                let under = s.rng.random_range(0.1..0.4);
                let over = s.rng.random_range(0.1..0.4);
                Knowledge::Deposit {
                    resource: d.resource,
                    low: d.remaining * (1.0 - under),
                    high: d.remaining * (1.0 + over),
                }
            }
            _ => Knowledge::Empty,
        };
        s.intel[n][tile.index()] = knowledge;
        if first_time
            && let Some(count) = s
                .map
                .landmass(tile)
                .and_then(|l| s.unknown_land[n].get_mut(usize::from(l)))
        {
            *count = count.saturating_sub(1);
        }
        if matches!(knowledge, Knowledge::Deposit { .. }) && !s.discoveries[n].contains(&tile) {
            s.discoveries[n].push(tile);
        }
    }
}

/// Every rule, in order. Nations, units and mines are always visited in the
/// order they were created.
pub(crate) fn run_turn(s: &mut State) {
    mining(s);
    for n in s.nations.iter_mut() {
        n.treasury += TAX_SHARE * n.output();
    }
    exchange(s);
    production(s);
    for nation in s.nations.iter_mut() {
        society(nation);
        research(nation);
        economy(nation, &mut s.rng);
    }
    for nation in s.nations.iter() {
        s.commons.cumulative_emissions += nation.emissions;
    }
    for unit in s.units.iter_mut() {
        unit.moved = false;
        unit.surveyed = false;
    }
}

/// Each mine moves up to `MINE_RATE` from its deposit into its owner's stock.
fn mining(s: &mut State) {
    for m in &s.mines {
        let Some(d) = s.map.deposit_mut(m.tile) else {
            continue;
        };
        // remaining is never NaN: it starts finite and only drops by finite amounts.
        let taken = d.remaining.clamp(0.0, MINE_RATE);
        d.remaining -= taken;
        let resource = d.resource;
        if let Some(n) = s.nations.get_mut(usize::from(m.owner.0)) {
            n.stock[Good::from(resource).index()] += taken;
        }
    }
}

/// Fills standing orders good by good, buyers and sellers in nation order,
/// at base prices. A seller never sells more than it holds, a buyer never
/// spends more than it has, and nobody trades with itself.
fn exchange(s: &mut State) {
    s.trades.clear();
    for good in Good::ALL {
        let price = good.base_price();
        let sells: Vec<Order> = s
            .orders
            .iter()
            .filter(|o| o.good == good && o.side == Side::Sell)
            .copied()
            .collect();
        let mut offered: Vec<f64> = sells.iter().map(|o| o.amount).collect();
        for buy in s
            .orders
            .iter()
            .filter(|o| o.good == good && o.side == Side::Buy)
        {
            let mut wanted = buy.amount;
            for (sell, left) in sells.iter().zip(offered.iter_mut()) {
                if wanted <= 0.0 {
                    break;
                }
                if sell.nation == buy.nation {
                    continue;
                }
                let (b, v) = (usize::from(buy.nation.0), usize::from(sell.nation.0));
                let affordable = s.nations[b].treasury / price;
                let held = s.nations[v].stock[good.index()];
                let amount = wanted.min(*left).min(held).min(affordable);
                if amount <= 0.0 {
                    continue;
                }
                s.nations[v].stock[good.index()] -= amount;
                s.nations[b].stock[good.index()] += amount;
                s.nations[b].treasury -= amount * price;
                s.nations[v].treasury += amount * price;
                *left -= amount;
                wanted -= amount;
                s.trades.push(Trade {
                    seller: sell.nation,
                    buyer: buy.nation,
                    good,
                    amount,
                    price,
                });
            }
        }
    }
}

/// Each factory, in build order, runs its recipe as often as its owner's
/// stock allows, up to `RUNS_PER_TURN`.
fn production(s: &mut State) {
    for f in s.factories.iter_mut() {
        let recipe = f.kind.recipe();
        let Some(n) = s.nations.get_mut(usize::from(f.owner.0)) else {
            continue;
        };
        let runs = recipe
            .inputs
            .iter()
            .map(|&(good, qty)| n.stock[good.index()] / qty)
            .fold(RUNS_PER_TURN, f64::min)
            .max(0.0);
        for &(good, qty) in recipe.inputs {
            n.stock[good.index()] = (n.stock[good.index()] - runs * qty).max(0.0);
        }
        n.stock[recipe.output.0.index()] += runs * recipe.output.1;
        f.last_runs = runs;
    }
}

/// Social spending spreads wealth and education; industry concentrates wealth.
fn society(n: &mut Nation) {
    let b = n.budget;
    n.inequality = (n.inequality + 0.006 * b.industry - 0.012 * b.social).clamp(0.15, 0.85);
    n.education = (n.education + 0.01 * b.social * (1.0 - n.education)).clamp(0.0, 1.0);
    n.population *= 1.0 + 0.004 + 0.006 * n.education;
}

/// Research turns talent into knowledge, with diminishing returns.
fn research(n: &mut Nation) {
    n.knowledge += n.budget.research * n.talent().sqrt();
    // Knowledge makes output cleaner, down to a floor.
    n.carbon_intensity = (1.0 / (1.0 + 0.01 * n.knowledge)).max(0.05);
}

/// Industry grows output; a small seeded shock each year adds variety.
fn economy(n: &mut Nation, rng: &mut rand_chacha::ChaCha8Rng) {
    let shock = rng.random_range(-0.01..0.01);
    // Telegraph lines speed up trade and coordination a little.
    let lines = n.stock[Good::TelegraphLine.index()];
    let growth = 0.004
        + 0.02 * n.budget.industry
        + 0.0002 * n.knowledge.sqrt()
        + 0.0005 * lines.sqrt()
        + shock;
    n.output_per_person = (n.output_per_person * (1.0 + growth)).max(0.01);
    n.emissions = n.population * n.output_per_person * n.carbon_intensity * 0.01;
}
