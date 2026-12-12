//! Batch runner: plays many seeded games with bot nations at full speed and
//! reports how fast it ran and how each strategy did.
//!
//!   strategy_cli --games 1000 --seed 1 --nations 4 --width 40 --height 28 --csv results.csv
//!
//! Games run in parallel on `--threads` threads (default: all cores). Each
//! game is deterministic on its own and results are gathered in game order,
//! so the output is the same whatever the thread count, apart from timings.
//! `--min-games-per-sec N` makes it exit with an error below that speed (CI).

use std::fmt::Write as _;
use std::process::ExitCode;
use std::time::Instant;

use strategy_core::bots::{self, Strategy};
use strategy_core::{
    Archetype, END_YEAR, Event, Good, Knowledge, Outcome, Resource, SimConfig, SimWorld, TechId,
    UnrestLevel,
};

struct Args {
    games: u64,
    seed: u64,
    nations: u8,
    end_year: u16,
    width: u32,
    height: u32,
    threads: usize,
    csv: Option<String>,
    min_games_per_sec: Option<f64>,
}

const USAGE: &str = "usage: strategy_cli [--games N] [--seed S] [--nations K] [--end-year Y] \
                     [--width W] [--height H] [--threads T] [--csv PATH] [--min-games-per-sec N]";

fn parse_args() -> Result<Args, String> {
    let defaults = SimConfig::default();
    let mut args = Args {
        games: 1000,
        seed: 1,
        nations: 4,
        end_year: END_YEAR,
        width: defaults.map_width,
        height: defaults.map_height,
        threads: std::thread::available_parallelism().map_or(1, |n| n.get()),
        csv: None,
        min_games_per_sec: None,
    };
    let mut it = std::env::args().skip(1);
    while let Some(flag) = it.next() {
        let mut value = || it.next().ok_or(format!("{flag} needs a value"));
        let bad = |e: std::num::ParseIntError| e.to_string();
        match flag.as_str() {
            "--games" => args.games = value()?.parse().map_err(bad)?,
            "--seed" => args.seed = value()?.parse().map_err(bad)?,
            "--nations" => args.nations = value()?.parse().map_err(bad)?,
            "--end-year" => args.end_year = value()?.parse().map_err(bad)?,
            "--width" => args.width = value()?.parse().map_err(bad)?,
            "--height" => args.height = value()?.parse().map_err(bad)?,
            "--threads" => args.threads = value()?.parse().map_err(bad)?,
            "--csv" => args.csv = Some(value()?),
            "--min-games-per-sec" => {
                args.min_games_per_sec = Some(value()?.parse().map_err(|e| format!("{e}"))?)
            }
            "-h" | "--help" => return Err(USAGE.into()),
            other => return Err(format!("unknown argument {other} (try --help)")),
        }
    }
    if args.games == 0 || args.nations == 0 || args.threads == 0 {
        return Err("--games, --nations and --threads must be at least 1".into());
    }
    Ok(args)
}

/// One nation's end state in one game.
struct NationResult {
    nation: u8,
    archetype: Archetype,
    strategy: Strategy,
    output: f64,
    inequality: f64,
    education: f64,
    knowledge: f64,
    carbon_intensity: f64,
    mined: f64,
    factories: f64,
    telegraph: f64,
    treasury: f64,
    coverage: f64,
    trust: f64,
    /// Turns spent at strikes or worse.
    unrest_turns: u64,
    clean_share: f64,
    contribution: f64,
    /// Reached Flourishing, and shared in a win.
    flourished: bool,
    won: bool,
    /// Final TRL of every technology.
    trl: [u8; TechId::COUNT],
    /// Year each technology first reached TRL 3, 6 and 9, if it did.
    reached: [[Option<u16>; 3]; TechId::COUNT],
}

/// The TRLs whose first year the runner records.
const MILESTONES: [u8; 3] = [3, 6, 9];

/// One game's results.
struct GameResult {
    seed: u64,
    turns: u64,
    emissions: f64,
    warming: f64,
    outcome: Outcome,
    floods: u64,
    shortages: u64,
    embargoes: u64,
    land_share: f64,
    regions: f64,
    deposits: f64,
    found: f64,
    mines: f64,
    depleted: f64,
    trade_value: f64,
    factory_turns: f64,
    idle_factory_turns: f64,
    nations: Vec<NationResult>,
}

