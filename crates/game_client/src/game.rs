//! The player's side of a game: the actions panels and the map produce,
//! turned into `SimCommand`s, the turn loop with the bots, and the gazette.
//!
//! The client never changes the simulation directly: every action pushes a
//! command, and the next end of turn applies it.

use bevy::prelude::*;
use strategy_core::bots::{self, Strategy};
use strategy_core::{
    Budget, Event, FactoryKind, Knowledge, NationId, Outcome, SimCommand, SimConfig, SimWorld,
    TechId, TileId, UnitKind,
};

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
    ToggleAutoSurvey,
    EndTurn,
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

#[derive(Resource)]
pub struct Game {
    pub sim: SimWorld,
    pub player: NationId,
    pub strategies: Vec<Strategy>,
    /// The budget the player has set for the coming turn.
    pub budget: Budget,
    /// What the player has ordered this turn, for the panel.
    pub orders: Vec<String>,
    pub selected: Option<TileId>,
    /// Newest first.
    pub gazette: Vec<String>,
    /// The survey ministry moves the team when the player gives no order.
    pub auto_survey: bool,
    /// The player sent the team somewhere this turn.
    manual_survey: bool,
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
            orders: Vec::new(),
            selected: None,
            gazette: Vec::new(),
            auto_survey: true,
            manual_survey: false,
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

    /// Handles one action: queues commands, changes the selection, or ends
    /// the turn.
    pub fn apply(&mut self, action: Action) {
        let p = self.player;
        match action {
            Action::Budget(share, delta) => {
                self.budget = adjust(self.budget, share, delta);
            }
            Action::Research(tech) => {
                self.sim.push_command(SimCommand::SetResearch {
                    nation: p,
                    tech: Some(tech),
                });
                self.orders.push(format!("Research {}", tech.info().name));
            }
            Action::Pilot(tech) => {
                self.sim
                    .push_command(SimCommand::BuildPilot { nation: p, tech });
                self.orders
                    .push(format!("Pilot plant: {}", tech.info().name));
            }
            Action::Select(tile) => self.selected = tile,
            Action::BuildMine(tile) => {
                self.sim
                    .push_command(SimCommand::BuildMine { nation: p, tile });
                self.orders.push("Open a mine".into());
            }
            Action::BuildFactory(tile, kind) => {
                self.sim.push_command(SimCommand::BuildFactory {
                    nation: p,
                    tile,
                    kind,
                });
                self.orders.push(format!("Build {}", factory_name(kind)));
            }
            Action::SurveyAt(tile) => {
                if let Some(unit) = self.survey_team() {
                    self.sim.push_command(SimCommand::MoveUnit {
                        nation: p,
                        unit: unit.id,
                        to: tile,
                    });
                    self.sim.push_command(SimCommand::Survey {
                        nation: p,
                        unit: unit.id,
                    });
                    self.orders.push("Survey team: move and survey".into());
                    self.manual_survey = true;
                }
            }
            Action::ToggleAutoSurvey => self.auto_survey = !self.auto_survey,
            Action::EndTurn => self.end_turn(),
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
        for c in bots::assist_trade(&self.sim, p) {
            self.sim.push_command(c);
        }
        if self.auto_survey && !self.manual_survey {
            for c in bots::assist_survey(&self.sim, p) {
                self.sim.push_command(c);
            }
        }
        self.manual_survey = false;
        let strategies = self.strategies.clone();
        bots::play_turn_except(&mut self.sim, &strategies, Some(p));
        let year = self.sim.year();
        self.sim.end_turn();
        self.orders.clear();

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
        if action == Action::EndTurn {
            dirty.markers = true;
        }
        game.apply(action);
    }
    dirty.panels = true;
}

/// Enter or Space ends the turn.
pub fn turn_hotkeys(keys: Res<ButtonInput<KeyCode>>, mut actions: ResMut<Actions>) {
    if keys.just_pressed(KeyCode::Enter) || keys.just_pressed(KeyCode::Space) {
        actions.0.push(Action::EndTurn);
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
        assert!(game.orders.is_empty());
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
}
