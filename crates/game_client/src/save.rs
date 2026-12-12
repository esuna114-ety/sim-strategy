//! Save files on disk: the whole client game (the simulation with its random
//! generator, the player's plan, budget and gazette) as JSON, in
//! `%APPDATA%\sim-strategy\saves` on Windows or the XDG data folder
//! elsewhere.

use std::path::PathBuf;

use serde::{Deserialize, Serialize};
use strategy_core::SAVE_FORMAT;

use crate::game::Game;

pub const QUICKSAVE: &str = "quicksave";
pub const AUTOSAVE: &str = "autosave";

/// Bump when the client part of the save changes shape.
const CLIENT_FORMAT: u32 = 1;

#[derive(Serialize)]
struct FileRef<'a> {
    client_format: u32,
    core_format: u32,
    game: &'a Game,
}

#[derive(Deserialize)]
struct Header {
    client_format: u32,
    core_format: u32,
}

#[derive(Deserialize)]
struct FileOwned {
    game: Game,
}

/// The folder save files go in.
pub fn folder() -> PathBuf {
    let base = std::env::var_os("APPDATA")
        .map(PathBuf::from)
        .or_else(|| std::env::var_os("XDG_DATA_HOME").map(PathBuf::from))
        .or_else(|| std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".local/share")))
        .unwrap_or_else(|| PathBuf::from("."));
    base.join("sim-strategy").join("saves")
}

fn path(slot: &str) -> PathBuf {
    folder().join(format!("{slot}.json"))
}

pub fn to_string(game: &Game) -> Result<String, String> {
    serde_json::to_string(&FileRef {
        client_format: CLIENT_FORMAT,
        core_format: SAVE_FORMAT,
        game,
    })
    .map_err(|e| e.to_string())
}

pub fn from_str(text: &str) -> Result<Game, String> {
    let h: Header = serde_json::from_str(text).map_err(|e| format!("not a save file: {e}"))?;
    if h.client_format != CLIENT_FORMAT || h.core_format != SAVE_FORMAT {
        return Err(format!(
            "save from another version (client {}, core {})",
            h.client_format, h.core_format
        ));
    }
    let f: FileOwned = serde_json::from_str(text).map_err(|e| format!("damaged save: {e}"))?;
    Ok(f.game)
}

/// Writes the game to a slot, through a temporary file so a crash mid-write
/// never leaves a half-written save.
pub fn write(game: &Game, slot: &str) -> Result<(), String> {
    let text = to_string(game)?;
    std::fs::create_dir_all(folder()).map_err(|e| e.to_string())?;
    let tmp = path(&format!("{slot}.tmp"));
    std::fs::write(&tmp, text).map_err(|e| e.to_string())?;
    std::fs::rename(&tmp, path(slot)).map_err(|e| e.to_string())
}

pub fn read(slot: &str) -> Result<Game, String> {
    let text = std::fs::read_to_string(path(slot)).map_err(|e| e.to_string())?;
    from_str(&text)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::game::Action;
    use strategy_core::TechId;

    #[test]
    fn a_saved_game_loads_with_its_plan_and_plays_on_identically() {
        let mut game = Game::new(11);
        game.apply(Action::Advance(20));
        game.apply(Action::Research(TechId::Telephone));
        game.apply(Action::ToggleAutoSurvey);
        let mut loaded = from_str(&to_string(&game).expect("saves")).expect("loads");
        assert_eq!(loaded.plan, game.plan);
        assert_eq!(loaded.gazette, game.gazette);
        assert_eq!(loaded.auto_survey, game.auto_survey);
        assert_eq!(loaded.sim.state_hash(), game.sim.state_hash());
        game.apply(Action::Advance(30));
        loaded.apply(Action::Advance(30));
        assert_eq!(loaded.sim.state_hash(), game.sim.state_hash());
    }

    #[test]
    fn foreign_files_are_refused() {
        assert!(from_str("{}").is_err());
        assert!(from_str("hello").is_err());
        let text = to_string(&Game::new(1)).expect("saves").replacen(
            "\"client_format\":1",
            "\"client_format\":99",
            1,
        );
        assert!(from_str(&text).is_err_and(|e| e.contains("another version")));
    }
}
