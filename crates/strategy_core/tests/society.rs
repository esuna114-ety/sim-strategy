use strategy_core::bots::Strategy;
use strategy_core::society::{BANDS, CONCENTRATED};
use strategy_core::{
    Budget, FactoryKind, Good, NationId, SimCommand, SimConfig, SimWorld, TechId, TileId,
    UnrestLevel,
};

const A: NationId = NationId(0);

const SOCIAL: Budget = Budget {
    research: 0.0,
    social: 1.0,
    industry: 0.0,
    green: 0.0,
};
const INDUSTRY: Budget = Budget {
    research: 0.0,
    social: 0.0,
    industry: 1.0,
    green: 0.0,
};
const EQUAL: [f64; BANDS] = [0.2; BANDS];

fn world(seed: u64) -> SimWorld {
    SimWorld::new(SimConfig {
        seed,
        nations: 3,
        ..SimConfig::default()
    })
}

fn budget(sim: &mut SimWorld, budget: Budget) {
    sim.push_command(SimCommand::SetBudget { nation: A, budget });
}

fn nation(sim: &SimWorld) -> &strategy_core::Nation {
    &sim.nations()[0]
}

#[test]
fn nations_start_with_bands_that_match_their_inequality_and_sum_to_one() {
    let sim = world(1);
    for n in sim.nations() {
        assert!((n.society.bands.iter().sum::<f64>() - 1.0).abs() < 1e-9);
        assert!((n.inequality - n.society.gini()).abs() < 1e-12);
        assert!(n.society.bands.windows(2).all(|w| w[0] <= w[1]));
        let c = n.society.mean_coverage();
        assert!(c > 0.0 && c <= 1.0, "{c}");
        assert_eq!(n.society.level, UnrestLevel::Calm);
    }
}

#[test]
fn social_spending_equalises_bands_and_industry_concentrates_them() {
    let run = |b: Budget| {
        let mut sim = world(2);
        let start = nation(&sim).inequality;
        budget(&mut sim, b);
        for _ in 0..30 {
            sim.end_turn();
        }
        let n = nation(&sim);
        assert!((n.society.bands.iter().sum::<f64>() - 1.0).abs() < 1e-9);
        (start, n.inequality)
    };
    let (start, social) = run(SOCIAL);
    assert!(social < start, "{social} vs {start}");
    let (start, industry) = run(INDUSTRY);
    assert!(industry > start, "{industry} vs {start}");
}

#[test]
fn the_poorest_band_goes_without_when_output_is_low_and_concentrated() {
    let mut sim = world(3);
    sim.scenario_set_society(A, CONCENTRATED, 1.0);
    let s = nation(&sim).society;
    assert!(s.coverage[0] < 0.5, "{:?}", s.coverage);
    assert_eq!(s.coverage[BANDS - 1], 1.0);

    // The same output spread equally covers more people.
    sim.scenario_set_society(A, EQUAL, 1.0);
    let equal = nation(&sim).society.mean_coverage();
    assert!(equal > s.mean_coverage());
    // Rich enough, everyone is covered whatever the spread.
    sim.scenario_set_society(A, CONCENTRATED, 1000.0);
    assert_eq!(nation(&sim).society.mean_coverage(), 1.0);
}

#[test]
fn unmet_needs_waste_talent_and_slow_research() {
    let research = |bands: [f64; BANDS]| {
        let mut sim = world(4);
        budget(
            &mut sim,
            Budget {
                research: 1.0,
                social: 0.0,
                industry: 0.0,
                green: 0.0,
            },
        );
        sim.push_command(SimCommand::SetResearch {
            nation: A,
            tech: Some(TechId::Telephone),
        });
        sim.scenario_set_society(A, bands, 1.0);
        let talent = nation(&sim).talent();
        sim.end_turn();
        let p = sim.tech(A).map(|t| *t.get(TechId::Telephone));
        let points = p.map_or(0.0, |p| {
            f64::from(p.trl) * TechId::Telephone.info().lab_cost / 3.0 + p.progress
        });
        (talent, points)
    };
    let (equal_talent, equal_points) = research(EQUAL);
    let (poor_talent, poor_points) = research(CONCENTRATED);
    assert!(poor_talent < equal_talent);
    assert!(poor_points < equal_points);
}

