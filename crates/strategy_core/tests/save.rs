//! Save files: a loaded game must play on exactly like one never saved.

use strategy_core::bots::{self, Strategy};
use strategy_core::{LoadError, NationId, SAVE_FORMAT, SimCommand, SimConfig, SimWorld, TechId};

fn strategies() -> Vec<Strategy> {
    Strategy::ALL.to_vec()
}

fn played(seed: u64, turns: u32) -> SimWorld {
    let mut sim = SimWorld::new(SimConfig {
        seed,
        nations: 4,
        ..SimConfig::default()
    });
    let s = strategies();
    for _ in 0..turns {
        bots::play_turn(&mut sim, &s);
        sim.end_turn();
    }
    sim
}

#[test]
fn a_loaded_game_plays_on_identically() {
    for seed in [3, 17, 99] {
        let mut original = played(seed, 40);
        let mut loaded = SimWorld::load(&original.save()).expect("own save loads");
        assert_eq!(loaded.state_hash(), original.state_hash());
        assert_eq!(loaded.year(), original.year());
        let s = strategies();
        // The random generator was saved too: crises and floods roll the
        // same from here on.
        for _ in 0..60 {
            bots::play_turn(&mut original, &s);
            original.end_turn();
            bots::play_turn(&mut loaded, &s);
            loaded.end_turn();
            assert_eq!(loaded.state_hash(), original.state_hash(), "seed {seed}");
        }
        assert_eq!(loaded.outcome(), original.outcome());
    }
}

#[test]
fn queued_commands_are_saved_with_the_game() {
    let mut original = played(5, 3);
    original.push_command(SimCommand::SetResearch {
        nation: NationId(0),
        tech: Some(TechId::Telephone),
    });
    let mut loaded = SimWorld::load(&original.save()).expect("loads");
    original.end_turn();
    loaded.end_turn();
    assert_eq!(loaded.state_hash(), original.state_hash());
    assert_eq!(
        loaded.tech(NationId(0)).and_then(|t| t.focus),
        Some(TechId::Telephone)
    );
}

#[test]
fn bad_or_foreign_save_files_are_refused() {
    assert!(matches!(
        SimWorld::load("not a save"),
        Err(LoadError::Corrupt(_))
    ));
    let text = played(1, 1).save();
    let other = text.replacen(
        &format!("\"format\":{SAVE_FORMAT}"),
        &format!("\"format\":{}", SAVE_FORMAT + 1),
        1,
    );
    assert_eq!(
        SimWorld::load(&other).err(),
        Some(LoadError::WrongFormat(SAVE_FORMAT + 1))
    );
}
