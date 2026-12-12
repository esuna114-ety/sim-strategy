use strategy_core::bots::{self, Strategy};
use strategy_core::tech::{DEPLOYMENT_OUTPUT, PILOT_TURNS_PER_LEVEL};
use strategy_core::{
    Budget, FactoryKind, Good, NationId, SimCommand, SimConfig, SimWorld, TechId, TileId,
};

const A: NationId = NationId(0);
const B: NationId = NationId(1);

/// Research-only budget, so lab progress is easy to see.
const LAB: Budget = Budget {
    research: 1.0,
    social: 0.0,
    industry: 0.0,
    green: 0.0,
};

fn world(seed: u64) -> SimWorld {
    let mut sim = SimWorld::new(SimConfig {
        seed,
        nations: 3,
        ..SimConfig::default()
    });
    for n in 0..3 {
        sim.scenario_set_treasury(NationId(n), 0.0);
        for g in Good::ALL {
            sim.scenario_set_stock(NationId(n), g, 0.0);
        }
    }
    sim
}

fn free_tile(sim: &SimWorld, nation: NationId) -> TileId {
    let map = sim.map();
    let capital = sim.nations()[usize::from(nation.0)].capital;
    map.tile_ids()
        .filter(|&t| map.tile(t).is_some_and(|x| x.owner == Some(nation)))
        .filter(|&t| !sim.factories().iter().any(|f| f.tile == t))
        .min_by_key(|&t| (map.distance(t, capital), t))
        .unwrap_or(capital)
}

fn stock(sim: &SimWorld, nation: NationId, good: Good) -> f64 {
    sim.nations()[usize::from(nation.0)].stock[good.index()]
}

fn progress(sim: &SimWorld, nation: NationId, tech: TechId) -> f64 {
    sim.tech(nation).map_or(0.0, |t| t.get(tech).progress)
}

#[test]
fn nations_start_with_the_1850_techs_and_nothing_else() {
    let sim = world(1);
    for n in sim.nations() {
        for t in TechId::ALL {
            let expected = if TechId::STARTING.contains(&t) { 9 } else { 0 };
            assert_eq!(sim.trl(n.id, t), expected, "{t:?}");
        }
        assert_eq!(sim.tech(n.id).and_then(|t| t.focus), None);
    }
}

#[test]
fn a_factory_needs_its_tech_at_trl_6() {
    let mut sim = world(2);
    sim.scenario_set_treasury(A, 500.0);
    let build = |sim: &mut SimWorld| {
        let tile = free_tile(sim, A);
        sim.push_command(SimCommand::BuildFactory {
            nation: A,
            tile,
            kind: FactoryKind::SteelWorks,
        });
        sim.end_turn();
    };
    build(&mut sim);
    assert!(sim.factories().is_empty(), "Bessemer unknown");
    sim.scenario_set_trl(A, TechId::Bessemer, 5);
    build(&mut sim);
    assert!(sim.factories().is_empty(), "Bessemer only at TRL 5");
    sim.scenario_set_trl(A, TechId::Bessemer, 6);
    build(&mut sim);
    assert_eq!(sim.factories().len(), 1);
    assert_eq!(sim.factories()[0].kind, FactoryKind::SteelWorks);
}

