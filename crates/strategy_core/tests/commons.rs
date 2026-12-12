use strategy_core::bots::{self, Strategy};
use strategy_core::commons::{
    COLLAPSE_UPRISING_YEARS, EMISSIONS_PER_DEGREE, FLOOD_DAMAGE, FLOURISHING_TURNS, TIPPING_POINT,
};
use strategy_core::society::{BANDS, CONCENTRATED};
use strategy_core::{
    Budget, Event, Good, NationId, Outcome, Side, SimCommand, SimConfig, SimWorld,
};

const A: NationId = NationId(0);
const B: NationId = NationId(1);
const C: NationId = NationId(2);

fn world(seed: u64, end_year: u16) -> SimWorld {
    SimWorld::new(SimConfig {
        seed,
        nations: 3,
        end_year,
        ..SimConfig::default()
    })
}

fn budget(
    sim: &mut SimWorld,
    nation: NationId,
    research: f64,
    social: f64,
    industry: f64,
    green: f64,
) {
    sim.push_command(SimCommand::SetBudget {
        nation,
        budget: Budget {
            research,
            social,
            industry,
            green,
        },
    });
}

fn nation(sim: &SimWorld, n: NationId) -> &strategy_core::Nation {
    &sim.nations()[usize::from(n.0)]
}

#[test]
fn every_nation_starts_with_some_exposure_and_no_clean_energy() {
    let sim = world(1, 2100);
    for n in sim.nations() {
        let st = n.standing;
        assert!(st.exposure > 0.0 && st.exposure <= 1.0, "{}", st.exposure);
        assert_eq!(st.clean_share, 0.0);
        assert_eq!(st.flourished, None);
    }
    assert_eq!(sim.outcome(), Outcome::Ongoing);
}

#[test]
fn green_spending_builds_clean_energy_and_cuts_emissions() {
    let run = |green: f64| {
        let mut sim = world(2, 2100);
        budget(&mut sim, A, 0.3, 0.3, 0.3, green);
        for _ in 0..40 {
            sim.end_turn();
        }
        *nation(&sim, A)
    };
    let (none, some) = (run(0.0), run(0.5));
    assert_eq!(none.standing.clean_share, 0.0);
    assert!(
        some.standing.clean_share > 0.3,
        "{}",
        some.standing.clean_share
    );
    assert!(some.standing.adaptation > 0.3);
    assert!(some.emissions < none.emissions);
    assert!(some.standing.contribution > none.standing.contribution);
}

#[test]
fn world_emissions_warm_the_climate_and_the_tipping_point_ends_the_game() {
    let mut sim = world(3, 2100);
    sim.end_turn();
    let c = *sim.commons();
    let total: f64 = sim.nations().iter().map(|n| n.emissions).sum();
    assert!((c.yearly_emissions - total).abs() < 1e-9);
    assert!((c.warming - c.cumulative_emissions / EMISSIONS_PER_DEGREE).abs() < 1e-12);

    sim.scenario_set_emissions(TIPPING_POINT * EMISSIONS_PER_DEGREE - 1e-6);
    sim.end_turn();
    let year = sim.year() - 1;
    assert!(sim.is_over());
    assert_eq!(sim.outcome(), Outcome::ClimateCollapse { year });
    assert!(sim.last_events().contains(&Event::ClimateCollapse));
    // Nothing moves after the end.
    sim.end_turn();
    assert_eq!(sim.year(), year + 1);
}

#[test]
fn floods_hit_exposed_nations_as_it_warms_and_adaptation_softens_them() {
    let floods = |adaptation: f64| {
        let mut sim = world(4, 2100);
        sim.scenario_set_emissions(2.5 * EMISSIONS_PER_DEGREE);
        sim.scenario_set_standing(B, 0.0, 0.0, 0.0);
        // No green spending, so adaptation stays where the test puts it.
        budget(&mut sim, A, 0.3, 0.3, 0.4, 0.0);
        let mut damage = Vec::new();
        for _ in 0..30 {
            sim.scenario_set_standing(A, 0.0, adaptation, 1.0);
            sim.end_turn();
            sim.scenario_set_emissions(2.5 * EMISSIONS_PER_DEGREE);
            for e in sim.last_events() {
                if let Event::Flood { nation, damage: d } = *e {
                    assert_ne!(nation, B, "an unexposed nation never floods");
                    if nation == A {
                        damage.push(d);
                    }
                }
            }
        }
        damage
    };
    let raw = floods(0.0);
    assert!(raw.len() >= 3, "{}", raw.len());
    assert!(raw.iter().all(|&d| (d - FLOOD_DAMAGE).abs() < 1e-12));
    let defended = floods(1.0);
    assert!(defended.iter().all(|&d| d == 0.0));
}

