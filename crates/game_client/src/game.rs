//! The player's side of a game: the actions panels and the map produce,
//! turned into `SimCommand`s, the turn loop with the bots, and the gazette.
//!
//! The client never changes the simulation directly: every action pushes a
//! command, and the next end of turn applies it.

use bevy::prelude::*;
use serde::{Deserialize, Serialize};
use strategy_core::bots::{self, Strategy};
use strategy_core::{
    Budget, Event, FactoryKind, Knowledge, NationId, Outcome, SimCommand, SimConfig, SimWorld,
    TechId, TileId, UnitKind,
};

use crate::help::Topic;

/// The client plays the MVP era.
pub const CLIENT_END_YEAR: u16 = 1950;
pub const NATIONS: u8 = 3;
/// Placeholder fictional names, easy to change.
const NAMES: [&str; 8] = [
    "Avalen", "Brisca", "Corvanne", "Dovria", "Estmark", "Feyland", "Galicor", "Hesper",
];
/// Budget shares move in steps of this much when a button is pressed.
pub const BUDGET_STEP: f64 = 0.05;
/// Gazette entries kept.
const GAZETTE_LEN: usize = 40;

pub fn nation_name(n: NationId) -> &'static str {
    NAMES[usize::from(n.0) % NAMES.len()]
}

/// Which share of the budget a button changes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Share {
    Research,
    Social,
    Industry,
    Green,
}

impl Share {
    pub const ALL: [Share; 4] = [
        Share::Research,
        Share::Social,
        Share::Industry,
        Share::Green,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Share::Research => "Research",
            Share::Social => "Social",
            Share::Industry => "Industry",
            Share::Green => "Green",
        }
    }

    pub fn get(self, b: &Budget) -> f64 {
        match self {
            Share::Research => b.research,
            Share::Social => b.social,
            Share::Industry => b.industry,
            Share::Green => b.green,
        }
    }

    fn get_mut(self, b: &mut Budget) -> &mut f64 {
        match self {
            Share::Research => &mut b.research,
            Share::Social => &mut b.social,
            Share::Industry => &mut b.industry,
            Share::Green => &mut b.green,
        }
    }
}

/// Moves one share by `delta` and takes it from (or gives it to) the
/// others in proportion, so the budget always sums to 1.
pub fn adjust(budget: Budget, share: Share, delta: f64) -> Budget {
    let b = budget.normalised();
    let current = share.get(&b);
    let target = (current + delta).clamp(0.0, 1.0);
    let others = 1.0 - current;
    let mut out = b;
    *share.get_mut(&mut out) = target;
    for s in Share::ALL.into_iter().filter(|&s| s != share) {
        let v = s.get(&b);
        *s.get_mut(&mut out) = if others > 1e-9 {
            v / others * (1.0 - target)
        } else {
            (1.0 - target) / 3.0
        };
    }
    out.normalised()
}

/// Something to build this turn.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub enum Build {
    Mine(TileId),
    Factory(TileId, FactoryKind),
}

impl Build {
    pub fn tile(self) -> TileId {
        match self {
            Build::Mine(t) | Build::Factory(t, _) => t,
        }
    }

    pub fn cost(self) -> f64 {
        match self {
            Build::Mine(_) => 0.0,
            Build::Factory(_, k) => k.build_cost(),
        }
    }
}

/// One line of the player's plan, for the cancel buttons.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Planned {
    Research,
    Survey,
    Pilot(TechId),
    Build(usize),
}

/// The player's orders for this turn, still open to change: nothing reaches
/// the simulation until the turn ends. Each slot holds one choice, so a second
/// click replaces the first instead of stacking.
///
/// This is also the unit of multiplayer: each player sends their plan as a
/// list of commands for the turn ([`Plan::commands`]), every machine applies
/// all of them in nation order, and the deterministic simulation keeps every
/// copy of the game identical.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Plan {
    /// A new research focus.
    pub research: Option<TechId>,
    /// Where to send the survey team.
    pub survey: Option<TileId>,
    pub pilots: Vec<TechId>,
    /// At most one per tile.
    pub builds: Vec<Build>,
}

impl Plan {
    pub fn is_empty(&self) -> bool {
        *self == Plan::default()
    }

