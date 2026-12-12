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
use strategy_core::{Archetype, END_YEAR, Good, Knowledge, Resource, SimConfig, SimWorld};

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
}

/// One game's results.
struct GameResult {
    seed: u64,
    turns: u64,
    emissions: f64,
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
    while !sim.is_over() {
        bots::play_turn(&mut sim, &strategies);
        sim.end_turn();
        turns += 1;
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
            .map(|(n, &strategy)| NationResult {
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
        "seed,nation,archetype,strategy,output_per_person,inequality,education,knowledge,carbon_intensity,mined,factories,telegraph_lines,treasury\n",
    );
    let mut totals: Vec<Totals> = Strategy::ALL.iter().map(|_| Totals::default()).collect();
    let (mut turns, mut emissions) = (0u64, 0.0);
    let (mut land, mut regions, mut deposits, mut found, mut mines, mut depleted) =
        (0.0, 0.0, 0.0, 0.0, 0.0, 0.0);
    let (mut trade_value, mut factory_turns, mut idle) = (0.0, 0.0, 0.0);
    for g in &results {
        turns += g.turns;
        emissions += g.emissions;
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
            if args.csv.is_some() {
                let _ = writeln!(
                    csv,
                    "{},{},{:?},{},{},{},{},{},{},{},{},{},{}",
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
                    n.treasury
                );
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
        "mean cumulative emissions per game: {:.1}",
        emissions / games
    );
    println!(
        "strategy       nations  output/person  inequality  knowledge   mined  factories  telegraph"
    );
    for (s, t) in Strategy::ALL.iter().zip(&totals) {
        if t.nations == 0 {
            continue;
        }
        let k = t.nations as f64;
        println!(
            "{:<13} {:>8} {:>14.2} {:>11.3} {:>10.1} {:>7.1} {:>10.1} {:>10.1}",
            s.name(),
            t.nations,
            t.output / k,
            t.inequality / k,
            t.knowledge / k,
            t.mined / k,
            t.factories / k,
            t.telegraph / k
        );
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