fn play(args: &Args, game: u64) -> GameResult {
    let seed = args.seed.wrapping_add(game);
    let mut sim = SimWorld::new(SimConfig {
        seed,
        nations: args.nations,
        end_year: args.end_year,
        map_width: args.width,
        map_height: args.height,
    });
    // Rotate strategies across games so each meets every archetype.
    let strategies: Vec<Strategy> = (0..u64::from(args.nations))
        .map(|i| Strategy::ALL[((i + game) % Strategy::ALL.len() as u64) as usize])
        .collect();
    let (mut turns, mut trade_value, mut factory_turns, mut idle) = (0, 0.0, 0.0, 0.0);
    let mut reached = vec![[[None; 3]; TechId::COUNT]; usize::from(args.nations)];
    let mut unrest_turns = vec![0u64; usize::from(args.nations)];
    let (mut floods, mut shortages, mut embargoes) = (0, 0, 0);
    while !sim.is_over() {
        bots::play_turn(&mut sim, &strategies);
        sim.end_turn();
        turns += 1;
        for e in sim.last_events() {
            match e {
                Event::Flood { .. } => floods += 1,
                Event::ShortageStarted(_) => shortages += 1,
                Event::EmbargoStarted(_) => embargoes += 1,
                _ => {}
            }
        }
        for (n, turns) in sim.nations().iter().zip(unrest_turns.iter_mut()) {
            if n.society.level >= UnrestLevel::Strikes {
                *turns += 1;
            }
        }
        for (n, years) in sim.nations().iter().zip(reached.iter_mut()) {
            for t in TechId::ALL {
                let trl = sim.trl(n.id, t);
                for (m, &level) in MILESTONES.iter().enumerate() {
                    let year: &mut Option<u16> = &mut years[t.index()][m];
                    if year.is_none() && trl >= level {
                        *year = Some(sim.year());
                    }
                }
            }
        }
        trade_value += sim
            .last_trades()
            .iter()
            .map(|t| t.amount * t.price)
            .sum::<f64>();
        factory_turns += sim.factories().len() as f64;
        idle += sim
            .factories()
            .iter()
            .filter(|f| f.last_runs <= 0.0)
            .count() as f64;
    }

    let outcome = sim.outcome();
    let winners = match &outcome {
        Outcome::SharedWin { winners } => winners.clone(),
        _ => Vec::new(),
    };
    let map = sim.map();
    let land = map.tiles().iter().filter(|t| t.terrain.is_land()).count();
    let (mut deposits, mut found) = (0.0, 0.0);
    for t in map.tile_ids() {
        if map.true_deposit(t).is_some() {
            deposits += 1.0;
            if sim
                .nations()
                .iter()
                .any(|n| matches!(sim.knowledge(n.id, t), Knowledge::Deposit { .. }))
            {
                found += 1.0;
            }
        }
    }
    let depleted = sim
        .mines()
        .iter()
        .filter(|m| map.true_deposit(m.tile).is_some_and(|d| d.remaining <= 0.0))
        .count();
    GameResult {
        seed,
        turns,
        emissions: sim.commons().cumulative_emissions,
        warming: sim.commons().warming,
        outcome: outcome.clone(),
        floods,
        shortages,
        embargoes,
        land_share: land as f64 / map.tiles().len() as f64,
        regions: f64::from(map.region_count()),
        deposits,
        found,
        mines: sim.mines().len() as f64,
        depleted: depleted as f64,
        trade_value,
        factory_turns,
        idle_factory_turns: idle,
        nations: sim
            .nations()
            .iter()
            .zip(&strategies)
            .zip(&reached)
            .zip(&unrest_turns)
            .map(|(((n, &strategy), reached), &unrest_turns)| NationResult {
                nation: n.id.0,
                archetype: n.archetype,
                strategy,
                output: n.output_per_person,
                inequality: n.inequality,
                education: n.education,
                knowledge: n.knowledge,
                carbon_intensity: n.carbon_intensity,
                mined: Resource::ALL.iter().map(|r| n.stock[r.index()]).sum(),
                factories: sim.factories().iter().filter(|f| f.owner == n.id).count() as f64,
                telegraph: n.stock[Good::TelegraphLine.index()],
                treasury: n.treasury,
                coverage: n.society.mean_coverage(),
                trust: n.society.trust,
                unrest_turns,
                clean_share: n.standing.clean_share,
                contribution: n.standing.contribution,
                flourished: n.standing.flourished.is_some(),
                won: winners.contains(&n.id),
                trl: TechId::ALL.map(|t| sim.trl(n.id, t)),
                reached: *reached,
            })
            .collect(),
    }
}

