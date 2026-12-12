//! The panels: your nation and the turn button, the budget, research and
//! pilot plants, this year's orders and the selected tile (left); the supply
//! chain, rivals and the gazette (right); a top bar with help, save, load and
//! debug; the encyclopedia and the debug menu as overlays. Panels are rebuilt
//! whenever something changes.

use bevy::picking::events::PointerClick;
use bevy::prelude::*;
use strategy_core::commons::{FLOURISHING_TURNS, flood_risk};
use strategy_core::survey::SURVEY_RADIUS;
use strategy_core::{FactoryKind, Good, Knowledge, Outcome, TechId};

use crate::game::{
    Action, Actions, BUDGET_STEP, Build, Dirty, Game, Planned, Share, factory_name, nation_name,
};
use crate::help::Topic;
use crate::{fonts, icons};

const PANEL: Color = Color::srgba(0.10, 0.10, 0.09, 0.88);
const OVERLAY: Color = Color::srgba(0.12, 0.11, 0.10, 0.97);
const BUTTON: Color = Color::srgb(0.27, 0.29, 0.27);
const BUTTON_ON: Color = Color::srgb(0.45, 0.36, 0.20);
const BUTTON_OFF: Color = Color::srgb(0.18, 0.18, 0.17);
const ACCENT: Color = Color::srgb(0.82, 0.62, 0.30);
const TEXT: Color = Color::srgb(0.93, 0.91, 0.86);
const DIM: Color = Color::srgb(0.66, 0.64, 0.60);
const HEAD: Color = Color::srgb(0.96, 0.80, 0.55);
const LEFT_WIDTH: f32 = 390.0;
const RIGHT_WIDTH: f32 = 390.0;

#[derive(Component)]
pub struct LeftPanel;

#[derive(Component)]
pub struct RightPanel;

#[derive(Component)]
pub struct TopBar;

/// The encyclopedia or the debug menu, over the map.
#[derive(Component)]
pub struct Overlay;

pub fn spawn_panels(mut commands: Commands, mut dirty: ResMut<Dirty>) {
    let column = |left: bool| Node {
        position_type: PositionType::Absolute,
        left: if left { Val::Px(8.0) } else { Val::Auto },
        right: if left { Val::Auto } else { Val::Px(8.0) },
        top: Val::Px(8.0),
        width: Val::Px(if left { LEFT_WIDTH } else { RIGHT_WIDTH }),
        max_height: Val::Percent(97.0),
        padding: UiRect::all(Val::Px(10.0)),
        row_gap: Val::Px(4.0),
        flex_direction: FlexDirection::Column,
        overflow: Overflow::clip(),
        ..default()
    };
    commands.spawn((LeftPanel, column(true), BackgroundColor(PANEL)));
    commands.spawn((RightPanel, column(false), BackgroundColor(PANEL)));
    commands.spawn((
        TopBar,
        Node {
            position_type: PositionType::Absolute,
            left: Val::Px(LEFT_WIDTH + 16.0),
            top: Val::Px(8.0),
            padding: UiRect::all(Val::Px(6.0)),
            column_gap: Val::Px(4.0),
            flex_direction: FlexDirection::Row,
            align_items: AlignItems::Center,
            ..default()
        },
        BackgroundColor(PANEL),
    ));
    commands.spawn((
        Overlay,
        Node {
            position_type: PositionType::Absolute,
            left: Val::Px(LEFT_WIDTH + 16.0),
            right: Val::Px(RIGHT_WIDTH + 16.0),
            top: Val::Px(52.0),
            max_height: Val::Percent(90.0),
            padding: UiRect::all(Val::Px(14.0)),
            column_gap: Val::Px(14.0),
            flex_direction: FlexDirection::Row,
            overflow: Overflow::clip(),
            display: Display::None,
            ..default()
        },
        BackgroundColor(OVERLAY),
    ));
    dirty.panels = true;
}

fn styled(s: impl Into<String>, size: f32, color: Color, bold: bool) -> impl Bundle {
    (
        Text::new(s.into()),
        TextFont {
            font: if bold {
                fonts::bold()
            } else {
                fonts::regular()
            },
            font_size: size.into(),
            ..default()
        },
        TextColor(color),
    )
}

fn text(s: impl Into<String>, size: f32, color: Color) -> impl Bundle {
    styled(s, size, color, false)
}