#[test]
fn lab_research_needs_prerequisites_and_climbs_to_trl_3() {
    let mut sim = world(3);
    sim.push_command(SimCommand::SetBudget {
        nation: A,
        budget: LAB,
    });
    // Radio needs the telephone and the lead-acid battery: refused.
    sim.push_command(SimCommand::SetResearch {
        nation: A,
        tech: Some(TechId::Radio),
    });
    sim.end_turn();
    assert_eq!(sim.tech(A).and_then(|t| t.focus), None);

    sim.push_command(SimCommand::SetResearch {
        nation: A,
        tech: Some(TechId::LeadAcid),
    });
    sim.end_turn();
    assert_eq!(sim.tech(A).and_then(|t| t.focus), Some(TechId::LeadAcid));
    assert!(progress(&sim, A, TechId::LeadAcid) > 0.0 || sim.trl(A, TechId::LeadAcid) > 0);

    let mut last = 0;
    for _ in 0..200 {
        sim.end_turn();
        let trl = sim.trl(A, TechId::LeadAcid);
        assert!(trl >= last && trl <= 3, "lab research stops at TRL 3");
        last = trl;
    }
    assert_eq!(last, 3);
    // Done with the lab: the focus clears and nothing else moved.
    assert_eq!(sim.tech(A).and_then(|t| t.focus), None);
    assert_eq!(sim.trl(A, TechId::Bessemer), 0);
    assert_eq!(sim.trl(B, TechId::LeadAcid), 0);
}

#[test]
fn no_research_budget_means_no_lab_progress() {
    let mut sim = world(4);
    sim.push_command(SimCommand::SetBudget {
        nation: A,
        budget: Budget {
            research: 0.0,
            social: 1.0,
            industry: 1.0,
            green: 0.0,
        },
    });
    sim.push_command(SimCommand::SetResearch {
        nation: A,
        tech: Some(TechId::Bessemer),
    });
    for _ in 0..20 {
        sim.end_turn();
    }
    assert_eq!(sim.trl(A, TechId::Bessemer), 0);
    assert_eq!(progress(&sim, A, TechId::Bessemer), 0.0);
}

#[test]
fn research_goes_faster_once_another_nation_has_deployed_the_tech() {
    let run = |deployed_elsewhere: bool| {
        let mut sim = world(5);
        if deployed_elsewhere {
            sim.scenario_set_trl(B, TechId::Telephone, 7);
        }
        sim.push_command(SimCommand::SetBudget {
            nation: A,
            budget: LAB,
        });
        sim.push_command(SimCommand::SetResearch {
            nation: A,
            tech: Some(TechId::Telephone),
        });
        sim.end_turn();
        let t = sim.tech(A).map(|t| *t.get(TechId::Telephone));
        t.map_or(0.0, |t| {
            f64::from(t.trl) * TechId::Telephone.info().lab_cost / 3.0 + t.progress
        })
    };
    let (alone, helped) = (run(false), run(true));
    assert!(alone > 0.0);
    assert!(
        (helped / alone - 4.0 / 3.0).abs() < 1e-9,
        "{helped} vs {alone}"
    );
}

#[test]
fn a_pilot_plant_needs_trl_3_and_money_and_runs_only_on_its_inputs() {
    let mut sim = world(6);
    let tech = TechId::Bessemer;
    let cost = tech.info().pilot_cost;
    sim.scenario_set_treasury(A, cost);
    // TRL 0: refused, no money taken.
    sim.push_command(SimCommand::BuildPilot { nation: A, tech });
    sim.end_turn();
    assert!(sim.tech(A).is_some_and(|t| !t.get(tech).pilot));

    sim.scenario_set_trl(A, tech, 3);
    sim.scenario_set_treasury(A, cost);
    sim.push_command(SimCommand::BuildPilot { nation: A, tech });
    sim.end_turn();
    assert!(sim.tech(A).is_some_and(|t| t.get(tech).pilot));
    assert!(sim.nations()[0].treasury < cost, "the pilot was paid for");

    // No pig iron: it stalls.
    for _ in 0..5 {
        sim.end_turn();
    }
    assert_eq!(sim.trl(A, tech), 3);
    assert_eq!(progress(&sim, A, tech), 0.0);

    // With inputs it climbs one TRL every few turns, using them up, and
    // closes at TRL 6.
    let per_turn: f64 = tech.info().pilot_inputs[0].1;
    let turns = (3.0 * PILOT_TURNS_PER_LEVEL) as usize;
    sim.scenario_set_stock(A, Good::PigIron, per_turn * turns as f64);
    for _ in 0..turns {
        sim.end_turn();
    }
    assert_eq!(sim.trl(A, tech), 6);
    assert!(sim.tech(A).is_some_and(|t| !t.get(tech).pilot));
    assert!(stock(&sim, A, Good::PigIron).abs() < 1e-9);
    sim.scenario_set_stock(A, Good::PigIron, 10.0);
    sim.end_turn();
    assert_eq!(
        stock(&sim, A, Good::PigIron),
        10.0,
        "a closed pilot uses nothing"
    );
}

