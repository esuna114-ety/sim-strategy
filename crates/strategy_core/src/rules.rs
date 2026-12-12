//! The rules of one turn, run in a fixed order. Only `+ - * /`, `sqrt`,
//! `min`/`max` and comparisons, so results are the same on every platform
//! (no `powf`, `exp`, `ln`, trigonometry).

use rand::RngExt;

use crate::economy::{Factory, Good, Order, RUNS_PER_TURN, Side, Trade};
use crate::map::TileId;
use crate::nation::TAX_SHARE;
use crate::survey::{Knowledge, MINE_RATE, Mine, SURVEY_RADIUS};
use crate::tech::{
    DEPLOYMENT_OUTPUT, FIRST_FACTORY_TRL, PILOT_TURNS_PER_LEVEL, RESEARCH_SPEED, SPILLOVER, TechId,
};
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
            let allowed = s
                .tech
                .get(usize::from(nation.0))
                .is_some_and(|t| t.allows(kind));
            if owned && allowed && n.treasury >= cost && tile_is_free(s, tile) {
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
        SimCommand::SetResearch { nation, tech } => {
            if let Some(t) = s.tech.get_mut(usize::from(nation.0))
                && tech.is_none_or(|tech| t.can_research(tech))
            {
                t.focus = tech;
            }
        }
        SimCommand::BuildPilot { nation, tech } => {
            let n = usize::from(nation.0);
            let (Some(t), Some(nat)) = (s.tech.get_mut(n), s.nations.get_mut(n)) else {
                return;
            };
            let cost = tech.info().pilot_cost;
            let p = &mut t.techs[tech.index()];
            if p.trl == 3 && !p.pilot && nat.treasury >= cost {
                nat.treasury -= cost;
                p.pilot = true;
                p.progress = 0.0;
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
        // Trust raises compliance: full taxes at trust 0.5.
        n.treasury += TAX_SHARE * n.output() * (0.75 + 0.5 * n.society.trust);
    }
    exchange(s);
    pilots(s);
    production(s);
    for nation in s.nations.iter_mut() {
        society(nation);
        research(nation);
        economy(nation, &mut s.rng);
    }
    lab_research(s);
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
/// stock allows, up to `RUNS_PER_TURN`. Inputs shrink with the learning
/// curve of the factory's technology; deployed improvements raise output.
/// Output counts towards the TRL 7 to 9 of every technology making that good
/// from TRL 6 on.
fn production(s: &mut State) {
    for f in s.factories.iter_mut() {
        let recipe = f.kind.recipe();
        let o = usize::from(f.owner.0);
        let (Some(n), Some(tech)) = (s.nations.get_mut(o), s.tech.get_mut(o)) else {
            continue;
        };
        let factor = tech.get(f.kind.tech()).learning_factor();
        let bonus = tech.output_bonus(f.kind);
        let runs = recipe
            .inputs
            .iter()
            .map(|&(good, qty)| n.stock[good.index()] / (qty * factor))
            .fold(RUNS_PER_TURN * n.society.level.work_factor(), f64::min)
            .max(0.0);
        for &(good, qty) in recipe.inputs {
            n.stock[good.index()] = (n.stock[good.index()] - runs * qty * factor).max(0.0);
        }
        let (good, per_run) = recipe.output;
        let made = runs * per_run * bonus;
        n.stock[good.index()] += made;
        f.last_runs = runs;
        for t in TechId::ALL {
            let p = &mut tech.techs[t.index()];
            if t.info().product == good && p.trl >= FIRST_FACTORY_TRL {
                p.produced += made;
                while p.trl >= FIRST_FACTORY_TRL
                    && p.trl < 9
                    && p.produced >= DEPLOYMENT_OUTPUT[usize::from(p.trl - FIRST_FACTORY_TRL)]
                {
                    p.trl += 1;
                }
            }
        }
    }
}

/// Each pilot plant, in technology order, runs if its inputs are in stock:
/// it uses them up and moves one turn closer to the next TRL. At TRL 6 the
/// pilot has done its job and closes.
fn pilots(s: &mut State) {
    for (n, tech) in s.nations.iter_mut().zip(s.tech.iter_mut()) {
        for t in TechId::ALL {
            let p = &mut tech.techs[t.index()];
            if !p.pilot {
                continue;
            }
            let inputs = t.info().pilot_inputs;
            if inputs.iter().any(|&(g, q)| n.stock[g.index()] < q) {
                continue;
            }
            for &(g, q) in inputs {
                n.stock[g.index()] -= q;
            }
            p.progress += 1.0;
            if p.progress >= PILOT_TURNS_PER_LEVEL {
                p.progress = 0.0;
                p.trl += 1;
                if p.trl >= FIRST_FACTORY_TRL {
                    p.pilot = false;
                }
            }
        }
    }
}

/// Lab research: each nation's research points (`RESEARCH_SPEED` times the
/// research budget times the square root of its talent) go to its focus, faster when another nation
/// has already deployed that technology. A third of the lab cost per TRL;
/// at TRL 3 the focus is cleared.
fn lab_research(s: &mut State) {
    // Who has deployed what, as it stood before anyone's research this turn.
    let mut deployed_by = [0u32; TechId::COUNT];
    for tech in &s.tech {
        for t in TechId::ALL {
            if tech.trl(t) >= 7 {
                deployed_by[t.index()] += 1;
            }
        }
    }
    for (n, tech) in s.nations.iter().zip(s.tech.iter_mut()) {
        let Some(focus) = tech.focus else { continue };
        if !tech.can_research(focus) {
            tech.focus = None;
            continue;
        }
        let mut points = RESEARCH_SPEED
            * n.budget.research
            * n.talent().max(0.0).sqrt()
            * n.society.level.research_factor();
        // Others have deployed it (it cannot be deployed here: TRL < 3).
        if deployed_by[focus.index()] > 0 {
            points *= SPILLOVER;
        }
        let step = focus.info().lab_cost / 3.0;
        let p = &mut tech.techs[focus.index()];
        p.progress += points;
        while p.trl < 3 && p.progress >= step {
            p.progress -= step;
            p.trl += 1;
        }
        if p.trl >= 3 {
            p.progress = 0.0;
            tech.focus = None;
        }
    }
}

/// Society, in order: the budget moves the income bands, coverage follows
/// income and public services, education drifts towards coverage (only
/// people with their needs met can study), population grows faster when
/// needs are met and slower with education, then trust and unrest update.
fn society(n: &mut Nation) {
    let b = n.budget;
    let soc = &mut n.society;
    soc.redistribute(b);
    soc.update_coverage(n.output_per_person, b);
    let coverage = soc.mean_coverage();
    n.inequality = soc.gini();
    n.education = (n.education + 0.02 * b.social * (coverage - n.education).max(0.0)
        - 0.01 * (n.education - coverage).max(0.0))
    .clamp(0.0, 1.0);
    n.population *= 1.0 + 0.002 + 0.008 * coverage - 0.004 * n.education;
    soc.update_mood();
}

/// Research turns talent into knowledge, with diminishing returns; unrest
/// disrupts it.
fn research(n: &mut Nation) {
    n.knowledge +=
        n.budget.research * n.talent().max(0.0).sqrt() * n.society.level.research_factor();
    // Knowledge makes output cleaner, down to a floor.
    n.carbon_intensity = (1.0 / (1.0 + 0.01 * n.knowledge)).max(0.05);
}

/// Industry grows output; a small seeded shock each year adds variety;
/// unrest holds it back.
fn economy(n: &mut Nation, rng: &mut rand_chacha::ChaCha8Rng) {
    let shock = rng.random_range(-0.01..0.01);
    // Infrastructure (telegraph lines, steel, batteries, telephones,
    // radios) speeds up trade and coordination a little.
    let infrastructure: f64 = Good::ALL
        .iter()
        .map(|g| n.stock[g.index()] * g.infrastructure_weight())
        .sum();
    let growth = 0.004
        // Industry grows output as far as domestic demand allows: wealth
        // held at the top is saved rather than spent.
        + 0.02 * n.budget.industry * (1.0 - n.inequality)
        + 0.0004 * n.knowledge.sqrt()
        + 0.0005 * infrastructure.sqrt()
        + shock
        - n.society.level.growth_penalty();
    n.output_per_person = (n.output_per_person * (1.0 + growth)).max(0.01);
    n.emissions = n.population * n.output_per_person * n.carbon_intensity * 0.01;
}