fn heading(p: &mut ChildSpawnerCommands, s: impl Into<String>) {
    p.spawn((
        Node {
            margin: UiRect::top(Val::Px(8.0)),
            ..default()
        },
        children![styled(s, 16.0, HEAD, true)],
    ));
}

fn line(p: &mut ChildSpawnerCommands, s: impl Into<String>) {
    p.spawn(text(s, 13.0, TEXT));
}

fn dim(p: &mut ChildSpawnerCommands, s: impl Into<String>) {
    p.spawn(text(s, 12.0, DIM));
}

fn button_with(
    p: &mut ChildSpawnerCommands,
    label: impl Into<String>,
    action: Option<Action>,
    colour: Color,
) {
    let node = Node {
        padding: UiRect::axes(Val::Px(7.0), Val::Px(3.0)),
        margin: UiRect::right(Val::Px(4.0)),
        ..default()
    };
    match action {
        Some(a) => {
            p.spawn((
                node,
                BackgroundColor(colour),
                children![text(label, 13.0, TEXT)],
            ))
            .observe(move |_: On<PointerClick>, mut actions: ResMut<Actions>| {
                actions.0.push(a);
            });
        }
        None => {
            p.spawn((
                node,
                BackgroundColor(BUTTON_OFF),
                children![text(label, 13.0, DIM)],
            ));
        }
    }
}

/// A button that queues `action` when clicked, or a greyed-out label when
/// `action` is `None`.
fn button(p: &mut ChildSpawnerCommands, label: impl Into<String>, action: Option<Action>) {
    button_with(p, label, action, BUTTON);
}

/// A small book button that opens the encyclopedia at `topic`.
fn info(p: &mut ChildSpawnerCommands, topic: Topic) {
    button_with(p, icons::HELP, Some(Action::Help(Some(topic))), BUTTON_OFF);
}

fn row(p: &mut ChildSpawnerCommands, build: impl FnOnce(&mut ChildSpawnerCommands)) {
    p.spawn(Node {
        flex_direction: FlexDirection::Row,
        flex_wrap: FlexWrap::Wrap,
        align_items: AlignItems::Center,
        row_gap: Val::Px(3.0),
        ..default()
    })
    .with_children(build);
}

/// A heading with an encyclopedia button.
fn heading_info(p: &mut ChildSpawnerCommands, s: impl Into<String>, topic: Topic) {
    let s = s.into();
    p.spawn(Node {
        flex_direction: FlexDirection::Row,
        align_items: AlignItems::Center,
        column_gap: Val::Px(6.0),
        margin: UiRect::top(Val::Px(8.0)),
        ..default()
    })
    .with_children(|r| {
        r.spawn(styled(s, 16.0, HEAD, true));
        info(r, topic);
    });
}

/// A stat line with an encyclopedia button at its end.
fn line_info(p: &mut ChildSpawnerCommands, s: impl Into<String>, topic: Topic) {
    let s = s.into();
    row(p, |r| {
        r.spawn((
            Node {
                margin: UiRect::right(Val::Px(6.0)),
                ..default()
            },
            children![text(s, 13.0, TEXT)],
        ));
        info(r, topic);
    });
}

#[allow(clippy::too_many_arguments)]
pub fn rebuild_panels(
    mut commands: Commands,
    mut dirty: ResMut<Dirty>,
    game: Res<Game>,
    left: Query<Entity, With<LeftPanel>>,
    right: Query<Entity, With<RightPanel>>,
    top: Query<Entity, With<TopBar>>,
    mut overlay: Query<(Entity, &mut Node), With<Overlay>>,
) {
    if !dirty.panels {
        return;
    }
    dirty.panels = false;
    for e in &left {
        commands.entity(e).despawn_related::<Children>();
        commands.entity(e).with_children(|p| left_panel(p, &game));
    }
    for e in &right {
        commands.entity(e).despawn_related::<Children>();
        commands.entity(e).with_children(|p| right_panel(p, &game));
    }
    for e in &top {
        commands.entity(e).despawn_related::<Children>();
        commands.entity(e).with_children(|p| top_bar(p, &game));
    }
    for (e, mut node) in &mut overlay {
        commands.entity(e).despawn_related::<Children>();
        let open = game.screens.help.is_some() || game.screens.debug;
        node.display = if open { Display::Flex } else { Display::None };
        if let Some(topic) = game.screens.help {
            commands.entity(e).with_children(|p| encyclopedia(p, topic));
        } else if game.screens.debug {
            commands.entity(e).with_children(|p| debug_menu(p, &game));
        }
    }
}

