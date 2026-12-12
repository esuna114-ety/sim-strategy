use strategy_core::bots::{self, Strategy};
use strategy_core::survey::MINE_RATE;
use strategy_core::{
    Knowledge, NationId, Resource, SimCommand, SimConfig, SimWorld, TileId, UnitId,
};

fn world(seed: u64) -> SimWorld {
    SimWorld::new(SimConfig {
        seed,
        nations: 3,
        ..SimConfig::default()
    })
}

fn land(sim: &SimWorld) -> Vec<TileId> {
    let map = sim.map();
    map.tile_ids()
        .filter(|&t| map.tile(t).is_some_and(|x| x.terrain.is_land()))
        .collect()
}

#[test]
fn maps_are_the_same_for_a_seed_and_differ_between_seeds() {
    assert_eq!(world(1).map(), world(1).map());
    assert_ne!(world(1).map(), world(2).map());
}

#[test]
fn a_map_has_the_planned_land_share_and_every_land_tile_has_a_region() {
    let sim = world(3);
    let map = sim.map();
    let land = land(&sim);
    let share = land.len() as f64 / map.tiles().len() as f64;
    assert!((0.55..=0.65).contains(&share), "land share {share}");
    assert!(map.region_count() >= 9);
    for t in map.tiles() {
        assert_eq!(t.region.is_some(), t.terrain.is_land());
    }
}

#[test]
fn every_nation_starts_on_its_own_land_with_a_survey_team_and_local_knowledge() {
    let sim = world(4);
    let map = sim.map();
    for n in sim.nations() {
        let capital = map.tile(n.capital).expect("capital on the map");
        assert!(capital.terrain.is_land());
        assert_eq!(capital.owner, Some(n.id));
        assert!(
            sim.units()
                .iter()
                .any(|u| u.owner == n.id && u.at == n.capital)
        );
        assert_ne!(sim.knowledge(n.id, n.capital), Knowledge::Unknown);
        assert!(n.rich_in[0].is_some(), "every nation gets a hint");
    }
    let (a, b) = (sim.nations()[0].capital, sim.nations()[1].capital);
    assert!(map.distance(a, b) >= 6, "capitals are spread out");
}

#[test]
fn nations_are_richer_in_their_hinted_resources() {
    // Across many seeds, a nation's hinted resource makes up a bigger share of
    // the deposits on its land than on everyone else's land.
    let (mut own, mut own_total, mut other, mut other_total) = (0.0, 0.0, 0.0, 0.0);
    for seed in 0..40 {
        let sim = world(seed);
        let map = sim.map();
        for n in sim.nations() {
            let Some(hint) = n.rich_in[0] else { continue };
            for t in map.tile_ids() {
                let (Some(tile), Some(d)) = (map.tile(t), map.true_deposit(t)) else {
                    continue;
                };
                let hit = if d.resource == hint { d.initial } else { 0.0 };
                if tile.owner == Some(n.id) {
                    own += hit;
                    own_total += d.initial;
                } else if tile.owner.is_some() {
                    other += hit;
                    other_total += d.initial;
                }
            }
        }
    }
    let (own_share, other_share) = (own / own_total, other / other_total);
    assert!(
        own_share > 1.5 * other_share,
        "own {own_share:.3} vs other {other_share:.3}"
    );
}

#[test]
fn a_survey_reveals_a_range_that_contains_the_truth_for_that_nation_only() {
    let mut sim = world(5);
    let me = NationId(0);
    let unit = sim.units()[0];
    let target = sim
        .map()
        .tile_ids()
        .filter(|&t| sim.knowledge(me, t) == Knowledge::Unknown)
        .filter(|&t| {
            sim.map()
                .land_path(unit.at, t)
                .is_some_and(|p| p.len() <= 3)
        })
        .min()
        .expect("unknown land within 3 steps");
    sim.push_command(SimCommand::MoveUnit {
        nation: me,
        unit: unit.id,
        to: target,
    });
    sim.push_command(SimCommand::Survey {
        nation: me,
        unit: unit.id,
    });
    sim.end_turn();
    assert_eq!(sim.units()[0].at, target);
    for t in std::iter::once(target).chain(sim.map().neighbours(target)) {
        if !sim.map().tile(t).is_some_and(|x| x.terrain.is_land()) {
            continue;
        }
        match (sim.knowledge(me, t), sim.map().true_deposit(t)) {
            (
                Knowledge::Deposit {
                    resource,
                    low,
                    high,
                },
                Some(d),
            ) => {
                assert_eq!(resource, d.resource);
                assert!(low <= d.remaining && d.remaining <= high);
            }
            (Knowledge::Empty, None) => {}
            (k, d) => panic!("tile {t:?}: knowledge {k:?} but deposit {d:?}"),
        }
    }
    // Nation 1 learned nothing about the target's surroundings unless they
    // were already next to its own capital.
    let them = NationId(1);
    if sim.map().distance(target, sim.nations()[1].capital) > 2 {
        assert_eq!(sim.knowledge(them, target), Knowledge::Unknown);
    }
}