    /// Treasury the plan will spend.
    pub fn cost(&self) -> f64 {
        let pilots: f64 = self.pilots.iter().map(|t| t.info().pilot_cost).sum();
        // `+ 0.0` turns the -0.0 of an empty sum into 0.0.
        pilots + self.builds.iter().map(|b| b.cost()).sum::<f64>() + 0.0
    }

    pub fn build_on(&self, tile: TileId) -> Option<Build> {
        self.builds.iter().copied().find(|b| b.tile() == tile)
    }

    /// Adds a build, replacing any other build planned on the same tile.
    pub fn set_build(&mut self, build: Build) {
        self.builds.retain(|b| b.tile() != build.tile());
        self.builds.push(build);
    }

    pub fn cancel(&mut self, what: Planned) {
        match what {
            Planned::Research => self.research = None,
            Planned::Survey => self.survey = None,
            Planned::Pilot(t) => self.pilots.retain(|&p| p != t),
            Planned::Build(i) => {
                if i < self.builds.len() {
                    self.builds.remove(i);
                }
            }
        }
    }

    /// The plan as simulation commands, in a fixed order.
    pub fn commands(&self, sim: &SimWorld, nation: NationId) -> Vec<SimCommand> {
        let mut out = Vec::new();
        if let Some(tech) = self.research {
            out.push(SimCommand::SetResearch {
                nation,
                tech: Some(tech),
            });
        }
        for &tech in &self.pilots {
            out.push(SimCommand::BuildPilot { nation, tech });
        }
        for &b in &self.builds {
            out.push(match b {
                Build::Mine(tile) => SimCommand::BuildMine { nation, tile },
                Build::Factory(tile, kind) => SimCommand::BuildFactory { nation, tile, kind },
            });
        }
        if let Some(to) = self.survey
            && let Some(unit) = sim
                .units()
                .iter()
                .find(|u| u.owner == nation && u.kind == UnitKind::SurveyTeam)
        {
            out.push(SimCommand::MoveUnit {
                nation,
                unit: unit.id,
                to,
            });
            out.push(SimCommand::Survey {
                nation,
                unit: unit.id,
            });
        }
        out
    }
}

/// Something the player asked for.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Action {
    Budget(Share, f64),
    Research(TechId),
    Pilot(TechId),
    Select(Option<TileId>),
    BuildMine(TileId),
    BuildFactory(TileId, FactoryKind),
    SurveyAt(TileId),
    Cancel(Planned),
    ToggleAutoSurvey,
    EndTurn,
    /// Debug: play this many turns in a row.
    Advance(u16),
    ToggleDebug,
    /// Open the encyclopedia at a page, or close it.
    Help(Option<Topic>),
    Save,
    Load,
}

/// Actions waiting to be handled this frame.
#[derive(Resource, Default)]
pub struct Actions(pub Vec<Action>);

/// Set when the map markers or the panels need rebuilding.
#[derive(Resource, Default)]
pub struct Dirty {
    pub markers: bool,
    pub panels: bool,
}

/// The client-side screens that are open; not saved.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Screens {
    pub help: Option<Topic>,
    pub debug: bool,
    /// A one-line notice for the top bar (saved, loaded, errors).
    pub notice: Option<&'static str>,
}

#[derive(Resource, Serialize, Deserialize)]
pub struct Game {
    pub sim: SimWorld,
    pub player: NationId,
    pub strategies: Vec<Strategy>,
    /// The budget the player has set for the coming turn.
    pub budget: Budget,
    /// The orders for this turn, still open to change.
    pub plan: Plan,
    #[serde(skip)]
    pub selected: Option<TileId>,
    /// Newest first.
    pub gazette: Vec<String>,
    /// The survey ministry moves the team when the player gives no order.
    pub auto_survey: bool,
    #[serde(skip)]
    pub screens: Screens,
}