fn top_bar(p: &mut ChildSpawnerCommands, game: &Game) {
    let s = &game.screens;
    let help = if s.help.is_some() {
        Action::Help(None)
    } else {
        Action::Help(Some(Topic::HowToPlay))
    };
    let on = |b: bool| if b { BUTTON_ON } else { BUTTON };
    button_with(
        p,
        format!("{} Help (F1)", icons::HELP),
        Some(help),
        on(s.help.is_some()),
    );
    button(p, format!("{} Save (F5)", icons::SAVE), Some(Action::Save));
    button(p, format!("{} Load (F9)", icons::LOAD), Some(Action::Load));
    button_with(
        p,
        format!("{} Debug (F3)", icons::DEBUG),
        Some(Action::ToggleDebug),
        on(s.debug),
    );
    if let Some(n) = s.notice {
        p.spawn(text(n, 13.0, ACCENT));
    }
}

fn encyclopedia(p: &mut ChildSpawnerCommands, current: Topic) {
    p.spawn(Node {
        flex_direction: FlexDirection::Column,
        row_gap: Val::Px(2.0),
        min_width: Val::Px(230.0),
        ..default()
    })
    .with_children(|list| {
        list.spawn(styled("Encyclopedia", 18.0, HEAD, true));
        for t in Topic::all() {
            let colour = if t == current { BUTTON_ON } else { BUTTON_OFF };
            button_with(list, t.title(), Some(Action::Help(Some(t))), colour);
        }
    });
    p.spawn(Node {
        flex_direction: FlexDirection::Column,
        row_gap: Val::Px(10.0),
        flex_grow: 1.0,
        flex_shrink: 1.0,
        ..default()
    })
    .with_children(|page| {
        row(page, |r| {
            r.spawn((
                Node {
                    flex_grow: 1.0,
                    ..default()
                },
                children![styled(current.title(), 22.0, HEAD, true)],
            ));
            button(
                r,
                format!("{} Close (Esc)", icons::CANCEL),
                Some(Action::Help(None)),
            );
        });
        for para in current.body().split("\n\n") {
            page.spawn(text(para, 15.0, TEXT));
        }
    });
}

fn debug_menu(p: &mut ChildSpawnerCommands, game: &Game) {
    p.spawn(Node {
        flex_direction: FlexDirection::Column,
        row_gap: Val::Px(8.0),
        ..default()
    })
    .with_children(|c| {
        c.spawn(styled(format!("{} Debug", icons::DEBUG), 18.0, HEAD, true));
        dim(
            c,
            "Plays years in a row: your budget and plan apply to the first one, \
             then your ministries (trade, auto-survey) carry on alone.",
        );
        let over = game.sim.is_over();
        row(c, |r| {
            for n in [1u16, 5, 10, 25] {
                let label = format!("{} +{n} years", icons::FAST);
                button(r, label, (!over).then_some(Action::Advance(n)));
            }
            button(
                r,
                format!("{} to the end", icons::FAST),
                (!over).then_some(Action::Advance(u16::MAX)),
            );
        });
        dim(
            c,
            format!(
                "State hash {:016x}. Saves go to {}",
                game.sim.state_hash(),
                crate::save::folder().display()
            ),
        );
        row(c, |r| {
            button(
                r,
                format!("{} Close (F3)", icons::CANCEL),
                Some(Action::ToggleDebug),
            );
        });
    });
}