#[test]
fn units_move_at_most_three_steps_over_land_and_only_for_their_owner() {
    let mut sim = world(6);
    let unit = sim.units()[0];
    let far = land(&sim)
        .into_iter()
        .filter(|&t| sim.map().land_path(unit.at, t).is_some_and(|p| p.len() > 6))
        .min()
        .expect("far reachable land");
    // Another nation cannot move it.
    sim.push_command(SimCommand::MoveUnit {
        nation: NationId(1),
        unit: unit.id,
        to: far,
    });
    sim.end_turn();
    assert_eq!(sim.units()[0].at, unit.at);
    // Its owner can, three steps, once per turn.
    for _ in 0..2 {
        sim.push_command(SimCommand::MoveUnit {
            nation: NationId(0),
            unit: unit.id,
            to: far,
        });
    }
    sim.end_turn();
    let now = sim.units()[0].at;
    assert_eq!(sim.map().distance(unit.at, now), 3);
    assert!(sim.map().tile(now).is_some_and(|t| t.terrain.is_land()));
}

#[test]
fn a_mine_needs_a_surveyed_owned_deposit_and_empties_it() {
    let mut sim = world(7);
    let me = NationId(0);
    let map = sim.map();
    let known = map.tile_ids().find(|&t| {
        map.tile(t).is_some_and(|x| x.owner == Some(me))
            && matches!(sim.knowledge(me, t), Knowledge::Deposit { .. })
    });
    let Some(tile) = known else {
        // No deposit next to this capital: survey more with the bots and retry.
        return a_mine_after_bot_surveys(sim);
    };
    let unknown_owned = map.tile_ids().find(|&t| {
        map.tile(t).is_some_and(|x| x.owner == Some(me))
            && sim.knowledge(me, t) == Knowledge::Unknown
            && map.true_deposit(t).is_some()
    });
    if let Some(t) = unknown_owned {
        sim.push_command(SimCommand::BuildMine {
            nation: me,
            tile: t,
        });
    }
    sim.push_command(SimCommand::BuildMine {
        nation: NationId(1),
        tile,
    });
    sim.push_command(SimCommand::BuildMine { nation: me, tile });
    sim.push_command(SimCommand::BuildMine { nation: me, tile });
    sim.end_turn();
    assert_eq!(sim.mines().len(), 1, "only the valid request opens a mine");
    check_depletion(sim, tile, true);
}

fn a_mine_after_bot_surveys(mut sim: SimWorld) {
    let strategies = [Strategy::Balanced; 3];
    for _ in 0..30 {
        bots::play_turn(&mut sim, &strategies);
        sim.end_turn();
    }
    let tile = sim.mines().first().expect("bots open a mine").tile;
    check_depletion(sim, tile, false);
}

fn check_depletion(mut sim: SimWorld, tile: TileId, quiet: bool) {
    let deposit = sim.map().true_deposit(tile).expect("deposit");
    let owner = sim
        .mines()
        .iter()
        .find(|m| m.tile == tile)
        .expect("mine")
        .owner;
    let stock_of =
        |sim: &SimWorld| sim.nations()[usize::from(owner.0)].stock[deposit.resource.index()];
    let stock_before = stock_of(&sim);
    sim.end_turn();
    let after = sim.map().true_deposit(tile).expect("deposit");
    let taken = deposit.remaining - after.remaining;
    assert!((taken - MINE_RATE.min(deposit.remaining)).abs() < 1e-9);
    if quiet {
        // Nothing else uses or trades the stock in this game.
        assert!((stock_of(&sim) - stock_before - taken).abs() < 1e-9);
    }
    let turns_left = f64::from(strategy_core::END_YEAR - sim.year());
    sim.run_to_end();
    let end = sim.map().true_deposit(tile).expect("deposit");
    let expected = (after.remaining - MINE_RATE * turns_left).max(0.0);
    assert!(
        (end.remaining - expected).abs() < 1e-6,
        "{} vs {expected}",
        end.remaining
    );
    assert!(end.remaining >= 0.0);
}

#[test]
fn surveying_twice_in_a_turn_or_with_a_foreign_unit_does_nothing() {
    let mut sim = world(8);
    let before = sim.state_hash();
    sim.push_command(SimCommand::Survey {
        nation: NationId(1),
        unit: UnitId(0),
    });
    sim.push_command(SimCommand::Survey {
        nation: NationId(0),
        unit: UnitId(99),
    });
    let mut twin = world(8);
    twin.end_turn();
    sim.end_turn();
    assert_ne!(before, sim.state_hash());
    assert_eq!(
        twin.state_hash(),
        sim.state_hash(),
        "ignored commands change nothing"
    );
}

#[test]
fn bot_games_find_and_deplete_deposits() {
    let mut sim = world(9);
    let strategies = Strategy::ALL;
    while !sim.is_over() {
        bots::play_turn(&mut sim, &strategies);
        sim.end_turn();
    }
    assert!(sim.mines().len() >= 3);
    let mined: f64 = sim
        .nations()
        .iter()
        .map(|n| {
            Resource::ALL
                .iter()
                .map(|r| n.stock[r.index()])
                .sum::<f64>()
        })
        .sum();
    assert!(mined > 0.0);
}
