use strategy_core::bots::{self, Strategy};
use strategy_core::{FactoryKind, Good, NationId, Side, SimCommand, SimConfig, SimWorld, TileId};

const A: NationId = NationId(0);
const B: NationId = NationId(1);

fn world(seed: u64) -> SimWorld {
    let mut sim = SimWorld::new(SimConfig {
        seed,
        nations: 3,
        ..SimConfig::default()
    });
    // A clean slate: no money and nothing in stock, so tests set exactly
    // what they need.
    for n in 0..3 {
        sim.scenario_set_treasury(NationId(n), 0.0);
        for g in Good::ALL {
            sim.scenario_set_stock(NationId(n), g, 0.0);
        }
    }
    sim
}

/// Free owned land tiles of a nation, nearest its capital first.
fn free_tiles(sim: &SimWorld, nation: NationId) -> Vec<TileId> {
    let map = sim.map();
    let capital = sim.nations()[usize::from(nation.0)].capital;
    let mut tiles: Vec<TileId> = map
        .tile_ids()
        .filter(|&t| map.tile(t).is_some_and(|x| x.owner == Some(nation)))
        .collect();
    tiles.sort_by_key(|&t| (map.distance(t, capital), t));
    tiles
}

fn build(sim: &mut SimWorld, nation: NationId, kinds: &[FactoryKind]) {
    let tiles = free_tiles(sim, nation);
    for (kind, tile) in kinds.iter().zip(tiles) {
        sim.push_command(SimCommand::BuildFactory {
            nation,
            tile,
            kind: *kind,
        });
    }
}

fn stock(sim: &SimWorld, nation: NationId, good: Good) -> f64 {
    sim.nations()[usize::from(nation.0)].stock[good.index()]
}

fn close(a: f64, b: f64) -> bool {
    (a - b).abs() < 1e-9
}

#[test]
fn a_factory_needs_owned_free_land_and_money_and_costs_its_price() {
    let mut sim = world(1);
    let mine = free_tiles(&sim, A)[0];
    let foreign = free_tiles(&sim, B)[0];
    // No money yet: refused.
    sim.push_command(SimCommand::BuildFactory {
        nation: A,
        tile: mine,
        kind: FactoryKind::IronWorks,
    });
    sim.end_turn();
    assert!(sim.factories().is_empty());

    sim.scenario_set_treasury(A, 100.0);
    sim.push_command(SimCommand::BuildFactory {
        nation: A,
        tile: foreign,
        kind: FactoryKind::IronWorks,
    });
    for _ in 0..2 {
        sim.push_command(SimCommand::BuildFactory {
            nation: A,
            tile: mine,
            kind: FactoryKind::IronWorks,
        });
    }
    sim.end_turn();
    assert_eq!(
        sim.factories().len(),
        1,
        "foreign and occupied tiles refused"
    );
    assert_eq!(sim.factories()[0].tile, mine);
    let a = &sim.nations()[0];
    let income = a.treasury - (100.0 - FactoryKind::IronWorks.build_cost());
    assert!(income > 0.0, "paid the cost, then earned this turn's taxes");
}

#[test]
fn a_factory_runs_as_far_as_its_inputs_go_then_idles() {
    let mut sim = world(2);
    sim.scenario_set_treasury(A, 100.0);
    build(&mut sim, A, &[FactoryKind::IronWorks]);
    sim.end_turn(); // built; nothing to work with yet
    assert_eq!(sim.factories()[0].last_runs, 0.0);

    sim.scenario_set_stock(A, Good::Iron, 3.0);
    sim.scenario_set_stock(A, Good::Coal, 10.0);
    sim.end_turn();
    assert!(close(stock(&sim, A, Good::PigIron), 1.0));
    assert!(close(stock(&sim, A, Good::Iron), 1.0));
    assert!(close(stock(&sim, A, Good::Coal), 9.0));
    sim.end_turn();
    assert!(
        close(sim.factories()[0].last_runs, 0.5),
        "half a run on 1 iron"
    );
    assert!(close(stock(&sim, A, Good::PigIron), 1.5));
    sim.end_turn();
    assert_eq!(sim.factories()[0].last_runs, 0.0);
}

#[test]
fn the_telegraph_chain_turns_raw_resources_into_telegraph_line() {
    let mut sim = world(3);
    sim.scenario_set_treasury(A, 500.0);
    build(
        &mut sim,
        A,
        &[
            FactoryKind::IronWorks,
            FactoryKind::WireMill,
            FactoryKind::WireMill,
            FactoryKind::CellWorks,
            FactoryKind::TelegraphWorks,
        ],
    );
    sim.end_turn();
    sim.scenario_set_stock(A, Good::Iron, 2.0);
    sim.scenario_set_stock(A, Good::Coal, 2.0);
    sim.scenario_set_stock(A, Good::Copper, 5.0);
    sim.scenario_set_stock(A, Good::Zinc, 1.0);
    sim.end_turn();
    // Factories run in build order within one turn: iron works and both wire
    // mills feed the telegraph works the same turn.
    assert!(close(stock(&sim, A, Good::TelegraphLine), 1.0));
    assert!(
        close(stock(&sim, A, Good::ZincCopperCell), 1.0),
        "2 made, 1 used"
    );
    for g in [
        Good::Iron,
        Good::Copper,
        Good::Zinc,
        Good::PigIron,
        Good::CopperWire,
    ] {
        assert!(close(stock(&sim, A, g), 0.0), "{g:?} used up");
    }
    assert!(close(stock(&sim, A, Good::Coal), 0.0));
}