fn left_panel(p: &mut ChildSpawnerCommands, game: &Game) {
    let sim = &game.sim;
    let n = game.nation();
    let soc = n.society;
    let st = n.standing;
    let warming = sim.commons().warming;

    p.spawn(styled(
        format!("{}  -  {}", nation_name(game.player), sim.year()),
        22.0,
        HEAD,
        true,
    ));
    line(
        p,
        format!(
            "{} Treasury {:.0}   {} Output/person {:.2}   {} {:.1}M",
            icons::TREASURY,
            n.treasury,
            icons::OUTPUT,
            n.output_per_person,
            icons::PEOPLE,
            n.population
        ),
    );
    line_info(
        p,
        format!(
            "{} Needs met {:.0}%   {} Trust {:.2}   {} {}",
            icons::NEEDS,
            100.0 * soc.mean_coverage(),
            icons::TRUST,
            soc.trust,
            icons::UNREST,
            soc.level.name()
        ),
        Topic::Society,
    );
    line_info(
        p,
        format!(
            "{} Inequality (Gini) {:.2}  (0 = equal, 1 = extreme)",
            icons::INEQUALITY,
            soc.gini()
        ),
        Topic::Gini,
    );
    line_info(
        p,
        format!(
            "{} Warming {:.2}°C  {} Floods {:.0}%/yr  {} Clean {:.0}%",
            icons::WARMING,
            warming,
            icons::FLOOD,
            100.0 * flood_risk(warming, st.exposure),
            icons::CLEAN,
            100.0 * st.clean_share
        ),
        Topic::Climate,
    );
    let flourishing = match st.flourished {
        Some(y) => format!("{} Flourished in {y}!", icons::FLOURISH),
        None => format!(
            "{} Flourishing streak {}/{}",
            icons::FLOURISH,
            st.streak,
            FLOURISHING_TURNS
        ),
    };
    line_info(
        p,
        format!(
            "{flourishing}   {} Contribution {:.0}",
            icons::SCORE,
            st.contribution
        ),
        Topic::Victory,
    );
    if sim.is_over() {
        p.spawn(text(
            crate::game::outcome_line(&sim.outcome(), sim.year()),
            15.0,
            ACCENT,
        ));
    } else {
        row(p, |r| {
            button_with(
                r,
                format!("{} End turn (Enter)", icons::DONE),
                Some(Action::EndTurn),
                BUTTON_ON,
            );
        });
    }

    heading_info(p, "Budget", Topic::HowToPlay);
    for share in Share::ALL {
        let v = share.get(&game.budget);
        row(p, |r| {
            r.spawn((
                Node {
                    width: Val::Px(150.0),
                    ..default()
                },
                children![text(
                    format!(
                        "{} {} {:>3.0}%",
                        icons::budget(share),
                        share.label(),
                        100.0 * v
                    ),
                    13.0,
                    TEXT
                )],
            ));
            button(r, " - ", Some(Action::Budget(share, -BUDGET_STEP)));
            button(r, " + ", Some(Action::Budget(share, BUDGET_STEP)));
        });
    }

    heading_info(p, format!("{} Research", icons::RESEARCH), Topic::Research);
    let Some(tech) = sim.tech(game.player) else {
        return;
    };
    match tech.focus {
        Some(f) => {
            let prog = tech.get(f);
            let step = f.info().lab_cost / 3.0;
            dim(
                p,
                format!(
                    "Lab: {} {} (TRL {}, {:.0}% to next)",
                    icons::tech(f),
                    f.info().name,
                    prog.trl,
                    100.0 * prog.progress / step.max(1e-9)
                ),
            );
        }
        None => dim(p, "Lab idle: pick a technology."),
    }
    let chosen = game.plan.research.or(tech.focus);
    row(p, |r| {
        for t in TechId::ALL.into_iter().filter(|&t| tech.can_research(t)) {
            let label = format!(
                "{} {} ({:.0})",
                icons::tech(t),
                t.info().name,
                t.info().lab_cost
            );
            let colour = if chosen == Some(t) { BUTTON_ON } else { BUTTON };
            button_with(r, label, Some(Action::Research(t)), colour);
        }
    });
    let left = game.treasury_left();
    for t in TechId::ALL {
        let prog = tech.get(t);
        if prog.trl == 3 && !prog.pilot && !game.plan.pilots.contains(&t) {
            let cost = t.info().pilot_cost;
            let action = (left >= cost).then_some(Action::Pilot(t));
            row(p, |r| {
                button(
                    r,
                    format!(
                        "{} Build pilot: {} ({cost:.0})",
                        icons::PILOT,
                        t.info().name
                    ),
                    action,
                );
                info(r, Topic::Trl);
            });
        }
    }
    let status: Vec<String> = TechId::ALL
        .into_iter()
        .filter(|t| !TechId::STARTING.contains(t))
        .map(|t| {
            let prog = tech.get(t);
            let pilot = if prog.pilot { " pilot" } else { "" };
            format!("{}{} {}{pilot}", icons::tech(t), short(t), prog.trl)
        })
        .collect();
    dim(p, format!("TRL: {}", status.join(", ")));

    orders(p, game);

    row(p, |r| {
        let label = if game.auto_survey {
            format!("{} Auto-survey: on", icons::SURVEY)
        } else {
            format!("{} Auto-survey: off", icons::SURVEY)
        };
        button(r, label, Some(Action::ToggleAutoSurvey));
        info(r, Topic::Survey);
    });

    selected_tile(p, game);
}

