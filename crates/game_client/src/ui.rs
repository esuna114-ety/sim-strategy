//! The panels: your nation and the turn button, the budget, research and
//! pilot plants, the selected tile (left); the supply chain, rivals and the
//! gazette (right). Panels are rebuilt whenever something changes.

use bevy::picking::events::PointerClick;
use bevy::prelude::*;
use strategy_core::commons::{FLOURISHING_TURNS, flood_risk};
use strategy_core::{FactoryKind, Good, Knowledge, Outcome, TechId};

use crate::game::{Action, Actions, BUDGET_STEP, Dirty, Game, Share, factory_name, nation_name};

const PANEL: Color = Color::srgba(0.10, 0.10, 0.09, 0.86);
const BUTTON: Color = Color::srgb(0.27, 0.29, 0.27);
const BUTTON_OFF: Color = Color::srgb(0.18, 0.18, 0.17);
const ACCENT: Color = Color::srgb(0.82, 0.62, 0.30);
const TEXT: Color = Color::srgb(0.93, 0.91, 0.86);
const DIM: Color = Color::srgb(0.66, 0.64, 0.60);
const HEAD: Color = Color::srgb(0.96, 0.80, 0.55);

#[derive(Component)]
pub struct LeftPanel;

#[derive(Component)]
pub struct RightPanel;

pub fn spawn_panels(mut commands: Commands, mut dirty: ResMut<Dirty>) {
    let column = |left: bool| Node {
        position_type: PositionType::Absolute,
        left: if left { Val::Px(8.0) } else { Val::Auto },
        right: if left { Val::Auto } else { Val::Px(8.0) },
        top: Val::Px(8.0),
        width: Val::Px(if left { 340.0 } else { 380.0 }),
        max_height: Val::Percent(97.0),
        padding: UiRect::all(Val::Px(10.0)),
        row_gap: Val::Px(4.0),
        flex_direction: FlexDirection::Column,
        overflow: Overflow::clip(),
        ..default()
    };
    commands.spawn((LeftPanel, column(true), BackgroundColor(PANEL)));
    commands.spawn((RightPanel, column(false), BackgroundColor(PANEL)));
    dirty.panels = true;
}

fn text(s: impl Into<String>, size: f32, color: Color) -> impl Bundle {
    (
        Text::new(s.into()),
        TextFont {
            font_size: size.into(),
            ..default()
        },
        TextColor(color),
    )
}

fn heading(p: &mut ChildSpawnerCommands, s: &str) {
    p.spawn((
        Node {
            margin: UiRect::top(Val::Px(8.0)),
            ..default()
        },
        children![text(s, 16.0, HEAD)],
    ));
}

fn line(p: &mut ChildSpawnerCommands, s: impl Into<String>) {
    p.spawn(text(s, 13.0, TEXT));
}

fn dim(p: &mut ChildSpawnerCommands, s: impl Into<String>) {
    p.spawn(text(s, 12.0, DIM));
}