#[test]
fn inequality_builds_unrest_over_years_and_concessions_calm_it() {
    let mut sim = world(5);
    sim.scenario_set_society(A, CONCENTRATED, 1.0);
    budget(&mut sim, INDUSTRY);
    sim.end_turn();
    // Unrest takes time to build.
    assert!(nation(&sim).society.level < UnrestLevel::Riots);
    let trust = nation(&sim).society.trust;
    let mut worst = UnrestLevel::Calm;
    for _ in 0..20 {
        sim.end_turn();
        worst = worst.max(nation(&sim).society.level);
    }
    assert!(worst >= UnrestLevel::Riots, "{worst:?}");
    assert!(nation(&sim).society.trust < trust);

    budget(
        &mut sim,
        Budget {
            research: 0.0,
            social: 0.6,
            industry: 0.4,
            green: 0.0,
        },
    );
    for _ in 0..80 {
        sim.end_turn();
    }
    let s = nation(&sim).society;
    assert!(
        s.level <= UnrestLevel::Grumbling,
        "{:?} {}",
        s.level,
        s.unrest
    );
    assert!(nation(&sim).inequality < 0.35);
}

#[test]
fn strikes_stop_factory_work_and_slow_growth() {
    let factory_runs = |unrest: bool| {
        let mut sim = world(6);
        let tile = free_tile(&sim);
        sim.scenario_set_treasury(A, 100.0);
        sim.push_command(SimCommand::BuildFactory {
            nation: A,
            tile,
            kind: FactoryKind::IronWorks,
        });
        if unrest {
            sim.scenario_set_society(A, CONCENTRATED, 1.0);
            budget(&mut sim, INDUSTRY);
        } else {
            sim.scenario_set_society(A, EQUAL, 5.0);
        }
        for _ in 0..25 {
            sim.scenario_set_stock(A, Good::Iron, 10.0);
            sim.scenario_set_stock(A, Good::Coal, 10.0);
            sim.end_turn();
        }
        let level = nation(&sim).society.level;
        let runs = sim
            .factories()
            .iter()
            .find(|f| f.owner == A)
            .map_or(0.0, |f| f.last_runs);
        (level, runs)
    };
    let (calm, calm_runs) = factory_runs(false);
    let (angry, angry_runs) = factory_runs(true);
    assert!(calm < UnrestLevel::Strikes, "{calm:?}");
    assert_eq!(calm_runs, 1.0);
    assert!(angry >= UnrestLevel::Strikes, "{angry:?}");
    assert!((angry_runs - angry.work_factor()).abs() < 1e-9);
    assert!(angry.growth_penalty() > 0.0 && angry.research_factor() < 1.0);
}

#[test]
fn every_bot_style_gives_ground_once_riots_break_out() {
    let sim = world(7);
    let mut n = *nation(&sim);
    n.society.level = UnrestLevel::Riots;
    for s in Strategy::ALL {
        let b = s.budget(&n, 0.0);
        assert!(b.social > b.industry && b.social > b.research, "{s:?}");
    }
    n.society.level = UnrestLevel::Calm;
    let industrial = Strategy::Industrial.budget(&n, 0.0);
    assert!(industrial.industry > industrial.social);
}

fn free_tile(sim: &SimWorld) -> TileId {
    let map = sim.map();
    let capital = nation(sim).capital;
    map.tile_ids()
        .filter(|&t| map.tile(t).is_some_and(|x| x.owner == Some(A)))
        .min_by_key(|&t| (map.distance(t, capital), t))
        .unwrap_or(capital)
}
