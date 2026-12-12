//! The rules of one turn, run in a fixed order. Only `+ - * /`, `sqrt`,
//! `min`/`max` and comparisons, so results are the same on every platform
//! (no `powf`, `exp`, `ln`, trigonometry).

use rand::RngExt;

use crate::commons::{
    self, COLLAPSE_UPRISING_YEARS, CONTRIBUTION_PER_EMBARGO_YEAR,
    CONTRIBUTION_PER_EMISSION_AVOIDED, CONTRIBUTION_PER_EXPORT_VALUE,
    CONTRIBUTION_PER_FLOURISHING_YEAR, CONTRIBUTION_PER_TECH_SHARED, CRITICAL, EMBARGO_TRUST_COST,
    EMBARGO_YEARS, Embargo, Event, FLOOD_DAMAGE, FLOURISHING_TURNS, SHORTAGE_YEARS, Shortage,
    TIPPING_POINT, WARMING_CEILING,
};
use crate::economy::{Factory, Good, Order, RUNS_PER_TURN, Side, Trade};
use crate::map::{Resource, TileId};
use crate::nation::TAX_SHARE;
use crate::society::UnrestLevel;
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
        SimCommand::Embargo {
            nation,
            target,
            active,
        } => {
            let count = s.nations.len();
            if usize::from(nation.0) >= count || usize::from(target.0) >= count || nation == target
            {
                return;
            }
            let own = |e: &Embargo| e.by == nation && e.on == target && e.until.is_none();
            let exists = s.embargoes.iter().any(own);
            if active && !exists {
                s.embargoes.push(Embargo {
                    by: nation,
                    on: target,
                    until: None,
                });
            } else if !active {
                s.embargoes.retain(|e| !own(e));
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
    s.events.clear();
    let year = s.year;
    s.shortages.retain(|sh| sh.until > year);
    s.embargoes.retain(|e| e.until.is_none_or(|u| u > year));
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
    let yearly = s.nations.iter().map(|n| n.emissions).sum();
    s.commons.add(yearly);
    floods(s);
    crisis_rolls(s);
    standings(s);
    for unit in s.units.iter_mut() {
        unit.moved = false;
        unit.surveyed = false;
    }
}

/// Whether an embargo blocks trade between `a` and `b`, either way.
pub(crate) fn embargoed(embargoes: &[Embargo], a: NationId, b: NationId) -> bool {
    embargoes
        .iter()
        .any(|e| (e.by == a && e.on == b) || (e.by == b && e.on == a))
}

/// Each nation rolls against its flood risk; a flood destroys a share of
/// output per person, less with adaptation. Every nation rolls every turn,
/// in id order, so the random stream does not depend on the risks.
fn floods(s: &mut State) {
    let warming = s.commons.warming;
    for n in s.nations.iter_mut() {
        let roll: f64 = s.rng.random();
        if roll < commons::flood_risk(warming, n.standing.exposure) {
            let damage = FLOOD_DAMAGE * (1.0 - n.standing.adaptation);
            n.output_per_person *= 1.0 - damage;
            s.events.push(Event::Flood {
                nation: n.id,
                damage,
            });
        }
    }
}

/// Rolls for the crises of the coming turns, critical minerals then
/// nations, each in a fixed order, always consuming the same random draws.
fn crisis_rolls(s: &mut State) {
    let year = s.year;
    for resource in CRITICAL {
        let roll: f64 = s.rng.random();
        let r = resource.index();
        let total: f64 = s.mined.iter().map(|m| m[r]).sum();
        // The top producer; the lowest id wins a tie.
        let Some((top, amount)) = s.mined.iter().enumerate().map(|(i, m)| (i, m[r])).fold(
            None,
            |best: Option<(usize, f64)>, (i, v)| match best {
                Some((_, b)) if b >= v => best,
                _ => Some((i, v)),
            },
        ) else {
            continue;
        };
        if total <= 0.0 || s.shortages.iter().any(|sh| sh.resource == resource) {
            continue;
        }
        if roll < commons::shortage_risk(amount / total) {
            let shortage = Shortage {
                resource,
                supplier: s.nations[top].id,
                until: year + 1 + SHORTAGE_YEARS,
            };
            s.shortages.push(shortage);
            s.events.push(Event::ShortageStarted(shortage));
        }
    }
    // Imports by value last turn: imports[buyer][seller].
    let count = s.nations.len();
    let mut imports = vec![vec![0.0; count]; count];
    for t in &s.trades {
        imports[usize::from(t.buyer.0)][usize::from(t.seller.0)] += t.amount * t.price;
    }
    for (b, from) in imports.iter().enumerate() {
        let roll: f64 = s.rng.random();
        let total: f64 = from.iter().sum();
        let Some((top, amount)) =
            from.iter()
                .copied()
                .enumerate()
                .fold(None, |best: Option<(usize, f64)>, (i, v)| match best {
                    Some((_, x)) if x >= v => best,
                    _ => Some((i, v)),
                })
        else {
            continue;
        };
        let (buyer, seller) = (s.nations[b].id, s.nations[top].id);
        if total <= 0.0 || embargoed(&s.embargoes, buyer, seller) {
            continue;
        }
        if roll < commons::embargo_risk(amount / total, total) {
            let embargo = Embargo {
                by: seller,
                on: buyer,
                until: Some(year + 1 + EMBARGO_YEARS),
            };
            s.embargoes.push(embargo);
            s.events.push(Event::EmbargoStarted(embargo));
        }
    }
}

/// The climate tipping point, the Flourishing race, national collapse and
/// the costs of imposed embargoes.
fn standings(s: &mut State) {
    let year = s.year;
    let warming = s.commons.warming;
    if warming >= TIPPING_POINT && s.collapse_year.is_none() {
        s.collapse_year = Some(year);
        s.events.push(Event::ClimateCollapse);
    }
    for n in s.nations.iter_mut() {
        let soc = n.society;
        let st = &mut n.standing;
        if commons::meets_flourishing(
            soc.mean_coverage(),
            soc.gini(),
            soc.trust,
            soc.level,
            st.clean_share,
        ) {
            st.streak = st.streak.saturating_add(1);
            st.contribution += CONTRIBUTION_PER_FLOURISHING_YEAR;
        } else {
            st.streak = 0;
        }
        if st.streak >= FLOURISHING_TURNS
            && st.flourished.is_none()
            && !st.collapsed
            && warming < WARMING_CEILING
        {
            st.flourished = Some(year);
            s.events.push(Event::Flourished { nation: n.id });
        }
        if soc.level == UnrestLevel::Uprising {
            st.uprising_years = st.uprising_years.saturating_add(1);
            if st.uprising_years >= COLLAPSE_UPRISING_YEARS && !st.collapsed {
                st.collapsed = true;
                s.events.push(Event::Collapsed { nation: n.id });
            }
        }
        let imposed = s
            .embargoes
            .iter()
            .filter(|e| e.by == n.id && e.until.is_none())
            .count() as f64;
        st.contribution += CONTRIBUTION_PER_EMBARGO_YEAR * imposed;
        n.society.trust = (n.society.trust - EMBARGO_TRUST_COST * imposed).max(0.0);
    }
}

/// Each mine moves up to `MINE_RATE` from its deposit into its owner's stock,
/// unless a shortage has stopped it.
fn mining(s: &mut State) {
    for m in s.mined.iter_mut() {
        *m = [0.0; Resource::COUNT];
    }
    for m in &s.mines {
        let Some(d) = s.map.deposit_mut(m.tile) else {
            continue;
        };
        // A shortage stops the supplier's mines of that mineral.
        if s.shortages
            .iter()
            .any(|sh| sh.resource == d.resource && sh.supplier == m.owner)
        {
            continue;
        }
        // remaining is never NaN: it starts finite and only drops by finite amounts.
        let taken = d.remaining.clamp(0.0, MINE_RATE);
        d.remaining -= taken;
        let resource = d.resource;
        if let Some(n) = s.nations.get_mut(usize::from(m.owner.0)) {
            n.stock[Good::from(resource).index()] += taken;
        }
        if let Some(mined) = s.mined.get_mut(usize::from(m.owner.0)) {
            mined[resource.index()] += taken;
        }
    }
}

/// Fills standing orders good by good, buyers and sellers in nation order,
/// at base prices. A seller never sells more than it holds, a buyer never
/// spends more than it has, nobody trades with itself and embargoed pairs
/// don't trade.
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
                if sell.nation == buy.nation || embargoed(&s.embargoes, sell.nation, buy.nation) {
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
                s.nations[v].standing.contribution +=
                    CONTRIBUTION_PER_EXPORT_VALUE * amount * price;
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
    let deployers: Vec<[bool; TechId::COUNT]> = s
        .tech
        .iter()
        .map(|t| TechId::ALL.map(|x| t.trl(x) >= 7))
        .collect();
    let mut credit = vec![0.0; s.nations.len()];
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
            // The nations it learns from earn contribution, shared.
            let share = CONTRIBUTION_PER_TECH_SHARED / f64::from(deployed_by[focus.index()]);
            for (c, d) in credit.iter_mut().zip(&deployers) {
                if d[focus.index()] {
                    *c += share;
                }
            }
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
    for (n, c) in s.nations.iter_mut().zip(credit) {
        n.standing.contribution += c;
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
    // Green spending builds clean energy (faster with knowledge) and
    // adaptation.
    let green = n.budget.green;
    let st = &mut n.standing;
    st.clean_share = (st.clean_share
        + 0.04 * green * (1.0 + n.knowledge / 200.0) * (1.0 - st.clean_share))
        .clamp(0.0, 1.0);
    st.adaptation = (st.adaptation + 0.04 * green * (1.0 - st.adaptation)).clamp(0.0, 1.0);
    let dirty = n.population * n.output_per_person * n.carbon_intensity * 0.01;
    n.emissions = dirty * (1.0 - st.clean_share);
    st.contribution += CONTRIBUTION_PER_EMISSION_AVOIDED * dirty * st.clean_share;
}