/// This year's plan, each line with a cancel button.
fn orders(p: &mut ChildSpawnerCommands, game: &Game) {
    let plan = &game.plan;
    if plan.is_empty() {
        return;
    }
    let cost = plan.cost();
    if cost > 0.0 {
        heading(
            p,
            format!("Orders this year ({} {cost:.0})", icons::TREASURY),
        );
    } else {
        heading(p, "Orders this year");
    }
    let mut item = |label: String, what: Planned| {
        row(p, |r| {
            button_with(r, icons::CANCEL, Some(Action::Cancel(what)), BUTTON_OFF);
            r.spawn(text(label, 13.0, TEXT));
        });
    };
    if let Some(t) = plan.research {
        item(
            format!("{} Switch research to {}", icons::RESEARCH, t.info().name),
            Planned::Research,
        );
    }
    if let Some(tile) = plan.survey {
        let at = game
            .sim
            .map()
            .tile(tile)
            .map(|t| t.hex.to_offset())
            .unwrap_or_default();
        item(
            format!("{} Survey team to {},{}", icons::SURVEY, at.0, at.1),
            Planned::Survey,
        );
    }
    for &t in &plan.pilots {
        item(
            format!("{} Pilot plant: {}", icons::PILOT, t.info().name),
            Planned::Pilot(t),
        );
    }
    for (i, b) in plan.builds.iter().enumerate() {
        let label = match *b {
            Build::Mine(_) => format!("{} Open a mine", icons::MINE),
            Build::Factory(_, k) => format!("{} Build {}", icons::factory(k), factory_name(k)),
        };
        item(label, Planned::Build(i));
    }
}

fn selected_tile(p: &mut ChildSpawnerCommands, game: &Game) {
    let sim = &game.sim;
    heading_info(p, "Selected tile", Topic::Map);
    let Some(tile_id) = game.selected else {
        dim(p, "Click a tile on the map.");
        return;
    };
    let Some(tile) = sim.map().tile(tile_id) else {
        return;
    };
    let (col, rowi) = tile.hex.to_offset();
    let owner = tile.owner.map_or("nobody", nation_name);
    line(
        p,
        format!(
            "{} {:?} at {col},{rowi}, held by {owner}",
            icons::terrain(tile.terrain),
            tile.terrain
        ),
    );
    if tile.terrain.is_land() {
        let known = match sim.knowledge(game.player, tile_id) {
            Knowledge::Unknown => format!(
                "Not surveyed yet (hazy on the map). A survey team reveals its \
                 tile and those within {SURVEY_RADIUS}."
            ),
            Knowledge::Empty => "Surveyed: nothing worth mining below.".to_string(),
            Knowledge::Deposit {
                resource,
                low,
                high,
            } => format!(
                "{} {resource:?} deposit, {low:.0} to {high:.0} units",
                icons::resource(resource)
            ),
        };
        dim(p, known);
    }
    if let Some(m) = sim.mines().iter().find(|m| m.tile == tile_id) {
        dim(
            p,
            format!("{} Mine of {}", icons::MINE, nation_name(m.owner)),
        );
    }
    if let Some(f) = sim.factories().iter().find(|f| f.tile == tile_id) {
        dim(
            p,
            format!(
                "{} {} of {} ({:.0}% busy)",
                icons::factory(f.kind),
                factory_name(f.kind),
                nation_name(f.owner),
                100.0 * f.last_runs
            ),
        );
    }
    let team = game.survey_team();
    let reachable = team.is_some_and(|u| sim.map().connected(u.at, tile_id));
    let planned = game.plan.build_on(tile_id);
    let left = game.treasury_left() + planned.map_or(0.0, Build::cost);
    row(p, |r| {
        let sent = game.plan.survey == Some(tile_id);
        let label = if sent {
            format!("{} Survey team sent here", icons::SURVEY)
        } else {
            format!("{} Send survey team", icons::SURVEY)
        };
        button(
            r,
            label,
            (reachable && !sent).then_some(Action::SurveyAt(tile_id)),
        );
        if game.can_mine(tile_id) && planned != Some(Build::Mine(tile_id)) {
            button(
                r,
                format!("{} Open mine", icons::MINE),
                Some(Action::BuildMine(tile_id)),
            );
        }
    });
    if game.can_build_on(tile_id) {
        let Some(tech) = sim.tech(game.player) else {
            return;
        };
        dim(p, format!("{} Build a factory:", icons::BUILD));
        row(p, |r| {
            for kind in FactoryKind::ALL.into_iter().filter(|&k| tech.allows(k)) {
                let cost = kind.build_cost();
                let here = planned == Some(Build::Factory(tile_id, kind));
                let action = (left >= cost && !here).then_some(Action::BuildFactory(tile_id, kind));
                button(
                    r,
                    format!(
                        "{} {} ({cost:.0})",
                        icons::factory(kind),
                        factory_name(kind)
                    ),
                    action,
                );
            }
        });
    }
}