impl Game {
    pub fn new(seed: u64) -> Self {
        let sim = SimWorld::new(SimConfig {
            seed,
            nations: NATIONS,
            end_year: CLIENT_END_YEAR,
            ..SimConfig::default()
        });
        let player = NationId(0);
        let budget = sim.nations()[0].budget;
        let mut game = Self {
            sim,
            player,
            // The rivals: one balanced, one industrial, then the others.
            strategies: vec![
                Strategy::Balanced,
                Strategy::Balanced,
                Strategy::Industrial,
                Strategy::TechRush,
                Strategy::SocialFirst,
            ],
            budget,
            plan: Plan::default(),
            selected: None,
            gazette: Vec::new(),
            auto_survey: true,
            screens: Screens::default(),
        };
        game.post(format!(
            "{}: {} looks to the future. Survey your land, build, research.",
            game.sim.year(),
            nation_name(player)
        ));
        game
    }

    fn post(&mut self, line: String) {
        self.gazette.insert(0, line);
        self.gazette.truncate(GAZETTE_LEN);
    }

    pub fn nation(&self) -> &strategy_core::Nation {
        &self.sim.nations()[usize::from(self.player.0)]
    }

    /// The player's survey team, if it has one.
    pub fn survey_team(&self) -> Option<strategy_core::Unit> {
        self.sim
            .units()
            .iter()
            .find(|u| u.owner == self.player && u.kind == UnitKind::SurveyTeam)
            .copied()
    }

    /// Whether a mine could go on this tile (owned, surveyed deposit, free).
    pub fn can_mine(&self, tile: TileId) -> bool {
        let owned = self
            .sim
            .map()
            .tile(tile)
            .is_some_and(|t| t.owner == Some(self.player));
        owned
            && matches!(
                self.sim.knowledge(self.player, tile),
                Knowledge::Deposit { .. }
            )
            && self.tile_is_free(tile)
    }

    /// Whether a factory could go on this tile (owned land, free).
    pub fn can_build_on(&self, tile: TileId) -> bool {
        self.sim
            .map()
            .tile(tile)
            .is_some_and(|t| t.owner == Some(self.player) && t.terrain.is_land())
            && self.tile_is_free(tile)
    }

    fn tile_is_free(&self, tile: TileId) -> bool {
        !self.sim.mines().iter().any(|m| m.tile == tile)
            && !self.sim.factories().iter().any(|f| f.tile == tile)
    }

    /// Treasury left once this turn's plan is paid for.
    pub fn treasury_left(&self) -> f64 {
        self.nation().treasury - self.plan.cost()
    }

    /// Handles one action: changes the plan, the selection or the screens,
    /// or ends the turn. Saving and loading are handled by the caller.
    pub fn apply(&mut self, action: Action) {
        match action {
            Action::Budget(share, delta) => {
                self.budget = adjust(self.budget, share, delta);
            }
            Action::Research(tech) => {
                let current = self.sim.tech(self.player).and_then(|t| t.focus);
                // Picking the current focus again just cancels a change.
                self.plan.research = (current != Some(tech)).then_some(tech);
            }
            Action::Pilot(tech) => {
                if !self.plan.pilots.contains(&tech) {
                    self.plan.pilots.push(tech);
                }
            }
            Action::Select(tile) => self.selected = tile,
            Action::BuildMine(tile) => self.plan.set_build(Build::Mine(tile)),
            Action::BuildFactory(tile, kind) => self.plan.set_build(Build::Factory(tile, kind)),
            Action::SurveyAt(tile) => {
                if self.survey_team().is_some() {
                    self.plan.survey = Some(tile);
                }
            }
            Action::Cancel(what) => self.plan.cancel(what),
            Action::ToggleAutoSurvey => self.auto_survey = !self.auto_survey,
            Action::EndTurn => self.end_turn(),
            Action::Advance(turns) => {
                for _ in 0..turns {
                    self.end_turn();
                }
            }
            Action::ToggleDebug => self.screens.debug = !self.screens.debug,
            Action::Help(topic) => self.screens.help = topic,
            Action::Save | Action::Load => {}
        }
    }