#[test]
fn an_embargo_blocks_trade_both_ways_costs_its_author_and_can_be_lifted() {
    let mut sim = world(5, 2100);
    for n in [A, B, C] {
        sim.scenario_set_treasury(n, 100.0);
    }
    let orders = |sim: &mut SimWorld| {
        sim.scenario_set_stock(B, Good::Coal, 10.0);
        sim.scenario_set_stock(A, Good::Iron, 10.0);
        for (nation, good, side) in [
            (B, Good::Coal, Side::Sell),
            (A, Good::Coal, Side::Buy),
            (A, Good::Iron, Side::Sell),
            (B, Good::Iron, Side::Buy),
        ] {
            sim.push_command(SimCommand::SetOrder {
                nation,
                good,
                side,
                amount: 1.0,
            });
        }
    };
    sim.push_command(SimCommand::Embargo {
        nation: A,
        target: B,
        active: true,
    });
    orders(&mut sim);
    let trust = nation(&sim, A).society.trust;
    sim.end_turn();
    assert!(sim.embargoed(A, B) && sim.embargoed(B, A));
    assert!(!sim.embargoed(A, C));
    assert!(sim.last_trades().is_empty(), "{:?}", sim.last_trades());
    assert!(nation(&sim, A).standing.contribution < 0.0);
    assert!(nation(&sim, A).society.trust < trust + 0.05);

    // B cannot lift A's embargo; A can.
    sim.push_command(SimCommand::Embargo {
        nation: B,
        target: A,
        active: false,
    });
    sim.end_turn();
    assert!(sim.embargoed(A, B));
    sim.push_command(SimCommand::Embargo {
        nation: A,
        target: B,
        active: false,
    });
    orders(&mut sim);
    sim.end_turn();
    assert!(!sim.embargoed(A, B));
    assert_eq!(sim.last_trades().len(), 2);
    // Exports earn contribution.
    assert!(nation(&sim, B).standing.contribution > 0.0);
}

#[test]
fn a_fair_clean_calm_nation_flourishes_and_shares_the_win() {
    let mut sim = world(6, 1890);
    budget(&mut sim, A, 0.1, 0.6, 0.1, 0.2);
    let mut flourished_year = None;
    while !sim.is_over() {
        sim.scenario_set_society(A, [0.2; BANDS], 5.0);
        sim.scenario_set_standing(A, 1.0, 1.0, 0.0);
        sim.end_turn();
        if sim.last_events().contains(&Event::Flourished { nation: A }) {
            flourished_year = Some(sim.year() - 1);
        }
    }
    let st = nation(&sim, A).standing;
    assert_eq!(st.flourished, flourished_year);
    assert!(st.flourished.is_some());
    assert!(st.streak >= FLOURISHING_TURNS);
    assert!(sim.commons().warming < 2.0);
    assert_eq!(sim.outcome(), Outcome::SharedWin { winners: vec![A] });
}

#[test]
fn a_nation_too_long_in_uprising_collapses_and_cannot_win() {
    let mut sim = world(7, 1950);
    budget(&mut sim, A, 0.0, 0.0, 1.0, 0.0);
    let mut collapsed = false;
    for _ in 0..80 {
        sim.scenario_set_society(A, CONCENTRATED, 0.5);
        sim.end_turn();
        collapsed |= sim.last_events().contains(&Event::Collapsed { nation: A });
    }
    let st = nation(&sim, A).standing;
    assert!(collapsed);
    assert!(st.collapsed && st.uprising_years >= COLLAPSE_UPRISING_YEARS);
}

#[test]
fn bot_games_meet_shortages_that_stop_the_supplier_and_embargoes_that_expire() {
    let (mut shortages, mut embargoes) = (0, 0);
    for seed in 0..6 {
        let mut sim = SimWorld::new(SimConfig {
            seed,
            nations: 4,
            ..SimConfig::default()
        });
        while !sim.is_over() {
            bots::play_turn(&mut sim, &Strategy::ALL);
            sim.end_turn();
            for e in sim.last_events() {
                match e {
                    Event::ShortageStarted(_) => shortages += 1,
                    Event::EmbargoStarted(e) => {
                        embargoes += 1;
                        assert!(e.until.is_some(), "crisis embargoes end");
                    }
                    _ => {}
                }
            }
            // While a shortage holds, its supplier mines none of it.
            for sh in sim.shortages() {
                if sh.until > sim.year() {
                    let mined = sim.mined_last_turn(sh.supplier)[sh.resource.index()];
                    let started_now = sim
                        .last_events()
                        .iter()
                        .any(|e| matches!(e, Event::ShortageStarted(x) if x == sh));
                    assert!(started_now || mined == 0.0, "{sh:?} mined {mined}");
                }
            }
            for e in sim.embargoes() {
                assert!(e.until.is_none_or(|u| u > sim.year() - 1));
            }
        }
        assert!(!matches!(sim.outcome(), Outcome::Ongoing));
    }
    assert!(shortages > 0 && embargoes > 0, "{shortages} {embargoes}");
}