fn short(t: TechId) -> &'static str {
    match t {
        TechId::DaniellCell => "Daniell",
        TechId::LeadAcid => "Lead-acid",
        TechId::NickelIron => "Ni-Fe",
        TechId::Puddling => "Puddling",
        TechId::Bessemer => "Bessemer",
        TechId::OpenHearth => "Open hearth",
        TechId::Telegraph => "Telegraph",
        TechId::Telephone => "Telephone",
        TechId::Radio => "Radio",
    }
}

fn right_panel(p: &mut ChildSpawnerCommands, game: &Game) {
    let sim = &game.sim;
    let n = game.nation();

    heading_info(
        p,
        format!("{} Supply chain", icons::OUTPUT),
        Topic::Factories,
    );
    let stock: Vec<String> = Good::ALL
        .into_iter()
        .filter(|g| n.stock[g.index()] >= 0.05)
        .map(|g| format!("{}{:.1}", icons::good(g), n.stock[g.index()]))
        .collect();
    if stock.is_empty() {
        dim(p, "Nothing in stock yet: open mines.");
    } else {
        line(p, stock.join("  "));
    }
    for kind in FactoryKind::ALL {
        let mine: Vec<_> = sim
            .factories()
            .iter()
            .filter(|f| f.owner == game.player && f.kind == kind)
            .collect();
        if mine.is_empty() {
            continue;
        }
        let idle = mine.iter().filter(|f| f.last_runs < 0.5).count();
        let short: Vec<String> = kind
            .recipe()
            .inputs
            .iter()
            .filter(|(g, q)| n.stock[g.index()] < *q)
            .map(|(g, _)| format!("{} {}", icons::good(*g), icons::good_name(*g)))
            .collect();
        let mut s = format!(
            "{} {} x{}",
            icons::factory(kind),
            factory_name(kind),
            mine.len()
        );
        if idle > 0 {
            s.push_str(&format!(", {idle} idle"));
        }
        if !short.is_empty() {
            s.push_str(&format!(", short of {}", short.join(", ")));
        }
        line(p, s);
    }
    let mined = sim
        .mines()
        .iter()
        .filter(|m| m.owner == game.player)
        .count();
    dim(
        p,
        format!(
            "{} {mined} mines. {} The trade ministry buys and sells for you.",
            icons::MINE,
            icons::TRADE
        ),
    );

    heading_info(p, format!("{} Nations", icons::NATIONS), Topic::Victory);
    for other in sim.nations() {
        line(
            p,
            format!(
                "{}: {} {:.1}  {} {:.2}  {} {:.0}%  {} {}  {} {:.0}",
                nation_name(other.id),
                icons::OUTPUT,
                other.output_per_person,
                icons::INEQUALITY,
                other.inequality,
                icons::CLEAN,
                100.0 * other.standing.clean_share,
                icons::UNREST,
                other.society.level.name(),
                icons::SCORE,
                other.standing.contribution
            ),
        );
    }
    let crises: Vec<String> = sim
        .shortages()
        .iter()
        .map(|s| {
            format!(
                "{} {:?} shortage to {}",
                icons::resource(s.resource),
                s.resource,
                s.until
            )
        })
        .chain(
            sim.embargoes()
                .iter()
                .map(|e| format!("{} embargoes {}", nation_name(e.by), nation_name(e.on))),
        )
        .collect();
    if !crises.is_empty() {
        line_info(
            p,
            format!("{} Crises: {}", icons::CRISIS, crises.join(", ")),
            Topic::Crises,
        );
    }

    heading(p, format!("{} Gazette", icons::GAZETTE));
    if let Outcome::SharedWin { .. } | Outcome::ClimateCollapse { .. } | Outcome::TimeRanOut =
        sim.outcome()
    {
        p.spawn(text(
            crate::game::outcome_line(&sim.outcome(), sim.year()),
            14.0,
            ACCENT,
        ));
    }
    for g in game.gazette.iter().take(16) {
        dim(p, g.clone());
    }
}