    /// Ends the year: the player's budget and trade assistant, the bots for
    /// everyone else, then the turn itself, and the gazette.
    pub fn end_turn(&mut self) {
        if self.sim.is_over() {
            return;
        }
        let p = self.player;
        let before: Vec<[u8; TechId::COUNT]> = self
            .sim
            .nations()
            .iter()
            .map(|n| TechId::ALL.map(|t| self.sim.trl(n.id, t)))
            .collect();
        self.sim.push_command(SimCommand::SetBudget {
            nation: p,
            budget: self.budget,
        });
        for c in self.plan.commands(&self.sim, p) {
            self.sim.push_command(c);
        }
        for c in bots::assist_trade(&self.sim, p) {
            self.sim.push_command(c);
        }
        if self.auto_survey && self.plan.survey.is_none() {
            for c in bots::assist_survey(&self.sim, p) {
                self.sim.push_command(c);
            }
        }
        self.plan = Plan::default();
        let strategies = self.strategies.clone();
        bots::play_turn_except(&mut self.sim, &strategies, Some(p));
        let year = self.sim.year();
        self.sim.end_turn();

        let mut lines = Vec::new();
        for (n, old) in self.sim.nations().iter().zip(&before) {
            for t in TechId::ALL {
                let (was, now) = (old[t.index()], self.sim.trl(n.id, t));
                if let Some(line) = milestone_line(year, nation_name(n.id), t, was, now) {
                    lines.push(line);
                }
            }
        }
        for e in self.sim.last_events() {
            lines.push(event_line(year, e));
        }
        if self.sim.is_over() {
            lines.push(outcome_line(&self.sim.outcome(), year));
        }
        for line in lines {
            self.post(line);
        }
    }
}

/// A gazette line when a nation passes TRL 3, 6 or 9 in a technology.
pub fn milestone_line(year: u16, nation: &str, tech: TechId, was: u8, now: u8) -> Option<String> {
    let name = tech.info().name;
    let crossed = |level: u8| was < level && now >= level;
    if crossed(9) {
        Some(format!("{year}: {nation} masters the {name} (TRL 9)."))
    } else if crossed(6) {
        Some(format!(
            "{year}: {nation}'s pilot proves the {name}: factories may follow."
        ))
    } else if crossed(3) {
        Some(format!(
            "{year}: {nation}'s laboratories demonstrate the {name}."
        ))
    } else {
        None
    }
}

pub fn event_line(year: u16, e: &Event) -> String {
    match *e {
        Event::Flood { nation, damage } => format!(
            "{year}: Floods in {}: {:.1}% of output lost.",
            nation_name(nation),
            100.0 * damage
        ),
        Event::ShortageStarted(s) => format!(
            "{year}: {:?} shortage! {}'s mines stand still until {}.",
            s.resource,
            nation_name(s.supplier),
            s.until
        ),
        Event::EmbargoStarted(e) => format!(
            "{year}: {} embargoes {}{}.",
            nation_name(e.by),
            nation_name(e.on),
            e.until.map_or(String::new(), |u| format!(" until {u}"))
        ),
        Event::Flourished { nation } => {
            format!("{year}: {} flourishes!", nation_name(nation))
        }
        Event::Collapsed { nation } => {
            format!(
                "{year}: {} collapses after years of uprising.",
                nation_name(nation)
            )
        }
        Event::ClimateCollapse => format!("{year}: The climate tips. Everyone has lost."),
    }
}

pub fn outcome_line(outcome: &Outcome, year: u16) -> String {
    match outcome {
        Outcome::Ongoing => String::new(),
        Outcome::ClimateCollapse { year } => {
            format!("{year}: GAME OVER: climate collapse.")
        }
        Outcome::SharedWin { winners } => {
            let names: Vec<_> = winners.iter().map(|&n| nation_name(n)).collect();
            format!("{year}: The world wins together: {}.", names.join(", "))
        }
        Outcome::TimeRanOut => {
            format!("{year}: The era ends without a shared win. See the contribution scores.")
        }
    }
}

pub fn factory_name(kind: FactoryKind) -> &'static str {
    match kind {
        FactoryKind::IronWorks => "iron works",
        FactoryKind::WireMill => "wire mill",
        FactoryKind::CellWorks => "cell works",
        FactoryKind::TelegraphWorks => "telegraph works",
        FactoryKind::SteelWorks => "steel works",
        FactoryKind::LeadAcidWorks => "lead-acid works",
        FactoryKind::NickelIronWorks => "nickel-iron works",
        FactoryKind::TelephoneWorks => "telephone works",
        FactoryKind::RadioWorks => "radio works",
    }
}