/// A button that queues `action` when clicked, or a greyed-out label when
/// `action` is `None`.
fn button(p: &mut ChildSpawnerCommands, label: impl Into<String>, action: Option<Action>) {
    let node = Node {
        padding: UiRect::axes(Val::Px(8.0), Val::Px(3.0)),
        margin: UiRect::right(Val::Px(4.0)),
        ..default()
    };
    match action {
        Some(a) => {
            p.spawn((
                node,
                BackgroundColor(BUTTON),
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

pub fn rebuild_panels(
    mut commands: Commands,
    mut dirty: ResMut<Dirty>,
    game: Res<Game>,
    left: Query<Entity, With<LeftPanel>>,
    right: Query<Entity, With<RightPanel>>,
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
}

fn left_panel(p: &mut ChildSpawnerCommands, game: &Game) {
    let sim = &game.sim;
    let n = game.nation();
    let soc = n.society;
    let st = n.standing;
    let warming = sim.commons().warming;

    p.spawn(text(
        format!("{}  -  {}", nation_name(game.player), sim.year()),
        22.0,
        HEAD,
    ));
    line(
        p,
        format!(
            "Treasury {:.0}   Output/person {:.2}   People {:.1}M",
            n.treasury, n.output_per_person, n.population
        ),
    );
    line(
        p,
        format!(
            "Needs met {:.0}%   Gini {:.2}   Trust {:.2}   {}",
            100.0 * soc.mean_coverage(),
            soc.gini(),
            soc.trust,
            soc.level.name()
        ),
    );
    line(
        p,
        format!(
            "Warming {:.2} C   Flood risk {:.0}%/yr   Clean energy {:.0}%",
            warming,
            100.0 * flood_risk(warming, st.exposure),
            100.0 * st.clean_share
        ),
    );
    let flourishing = match st.flourished {
        Some(y) => format!("Flourished in {y}!"),
        None => format!("Flourishing streak {}/{}", st.streak, FLOURISHING_TURNS),
    };
    dim(
        p,
        format!("{flourishing}   Contribution {:.0}", st.contribution),
    );
    if sim.is_over() {
        p.spawn(text(
            crate::game::outcome_line(&sim.outcome(), sim.year()),
            15.0,
            ACCENT,
        ));
    } else {
        row(p, |r| {
            button(r, "End turn  (Enter)", Some(Action::EndTurn));
        });
    }

    heading(p, "Budget");
    for share in Share::ALL {
        let v = share.get(&game.budget);
        row(p, |r| {
            r.spawn((
                Node {
                    width: Val::Px(150.0),
                    ..default()
                },
                children![text(
                    format!("{} {:>3.0}%", share.label(), 100.0 * v),
                    13.0,
                    TEXT
                )],
            ));
            button(r, " - ", Some(Action::Budget(share, -BUDGET_STEP)));
            button(r, " + ", Some(Action::Budget(share, BUDGET_STEP)));
        });
    }

    heading(p, "Research");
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
                    "Lab: {} (TRL {}, {:.0}% to next)",
                    f.info().name,
                    prog.trl,
                    100.0 * prog.progress / step.max(1e-9)
                ),
            );
        }
        None => dim(p, "Lab idle: pick a technology."),
    }
    row(p, |r| {
        for t in TechId::ALL.into_iter().filter(|&t| tech.can_research(t)) {
            let label = format!("{} ({:.0})", t.info().name, t.info().lab_cost);
            let action = (tech.focus != Some(t)).then_some(Action::Research(t));
            button(r, label, action);
        }
    });
    for t in TechId::ALL {
        let prog = tech.get(t);
        if prog.trl == 3 && !prog.pilot {
            let cost = t.info().pilot_cost;
            let action = (n.treasury >= cost).then_some(Action::Pilot(t));
            row(p, |r| {
                button(
                    r,
                    format!("Build pilot: {} ({cost:.0})", t.info().name),
                    action,
                )
            });
        }
    }
    let status: Vec<String> = TechId::ALL
        .into_iter()
        .filter(|t| !TechId::STARTING.contains(t))
        .map(|t| {
            let prog = tech.get(t);
            let pilot = if prog.pilot { " pilot" } else { "" };
            format!("{} {}{pilot}", short(t), prog.trl)
        })
        .collect();
    dim(p, format!("TRL: {}", status.join(", ")));

    if !game.orders.is_empty() {
        heading(p, "Orders this year");
        for o in &game.orders {
            dim(p, o.clone());
        }
    }

    row(p, |r| {
        let label = if game.auto_survey {
            "Auto-survey: on"
        } else {
            "Auto-survey: off"
        };
        button(r, label, Some(Action::ToggleAutoSurvey));
    });

    heading(p, "Selected tile");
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
        format!("{:?} at {col},{rowi}, held by {owner}", tile.terrain),
    );
    let known = match sim.knowledge(game.player, tile_id) {
        Knowledge::Unknown => "Not surveyed".to_string(),
        Knowledge::Empty => "Surveyed: nothing below".to_string(),
        Knowledge::Deposit {
            resource,
            low,
            high,
        } => format!("{resource:?} deposit, {low:.0} to {high:.0}"),
    };
    dim(p, known);
    if let Some(m) = sim.mines().iter().find(|m| m.tile == tile_id) {
        dim(p, format!("Mine of {}", nation_name(m.owner)));
    }
    if let Some(f) = sim.factories().iter().find(|f| f.tile == tile_id) {
        dim(
            p,
            format!(
                "{} of {} ({:.0}% busy)",
                factory_name(f.kind),
                nation_name(f.owner),
                100.0 * f.last_runs
            ),
        );
    }
    let team = game.survey_team();
    let reachable = team.is_some_and(|u| sim.map().connected(u.at, tile_id));
    row(p, |r| {
        button(
            r,
            "Send survey team",
            reachable.then_some(Action::SurveyAt(tile_id)),
        );
        if game.can_mine(tile_id) {
            button(r, "Open mine", Some(Action::BuildMine(tile_id)));
        }
    });
    if game.can_build_on(tile_id) {
        dim(p, "Build a factory:");
        row(p, |r| {
            for kind in FactoryKind::ALL.into_iter().filter(|&k| tech.allows(k)) {
                let cost = kind.build_cost();
                let action = (n.treasury >= cost).then_some(Action::BuildFactory(tile_id, kind));
                button(r, format!("{} ({cost:.0})", factory_name(kind)), action);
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

    heading(p, "Supply chain");
    let stock: Vec<String> = Good::ALL
        .into_iter()
        .filter(|g| n.stock[g.index()] >= 0.05)
        .map(|g| format!("{g:?} {:.1}", n.stock[g.index()]))
        .collect();
    if stock.is_empty() {
        dim(p, "Nothing in stock yet: open mines.");
    } else {
        dim(p, stock.join(", "));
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
            .map(|(g, _)| format!("{g:?}"))
            .collect();
        let mut s = format!("{} x{}", factory_name(kind), mine.len());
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
        format!("{mined} mines. The trade ministry buys and sells for you."),
    );

    heading(p, "Nations");
    for other in sim.nations() {
        line(
            p,
            format!(
                "{}: output {:.1}, Gini {:.2}, clean {:.0}%, {} , score {:.0}",
                nation_name(other.id),
                other.output_per_person,
                other.inequality,
                100.0 * other.standing.clean_share,
                other.society.level.name(),
                other.standing.contribution
            ),
        );
    }
    let crises: Vec<String> = sim
        .shortages()
        .iter()
        .map(|s| format!("{:?} shortage to {}", s.resource, s.until))
        .chain(
            sim.embargoes()
                .iter()
                .map(|e| format!("{} embargoes {}", nation_name(e.by), nation_name(e.on))),
        )
        .collect();
    if !crises.is_empty() {
        dim(p, format!("Crises: {}", crises.join(", ")));
    }

    heading(p, "Gazette");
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