#[test]
fn the_exchange_moves_goods_and_money_between_nations() {
    let setup = || {
        let mut sim = world(4);
        sim.scenario_set_stock(A, Good::Iron, 10.0);
        sim.scenario_set_treasury(B, 1_000.0);
        sim
    };
    // The same world without the orders, to separate trade from taxes.
    let mut twin = setup();
    twin.end_turn();

    let mut sim = setup();
    sim.push_command(SimCommand::SetOrder {
        nation: A,
        good: Good::Iron,
        side: Side::Sell,
        amount: 5.0,
    });
    sim.push_command(SimCommand::SetOrder {
        nation: B,
        good: Good::Iron,
        side: Side::Buy,
        amount: 3.0,
    });
    // A nation never trades with itself.
    sim.push_command(SimCommand::SetOrder {
        nation: A,
        good: Good::Iron,
        side: Side::Buy,
        amount: 3.0,
    });
    sim.end_turn();
    let price = Good::Iron.base_price();
    assert!(close(stock(&sim, A, Good::Iron), 7.0));
    assert!(close(stock(&sim, B, Good::Iron), 3.0));
    let trades = sim.last_trades();
    assert_eq!(trades.len(), 1);
    assert_eq!((trades[0].seller, trades[0].buyer), (A, B));
    assert!(close(trades[0].amount, 3.0));
    let money = |w: &SimWorld, n: usize| w.nations()[n].treasury;
    assert!(close(money(&sim, 0) - money(&twin, 0), 3.0 * price));
    assert!(close(money(&twin, 1) - money(&sim, 1), 3.0 * price));
}

#[test]
fn trades_stop_at_what_the_seller_holds_and_the_buyer_can_pay() {
    let mut sim = world(5);
    sim.scenario_set_stock(A, Good::Copper, 2.0);
    sim.push_command(SimCommand::SetOrder {
        nation: A,
        good: Good::Copper,
        side: Side::Sell,
        amount: 50.0,
    });
    sim.push_command(SimCommand::SetOrder {
        nation: B,
        good: Good::Copper,
        side: Side::Buy,
        amount: 50.0,
    });
    // B has only its first turn of taxes: less than 2 copper's worth or more.
    sim.end_turn();
    let bought = stock(&sim, B, Good::Copper);
    assert!(bought <= 2.0 + 1e-9, "never more than the seller held");
    assert!(sim.nations()[1].treasury >= -1e-9, "never into debt");
    // Cancel B's order: nothing more moves.
    sim.push_command(SimCommand::SetOrder {
        nation: B,
        good: Good::Copper,
        side: Side::Buy,
        amount: 0.0,
    });
    sim.end_turn();
    assert!(sim.last_trades().is_empty());
    assert_eq!(sim.orders().len(), 1, "only A's sell order is left");
}

#[test]
fn orders_are_replaced_not_stacked_and_bad_amounts_cancel() {
    let mut sim = world(6);
    for amount in [4.0, 7.0] {
        sim.push_command(SimCommand::SetOrder {
            nation: A,
            good: Good::Zinc,
            side: Side::Buy,
            amount,
        });
    }
    sim.end_turn();
    assert_eq!(sim.orders().len(), 1);
    assert_eq!(sim.orders()[0].amount, 7.0);
    sim.push_command(SimCommand::SetOrder {
        nation: A,
        good: Good::Zinc,
        side: Side::Buy,
        amount: f64::NAN,
    });
    sim.end_turn();
    assert!(sim.orders().is_empty());
}

#[test]
fn bot_games_build_the_chain_trade_and_lay_telegraph_line() {
    let (mut lines, mut traded) = (0.0, 0.0);
    for seed in 0..5 {
        let mut sim = SimWorld::new(SimConfig {
            seed,
            nations: 4,
            ..SimConfig::default()
        });
        let strategies = Strategy::ALL;
        while !sim.is_over() {
            bots::play_turn(&mut sim, &strategies);
            sim.end_turn();
            traded += sim.last_trades().iter().map(|t| t.amount).sum::<f64>();
        }
        lines += sim
            .nations()
            .iter()
            .map(|n| n.stock[Good::TelegraphLine.index()])
            .sum::<f64>();
        assert!(!sim.factories().is_empty());
    }
    assert!(lines > 0.0, "some telegraph line gets built");
    assert!(traded > 0.0, "nations trade");
}