#[test]
fn output_takes_a_tech_from_trl_6_to_9_and_cuts_inputs_on_the_way() {
    let mut sim = world(7);
    sim.scenario_set_trl(A, TechId::Bessemer, 6);
    sim.scenario_set_treasury(A, 100.0);
    let tile = free_tile(&sim, A);
    sim.push_command(SimCommand::BuildFactory {
        nation: A,
        tile,
        kind: FactoryKind::SteelWorks,
    });
    sim.end_turn();
    assert_eq!(sim.factories().len(), 1);

    let mut made = 0.0;
    let mut first_use = None;
    let mut last_use = 0.0;
    for _ in 0..60 {
        sim.scenario_set_stock(A, Good::PigIron, 10.0);
        sim.scenario_set_stock(A, Good::Coal, 10.0);
        sim.scenario_set_stock(A, Good::Steel, 0.0);
        sim.end_turn();
        let used = 10.0 - stock(&sim, A, Good::PigIron);
        first_use.get_or_insert(used);
        last_use = used;
        made += stock(&sim, A, Good::Steel);
        let trl = sim.trl(A, TechId::Bessemer);
        let expected = 6 + DEPLOYMENT_OUTPUT.iter().filter(|&&o| made >= o).count() as u8;
        assert_eq!(trl, expected, "after {made} steel");
    }
    assert_eq!(sim.trl(A, TechId::Bessemer), 9);
    // One run per turn: 1 pig iron at first, much less once experienced.
    assert_eq!(first_use, Some(1.0));
    assert!((0.5..0.7).contains(&last_use), "{last_use}");
}

#[test]
fn the_open_hearth_raises_steel_output_once_deployed() {
    let steel_per_turn = |open_hearth: u8| {
        let mut sim = world(8);
        sim.scenario_set_trl(A, TechId::Bessemer, 6);
        sim.scenario_set_trl(A, TechId::OpenHearth, open_hearth);
        sim.scenario_set_treasury(A, 100.0);
        let tile = free_tile(&sim, A);
        sim.push_command(SimCommand::BuildFactory {
            nation: A,
            tile,
            kind: FactoryKind::SteelWorks,
        });
        sim.scenario_set_stock(A, Good::PigIron, 1.0);
        sim.scenario_set_stock(A, Good::Coal, 1.0);
        sim.end_turn();
        stock(&sim, A, Good::Steel)
    };
    assert_eq!(steel_per_turn(6), 1.0);
    assert_eq!(steel_per_turn(7), 1.25);
}

#[test]
fn bot_games_research_pilot_and_deploy_new_tech() {
    let mut deployed = 0;
    let mut researched = 0;
    for seed in 0..4 {
        let mut sim = SimWorld::new(SimConfig {
            seed,
            nations: 4,
            ..SimConfig::default()
        });
        while !sim.is_over() {
            bots::play_turn(&mut sim, &Strategy::ALL);
            sim.end_turn();
        }
        for n in sim.nations() {
            let new = TechId::ALL
                .into_iter()
                .filter(|t| !TechId::STARTING.contains(t));
            researched += new.clone().filter(|&t| sim.trl(n.id, t) >= 3).count();
            deployed += new.filter(|&t| sim.trl(n.id, t) >= 7).count();
        }
        assert!(
            sim.factories()
                .iter()
                .any(|f| !TechId::STARTING.contains(&f.kind.tech())),
            "seed {seed}: no factory of a new tech"
        );
    }
    assert!(researched >= 16 * 4, "{researched}");
    assert!(deployed >= 16, "{deployed}");
}
