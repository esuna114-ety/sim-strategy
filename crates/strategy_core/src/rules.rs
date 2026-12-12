//! The rules of one turn, run in a fixed order. Phase 1 placeholder model:
//! only `+ - * /`, `sqrt`, `min`/`max` and comparisons, so results are the
//! same on every platform (no `powf`, `exp`, `ln`, trigonometry).

use rand::RngExt;
use rand_chacha::ChaCha8Rng;

use crate::{Commons, Nation, SimCommand};

pub(crate) fn apply_command(nations: &mut [Nation], command: SimCommand) {
    match command {
        SimCommand::SetBudget { nation, budget } => {
            if let Some(n) = nations.iter_mut().find(|n| n.id == nation) {
                n.budget = budget.normalised();
            }
        }
    }
}

/// Every rule, in order. Nations are always visited in id order.
pub(crate) fn run_turn(nations: &mut [Nation], commons: &mut Commons, rng: &mut ChaCha8Rng) {
    for nation in nations.iter_mut() {
        society(nation);
        research(nation);
        economy(nation, rng);
    }
    for nation in nations.iter() {
        commons.cumulative_emissions += nation.emissions;
    }
}

/// Social spending spreads wealth and education; industry concentrates wealth.
fn society(n: &mut Nation) {
    let b = n.budget;
    n.inequality = (n.inequality + 0.006 * b.industry - 0.012 * b.social).clamp(0.15, 0.85);
    n.education = (n.education + 0.01 * b.social * (1.0 - n.education)).clamp(0.0, 1.0);
    n.population *= 1.0 + 0.004 + 0.006 * n.education;
}

/// Research turns talent into knowledge, with diminishing returns.
fn research(n: &mut Nation) {
    n.knowledge += n.budget.research * n.talent().sqrt();
    // Knowledge makes output cleaner, down to a floor.
    n.carbon_intensity = (1.0 / (1.0 + 0.01 * n.knowledge)).max(0.05);
}

/// Industry grows output; a small seeded shock each year adds variety.
fn economy(n: &mut Nation, rng: &mut ChaCha8Rng) {
    let shock = rng.random_range(-0.01..0.01);
    let growth = 0.004 + 0.02 * n.budget.industry + 0.0002 * n.knowledge.sqrt() + shock;
    n.output_per_person = (n.output_per_person * (1.0 + growth)).max(0.01);
    n.emissions = n.population * n.output_per_person * n.carbon_intensity * 0.01;
}
