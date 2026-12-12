//! Batch runner: plays many seeded games with bot nations at full speed and
//! reports how fast it ran and how each strategy did.
//!
//!   strategy_cli --games 1000 --seed 1 --nations 4 --csv results.csv
//!
//! `--min-games-per-sec N` makes it exit with an error below that speed (CI).

use std::fmt::Write as _;
use std::process::ExitCode;
use std::time::Instant;

use strategy_core::bots::{self, Strategy};
use strategy_core::{END_YEAR, SimConfig, SimWorld};

struct Args {
    games: u64,
    seed: u64,
    nations: u8,
    end_year: u16,
    csv: Option<String>,
    min_games_per_sec: Option<f64>,
}

fn parse_args() -> Result<Args, String> {
    let mut args = Args {
        games: 1000,
        seed: 1,
        nations: 4,
        end_year: END_YEAR,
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
            "--csv" => args.csv = Some(value()?),
            "--min-games-per-sec" => {
                args.min_games_per_sec = Some(value()?.parse().map_err(|e| format!("{e}"))?)
            }
            "-h" | "--help" => {
                return Err("usage: strategy_cli [--games N] [--seed S] [--nations K] \
                            [--end-year Y] [--csv PATH] [--min-games-per-sec N]"
                    .into());
            }
            other => return Err(format!("unknown argument {other} (try --help)")),
        }
    }
    if args.games == 0 || args.nations == 0 {
        return Err("--games and --nations must be at least 1".into());
    }
    Ok(args)
}

#[derive(Default)]
struct Totals {
    nations: u64,
    output: f64,
    inequality: f64,
    knowledge: f64,
}

fn main() -> ExitCode {
    let args = match parse_args() {
        Ok(a) => a,
        Err(e) => {
            eprintln!("{e}");
            return ExitCode::FAILURE;
        }
    };

    let mut csv = String::from(
        "seed,nation,archetype,strategy,output_per_person,inequality,education,knowledge,carbon_intensity\n",
    );
    let mut totals: Vec<Totals> = Strategy::ALL.iter().map(|_| Totals::default()).collect();
    let mut emissions = 0.0;
    let mut turns: u64 = 0;

    let started = Instant::now();
    for game in 0..args.games {
        let seed = args.seed.wrapping_add(game);
        let mut sim = SimWorld::new(SimConfig {
            seed,
            nations: args.nations,
            end_year: args.end_year,
        });
        // Rotate strategies across games so each meets every archetype.
        let strategies: Vec<Strategy> = (0..u64::from(args.nations))
            .map(|i| Strategy::ALL[((i + game) % Strategy::ALL.len() as u64) as usize])
            .collect();
        while !sim.is_over() {
            bots::play_turn(&mut sim, &strategies);
            sim.end_turn();
            turns += 1;
        }
        emissions += sim.commons().cumulative_emissions;
        for (n, s) in sim.nations().iter().zip(&strategies) {
            let i = Strategy::ALL.iter().position(|x| x == s).unwrap_or(0);
            let t = &mut totals[i];
            t.nations += 1;
            t.output += n.output_per_person;
            t.inequality += n.inequality;
            t.knowledge += n.knowledge;
            if args.csv.is_some() {
                let _ = writeln!(
                    csv,
                    "{seed},{},{:?},{},{},{},{},{},{}",
                    n.id.0,
                    n.archetype,
                    s.name(),
                    n.output_per_person,
                    n.inequality,
                    n.education,
                    n.knowledge,
                    n.carbon_intensity
                );
            }
        }
    }
    let secs = started.elapsed().as_secs_f64().max(1e-9);
    let games_per_sec = args.games as f64 / secs;

    println!(
        "{} games x {} nations, {} turns in {:.3} s",
        args.games, args.nations, turns, secs
    );
    println!(
        "{games_per_sec:.0} games/s, {:.0} turns/s",
        turns as f64 / secs
    );
    println!(
        "mean cumulative emissions per game: {:.1}",
        emissions / args.games as f64
    );
    println!("strategy       nations  output/person  inequality  knowledge");
    for (s, t) in Strategy::ALL.iter().zip(&totals) {
        if t.nations == 0 {
            continue;
        }
        let k = t.nations as f64;
        println!(
            "{:<13} {:>8} {:>14.2} {:>11.3} {:>10.1}",
            s.name(),
            t.nations,
            t.output / k,
            t.inequality / k,
            t.knowledge / k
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
