use strategy_core::bots::{self, Strategy};
use strategy_core::{Budget, END_YEAR, NationId, START_YEAR, SimCommand, SimConfig, SimWorld};

fn world(seed: u64) -> SimWorld {
    SimWorld::new(SimConfig {
        seed,
        ..SimConfig::default()
    })
}

fn tech_heavy() -> Budget {
    Budget {
        research: 3.0,
        social: 1.0,
        industry: 0.0,
        green: 0.0,
    }
}

#[test]
fn a_game_runs_from_1850_to_2100_and_then_stops() {
    let mut sim = world(1);
    assert_eq!(sim.year(), START_YEAR);
    let mut turns = 0;
    while !sim.is_over() {
        sim.end_turn();
        turns += 1;
    }
    assert_eq!(sim.year(), END_YEAR);
    assert_eq!(turns, usize::from(END_YEAR - START_YEAR));
    let before = sim.state_hash();
    sim.end_turn();
    assert_eq!(sim.year(), END_YEAR);
    assert_eq!(sim.state_hash(), before, "a finished game must not change");
}

#[test]
fn a_command_takes_effect_on_the_next_turn_only() {
    let mut sim = world(2);
    sim.push_command(SimCommand::SetBudget {
        nation: NationId(1),
        budget: tech_heavy(),
    });
    assert_eq!(
        sim.nations()[1].budget,
        Budget::EVEN,
        "not applied before the turn"
    );
    sim.end_turn();
    let b = sim.nations()[1].budget;
    assert!((b.research - 0.75).abs() < 1e-12 && (b.social - 0.25).abs() < 1e-12);
    assert_eq!(b.industry, 0.0);
    assert_eq!(
        sim.nations()[0].budget,
        Budget::EVEN,
        "other nations untouched"
    );
}

#[test]
fn bad_budgets_are_made_safe_and_unknown_nations_ignored() {
    let mut sim = world(3);
    sim.push_command(SimCommand::SetBudget {
        nation: NationId(0),
        budget: Budget {
            research: f64::NAN,
            social: -4.0,
            industry: f64::INFINITY,
            green: 0.0,
        },
    });
    sim.push_command(SimCommand::SetBudget {
        nation: NationId(200),
        budget: tech_heavy(),
    });
    sim.run_to_end();
    assert_eq!(sim.nations()[0].budget, Budget::EVEN);
    for n in sim.nations() {
        for v in [
            n.population,
            n.output_per_person,
            n.inequality,
            n.knowledge,
            n.emissions,
        ] {
            assert!(v.is_finite(), "{n:?}");
        }
    }
}

#[test]
fn research_spending_builds_knowledge_and_cleans_output() {
    let run = |research| {
        let mut sim = world(4);
        while !sim.is_over() {
            sim.push_command(SimCommand::SetBudget {
                nation: NationId(0),
                budget: Budget {
                    research,
                    social: 0.3,
                    industry: 0.3,
                    green: 0.0,
                },
            });
            sim.end_turn();
        }
        sim.nations()[0]
    };
    let (low, high) = (run(0.1), run(0.9));
    assert!(high.knowledge > low.knowledge);
    assert!(high.carbon_intensity < low.carbon_intensity);
}

#[test]
fn social_spending_lowers_inequality() {
    let mut sim = world(5);
    let start = sim.nations()[2].inequality;
    for _ in 0..50 {
        sim.push_command(SimCommand::SetBudget {
            nation: NationId(2),
            budget: Budget {
                research: 0.1,
                social: 0.8,
                industry: 0.1,
                green: 0.0,
            },
        });
        sim.end_turn();
    }
    assert!(sim.nations()[2].inequality < start);
}

#[test]
fn emissions_add_up_in_the_shared_commons() {
    let mut sim = world(6);
    sim.end_turn();
    let total: f64 = sim.nations().iter().map(|n| n.emissions).sum();
    assert!(total > 0.0);
    assert!((sim.commons().cumulative_emissions - total).abs() < 1e-9);
}

#[test]
fn same_seed_and_commands_give_the_same_game() {
    let play = |seed| {
        let mut sim = world(seed);
        let strategies = Strategy::ALL;
        while !sim.is_over() {
            bots::play_turn(&mut sim, &strategies);
            sim.end_turn();
        }
        sim.state_hash()
    };
    assert_eq!(play(7), play(7));
    assert_ne!(play(7), play(8));
}

#[test]
fn commands_round_trip_through_serde() {
    for command in [
        SimCommand::SetBudget {
            nation: NationId(2),
            budget: tech_heavy(),
        },
        SimCommand::SetResearch {
            nation: NationId(1),
            tech: Some(strategy_core::TechId::Radio),
        },
        SimCommand::SetResearch {
            nation: NationId(1),
            tech: None,
        },
        SimCommand::BuildPilot {
            nation: NationId(0),
            tech: strategy_core::TechId::Bessemer,
        },
        SimCommand::Embargo {
            nation: NationId(0),
            target: NationId(1),
            active: true,
        },
    ] {
        let json = serde_json::to_string(&command).expect("serialise");
        let back: SimCommand = serde_json::from_str(&json).expect("deserialise");
        assert_eq!(back, command);
    }
    // Saved games and scripts from before the green share still load.
    let old = r#"{"research":1.0,"social":1.0,"industry":1.0}"#;
    let budget: Budget = serde_json::from_str(old).expect("old budget");
    assert_eq!(budget.green, 0.0);
}

/// Pins the full state after a seeded bot game. Must pass on Windows and
/// Linux. If a deliberate rule change moves it, update it in the same PR and
/// say why.
#[test]
fn golden_run_is_identical_on_every_platform() {
    let mut sim = SimWorld::new(SimConfig {
        seed: 42,
        nations: 4,
        end_year: END_YEAR,
        ..SimConfig::default()
    });
    let strategies = Strategy::ALL;
    while !sim.is_over() {
        bots::play_turn(&mut sim, &strategies);
        sim.end_turn();
    }
    assert_eq!(sim.state_hash(), GOLDEN_HASH);
}

const GOLDEN_HASH: u64 = 0xd13d_3734_932b_3bc3;