/// Applies the queued actions, then marks what needs redrawing.
pub fn handle_actions(
    mut actions: ResMut<Actions>,
    mut game: ResMut<Game>,
    mut dirty: ResMut<Dirty>,
) {
    if actions.0.is_empty() {
        return;
    }
    for action in std::mem::take(&mut actions.0) {
        game.screens.notice = None;
        match action {
            Action::EndTurn | Action::Advance(_) => {
                dirty.markers = true;
                game.apply(action);
                // Autosave at the start of every new turn.
                if let Err(e) = crate::save::write(&game, crate::save::AUTOSAVE) {
                    warn!("autosave failed: {e}");
                }
            }
            Action::Save => {
                game.screens.notice =
                    Some(match crate::save::write(&game, crate::save::QUICKSAVE) {
                        Ok(()) => "Game saved.",
                        Err(e) => {
                            warn!("save failed: {e}");
                            "Saving failed (see the log)."
                        }
                    });
            }
            Action::Load => {
                let screens = game.screens;
                match crate::save::read(crate::save::QUICKSAVE) {
                    Ok(loaded) => {
                        *game = loaded;
                        game.screens = Screens {
                            notice: Some("Game loaded."),
                            ..screens
                        };
                        dirty.markers = true;
                    }
                    Err(e) => {
                        warn!("load failed: {e}");
                        game.screens.notice = Some("No readable quick-save yet.");
                    }
                }
            }
            _ => game.apply(action),
        }
    }
    dirty.panels = true;
}