/// Plays every game, split across threads, and returns results in game order.
fn play_all(args: &Args) -> Vec<GameResult> {
    let threads = (args.threads as u64).min(args.games).max(1);
    let per_thread = args.games.div_ceil(threads);
    std::thread::scope(|scope| {
        let handles: Vec<_> = (0..threads)
            .map(|t| {
                let (start, end) = (t * per_thread, ((t + 1) * per_thread).min(args.games));
                scope.spawn(move || (start..end).map(|g| play(args, g)).collect::<Vec<_>>())
            })
            .collect();
        handles
            .into_iter()
            .flat_map(|h| h.join().unwrap_or_default())
            .collect()
    })
}

#[derive(Default)]
struct Totals {
    nations: u64,
    output: f64,
    inequality: f64,
    knowledge: f64,
    mined: f64,
    factories: f64,
    telegraph: f64,
    coverage: f64,
    trust: f64,
    unrest_turns: f64,
    clean_share: f64,
    contribution: f64,
    flourished: f64,
    won: f64,
}

/// Per technology and milestone: nations that reached it, and the sum of
/// the years they did.
#[derive(Clone, Copy, Default)]
struct Milestone {
    count: u64,
    years: f64,
}

fn main() -> ExitCode {
    let args = match parse_args() {
        Ok(a) => a,
        Err(e) => {
            eprintln!("{e}");
            return ExitCode::FAILURE;
        }
    };

    let started = Instant::now();
    let results = play_all(&args);
    let secs = started.elapsed().as_secs_f64().max(1e-9);
    if results.len() as u64 != args.games {
        eprintln!("FAIL: a worker thread panicked");
        return ExitCode::FAILURE;
    }

    let mut csv = String::from(
        "seed,nation,archetype,strategy,output_per_person,inequality,education,knowledge,carbon_intensity,mined,factories,telegraph_lines,treasury,coverage,trust,unrest_turns,clean_share,contribution,flourished,won",
    );
    for t in TechId::ALL {
        let _ = write!(csv, ",trl_{}", format!("{t:?}").to_lowercase());
    }
    csv.push('\n');
    let mut milestones = [[Milestone::default(); 3]; TechId::COUNT];
    let mut nation_count = 0u64;
    let mut totals: Vec<Totals> = Strategy::ALL.iter().map(|_| Totals::default()).collect();
    let (mut turns, mut emissions) = (0u64, 0.0);
    let (mut warming, mut floods, mut shortages, mut embargoes) = (0.0, 0u64, 0u64, 0u64);
    let (mut wins, mut collapses, mut timeouts, mut collapse_year) = (0u64, 0u64, 0u64, 0.0);
    let (mut land, mut regions, mut deposits, mut found, mut mines, mut depleted) =
        (0.0, 0.0, 0.0, 0.0, 0.0, 0.0);
    let (mut trade_value, mut factory_turns, mut idle) = (0.0, 0.0, 0.0);
    for g in &results {
        turns += g.turns;
        emissions += g.emissions;
        warming += g.warming;
        floods += g.floods;
        shortages += g.shortages;
        embargoes += g.embargoes;
        match g.outcome {
            Outcome::SharedWin { .. } => wins += 1,
            Outcome::ClimateCollapse { year } => {
                collapses += 1;
                collapse_year += f64::from(year);
            }
            _ => timeouts += 1,
        }
        land += g.land_share;
        regions += g.regions;
        deposits += g.deposits;
        found += g.found;
        mines += g.mines;
        depleted += g.depleted;
        trade_value += g.trade_value;
        factory_turns += g.factory_turns;
        idle += g.idle_factory_turns;
        for n in &g.nations {
            nation_count += 1;
            for (sums, years) in milestones.iter_mut().zip(&n.reached) {
                for (m, year) in sums.iter_mut().zip(years) {
                    if let Some(y) = year {
                        m.count += 1;
                        m.years += f64::from(*y);
                    }
                }
            }
            let i = Strategy::ALL
                .iter()
                .position(|&s| s == n.strategy)
                .unwrap_or(0);
            let t = &mut totals[i];
            t.nations += 1;
            t.output += n.output;
            t.inequality += n.inequality;
            t.knowledge += n.knowledge;
            t.mined += n.mined;
            t.factories += n.factories;
            t.telegraph += n.telegraph;
            t.coverage += n.coverage;
            t.trust += n.trust;
            t.unrest_turns += n.unrest_turns as f64;
            t.clean_share += n.clean_share;
            t.contribution += n.contribution;
            t.flourished += f64::from(u8::from(n.flourished));
            t.won += f64::from(u8::from(n.won));
            if args.csv.is_some() {
                let _ = write!(
                    csv,
                    "{},{},{:?},{},{},{},{},{},{},{},{},{},{},{},{},{},{},{},{},{}",
                    g.seed,
                    n.nation,
                    n.archetype,
                    n.strategy.name(),
                    n.output,
                    n.inequality,
                    n.education,
                    n.knowledge,
                    n.carbon_intensity,
                    n.mined,
                    n.factories,
                    n.telegraph,
                    n.treasury,
                    n.coverage,
                    n.trust,
                    n.unrest_turns,
                    n.clean_share,
                    n.contribution,
                    n.flourished,
                    n.won
                );
                for trl in n.trl {
                    let _ = write!(csv, ",{trl}");
                }
                csv.push('\n');
            }
        }
    }

    let games = args.games as f64;
    let games_per_sec = games / secs;
    println!(
        "{} games x {} nations, {} turns in {:.3} s on {} threads",
        args.games,
        args.nations,
        turns,
        secs,
        (args.threads as u64).min(args.games)
    );
    println!(
        "{games_per_sec:.0} games/s, {:.0} turns/s",
        turns as f64 / secs
    );
    println!(
        "map per game: {:.0}% land, {:.1} regions, {:.1} deposits, {:.0}% found, {:.1} mines ({:.1} depleted)",
        100.0 * land / games,
        regions / games,
        deposits / games,
        100.0 * found / deposits.max(1.0),
        mines / games,
        depleted / games
    );
    println!(
        "economy per game: trade worth {:.0}, factories idle {:.0}% of the time",
        trade_value / games,
        100.0 * idle / factory_turns.max(1.0)
    );
    println!(
        "climate per game: {:.1} cumulative emissions, {:.2} degrees, {:.1} floods",
        emissions / games,
        warming / games,
        floods as f64 / games
    );
    println!(
        "crises per game: {:.2} mineral shortages, {:.2} embargoes",
        shortages as f64 / games,
        embargoes as f64 / games
    );
    let collapse_note = if collapses > 0 {
        format!(" (mean year {:.0})", collapse_year / collapses as f64)
    } else {
        String::new()
    };
    println!(
        "outcomes: {:.1}% shared win, {:.1}% climate collapse{collapse_note}, {:.1}% time ran out",
        100.0 * wins as f64 / games,
        100.0 * collapses as f64 / games,
        100.0 * timeouts as f64 / games
    );
    println!(
        "strategy       nations  output/person  inequality  coverage  trust  unrest yrs  clean  flourished  won  contribution  knowledge   mined  factories  telegraph"
    );
    for (s, t) in Strategy::ALL.iter().zip(&totals) {
        if t.nations == 0 {
            continue;
        }
        let k = t.nations as f64;
        println!(
            "{:<13} {:>8} {:>14.2} {:>11.3} {:>9.2} {:>6.2} {:>11.1} {:>6.2} {:>10.0}% {:>3.0}% {:>13.0} {:>10.1} {:>7.1} {:>10.1} {:>10.1}",
            s.name(),
            t.nations,
            t.output / k,
            t.inequality / k,
            t.coverage / k,
            t.trust / k,
            t.unrest_turns / k,
            t.clean_share / k,
            100.0 * t.flourished / k,
            100.0 * t.won / k,
            t.contribution / k,
            t.knowledge / k,
            t.mined / k,
            t.factories / k,
            t.telegraph / k
        );
    }

    println!("technology            real  TRL 3 (share, mean year)  TRL 6               TRL 9");
    for t in TechId::ALL {
        if TechId::STARTING.contains(&t) {
            continue;
        }
        let info = t.info();
        let mut line = format!("{:<21} {:>4}", info.name, info.real_year);
        for m in milestones[t.index()] {
            let share = 100.0 * m.count as f64 / nation_count.max(1) as f64;
            if m.count == 0 {
                let _ = write!(line, "  {share:>3.0}%  {:<12}", "-");
            } else {
                let _ = write!(line, "  {share:>3.0}%  {:<12.0}", m.years / m.count as f64);
            }
        }
        println!("{}", line.trim_end());
    }

    if let Some(path) = &args.csv {
        if let Err(e) = std::fs::write(path, &csv) {
            eprintln!("could not write {path}: {e}");
            return ExitCode::FAILURE;
        }
        println!("per-nation results written to {path}");
    }
    if let Some(min) = args.min_games_per_sec
        && games_per_sec < min
    {
        eprintln!("FAIL: {games_per_sec:.0} games/s is below the floor of {min:.0}");
        return ExitCode::FAILURE;
    }
    ExitCode::SUCCESS
}