/// Enter or Space ends the turn; F1 help, F3 debug, F5 save, F9 load,
/// Escape closes the encyclopedia.
pub fn turn_hotkeys(
    keys: Res<ButtonInput<KeyCode>>,
    game: Res<Game>,
    mut actions: ResMut<Actions>,
) {
    let mut push = |a| actions.0.push(a);
    if keys.just_pressed(KeyCode::Enter) || keys.just_pressed(KeyCode::Space) {
        push(Action::EndTurn);
    }
    if keys.just_pressed(KeyCode::F1) {
        let open = game.screens.help.is_some();
        push(Action::Help((!open).then_some(Topic::HowToPlay)));
    }
    if keys.just_pressed(KeyCode::Escape) && game.screens.help.is_some() {
        push(Action::Help(None));
    }
    if keys.just_pressed(KeyCode::F3) {
        push(Action::ToggleDebug);
    }
    if keys.just_pressed(KeyCode::F5) {
        push(Action::Save);
    }
    if keys.just_pressed(KeyCode::F9) {
        push(Action::Load);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn budget_buttons_keep_the_total_at_one() {
        let mut b = Budget::EVEN;
        for (s, d) in [
            (Share::Green, BUDGET_STEP),
            (Share::Research, -BUDGET_STEP),
            (Share::Social, 1.0),
            (Share::Social, -1.0),
        ] {
            b = adjust(b, s, d);
            let total = b.research + b.social + b.industry + b.green;
            assert!((total - 1.0).abs() < 1e-9, "{b:?}");
        }
        let up = adjust(Budget::EVEN, Share::Green, BUDGET_STEP);
        assert!((up.green - 0.30).abs() < 1e-9);
        assert!((up.research - 0.70 / 3.0).abs() < 1e-9);
    }

    #[test]
    fn the_gazette_reports_each_trl_milestone_once() {
        let t = TechId::Bessemer;
        assert!(milestone_line(1860, "Avalen", t, 2, 3).is_some());
        assert!(milestone_line(1860, "Avalen", t, 3, 3).is_none());
        assert!(milestone_line(1860, "Avalen", t, 5, 6).is_some_and(|l| l.contains("pilot")));
        assert!(milestone_line(1860, "Avalen", t, 8, 9).is_some_and(|l| l.contains("TRL 9")));
    }

    #[test]
    fn the_survey_team_goes_where_it_is_sent_and_surveys() {
        let mut game = Game::new(7);
        let team = game.survey_team().map(|u| u.at);
        let map = game.sim.map();
        let start = team.unwrap_or(TileId(0));
        let target = map
            .tile_ids()
            .find(|&t| map.distance(start, t) == 2 && map.connected(start, t))
            .unwrap_or(start);
        game.apply(Action::ToggleAutoSurvey);
        assert!(!game.auto_survey);
        game.apply(Action::ToggleAutoSurvey);
        // A manual order wins over the ministry for this turn.
        game.apply(Action::SurveyAt(target));
        game.apply(Action::EndTurn);
        assert_eq!(game.survey_team().map(|u| u.at), Some(target));
        assert_ne!(game.sim.knowledge(game.player, target), Knowledge::Unknown);
    }

    #[test]
    fn a_turn_runs_the_player_order_and_the_bots_until_1950() {
        let mut game = Game::new(3);
        let known = game.sim.discoveries(game.player).len();
        game.apply(Action::Budget(Share::Green, BUDGET_STEP));
        let green = game.budget.green;
        game.apply(Action::Research(TechId::Bessemer));
        game.apply(Action::EndTurn);
        assert_eq!(game.sim.year(), 1851);
        assert!((game.nation().budget.green - green).abs() < 1e-9);
        assert_eq!(
            game.sim.tech(game.player).and_then(|t| t.focus),
            Some(TechId::Bessemer)
        );
        assert!(game.plan.is_empty());
        while !game.sim.is_over() {
            game.apply(Action::EndTurn);
        }
        assert_eq!(game.sim.year(), CLIENT_END_YEAR);
        // Rivals built things; the player, who did nothing, didn't.
        assert!(game.sim.factories().iter().any(|f| f.owner != game.player));
        assert!(!game.gazette.is_empty());
        // The survey ministry explored on the player's behalf.
        assert!(game.sim.discoveries(game.player).len() > known);
        game.apply(Action::EndTurn);
        assert_eq!(game.sim.year(), CLIENT_END_YEAR, "no turns after the end");
    }

    #[test]
    fn a_research_choice_can_be_changed_or_cancelled_before_the_turn_ends() {
        let mut game = Game::new(4);
        let before = game.sim.tech(game.player).and_then(|t| t.focus);
        game.apply(Action::Research(TechId::Bessemer));
        game.apply(Action::Research(TechId::LeadAcid));
        assert_eq!(game.plan.research, Some(TechId::LeadAcid), "replaced");
        game.apply(Action::Cancel(Planned::Research));
        assert_eq!(game.plan.research, None);
        game.apply(Action::EndTurn);
        assert_eq!(
            game.sim.tech(game.player).and_then(|t| t.focus),
            before,
            "a cancelled choice never reaches the simulation"
        );
    }

    #[test]
    fn repeated_survey_and_build_orders_replace_each_other() {
        let mut game = Game::new(5);
        let tiles: Vec<TileId> = game.sim.map().tile_ids().take(3).collect();
        for &t in &tiles {
            game.apply(Action::SurveyAt(t));
        }
        assert_eq!(game.plan.survey, Some(tiles[2]), "one survey order only");
        game.apply(Action::BuildMine(tiles[0]));
        game.apply(Action::BuildFactory(tiles[0], FactoryKind::IronWorks));
        game.apply(Action::BuildFactory(tiles[1], FactoryKind::IronWorks));
        assert_eq!(game.plan.builds.len(), 2, "one build per tile");
        assert_eq!(
            game.plan.build_on(tiles[0]),
            Some(Build::Factory(tiles[0], FactoryKind::IronWorks))
        );
        assert!((game.plan.cost() - 2.0 * FactoryKind::IronWorks.build_cost()).abs() < 1e-9);
        game.apply(Action::Pilot(TechId::Bessemer));
        game.apply(Action::Pilot(TechId::Bessemer));
        assert_eq!(game.plan.pilots, vec![TechId::Bessemer]);
        game.apply(Action::Cancel(Planned::Build(0)));
        game.apply(Action::Cancel(Planned::Pilot(TechId::Bessemer)));
        game.apply(Action::Cancel(Planned::Survey));
        assert_eq!(game.plan.builds.len(), 1);
        assert!(game.plan.pilots.is_empty() && game.plan.survey.is_none());
    }

    #[test]
    fn the_debug_menu_plays_several_years_at_once() {
        let mut game = Game::new(6);
        game.apply(Action::Advance(10));
        assert_eq!(game.sim.year(), 1860);
        game.apply(Action::Advance(500));
        assert_eq!(game.sim.year(), CLIENT_END_YEAR);
    }
}
