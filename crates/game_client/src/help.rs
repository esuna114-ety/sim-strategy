//! The in-game encyclopedia: how each system works, and the real history
//! behind every technology. Game numbers come straight from `strategy_core`
//! so the text never drifts from the rules.

use strategy_core::commons::{
    FLOURISHING_CLEAN, FLOURISHING_COVERAGE, FLOURISHING_GINI, FLOURISHING_TRUST,
    FLOURISHING_TURNS, TIPPING_POINT, WARMING_CEILING,
};
use strategy_core::survey::{MINE_RATE, SURVEY_RADIUS};
use strategy_core::tech::FIRST_FACTORY_TRL;
use strategy_core::{Effect, FactoryKind, TechId};

use crate::game::factory_name;
use crate::icons;

/// One page of the encyclopedia.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Topic {
    HowToPlay,
    Map,
    Survey,
    Mines,
    Factories,
    Trade,
    Research,
    Trl,
    Tech(TechId),
    Society,
    Gini,
    Climate,
    Crises,
    Victory,
    Saving,
}

impl Topic {
    /// The contents list, in reading order.
    pub fn all() -> Vec<Topic> {
        let mut v = vec![
            Topic::HowToPlay,
            Topic::Map,
            Topic::Survey,
            Topic::Mines,
            Topic::Factories,
            Topic::Trade,
            Topic::Research,
            Topic::Trl,
        ];
        v.extend(TechId::ALL.map(Topic::Tech));
        v.extend([
            Topic::Society,
            Topic::Gini,
            Topic::Climate,
            Topic::Crises,
            Topic::Victory,
            Topic::Saving,
        ]);
        v
    }

    pub fn title(self) -> String {
        let s = match self {
            Topic::HowToPlay => "How to play",
            Topic::Map => "Reading the map",
            Topic::Survey => "Surveying",
            Topic::Mines => "Deposits and mines",
            Topic::Factories => "Factories and supply chains",
            Topic::Trade => "Trade",
            Topic::Research => "Research",
            Topic::Trl => "Readiness levels (TRL)",
            Topic::Tech(t) => return format!("{} {}", icons::tech(t), t.info().name),
            Topic::Society => "Society and unrest",
            Topic::Gini => "Inequality (Gini)",
            Topic::Climate => "Climate",
            Topic::Crises => "Crises",
            Topic::Victory => "Flourishing: how to win",
            Topic::Saving => "Saving and loading",
        };
        format!("{} {s}", self.icon())
    }

    fn icon(self) -> &'static str {
        match self {
            Topic::HowToPlay => icons::HELP,
            Topic::Map => icons::MAP,
            Topic::Survey => icons::SURVEY,
            Topic::Mines => icons::MINE,
            Topic::Factories => icons::OUTPUT,
            Topic::Trade => icons::TRADE,
            Topic::Research => icons::RESEARCH,
            Topic::Trl => icons::PILOT,
            Topic::Tech(t) => icons::tech(t),
            Topic::Society => icons::PEOPLE,
            Topic::Gini => icons::INEQUALITY,
            Topic::Climate => icons::WARMING,
            Topic::Crises => icons::CRISIS,
            Topic::Victory => icons::FLOURISH,
            Topic::Saving => icons::SAVE,
        }
    }

    /// The page text: paragraphs separated by blank lines.
    pub fn body(self) -> String {
        match self {
            Topic::HowToPlay => format!(
                "Each turn is one year, from 1850 to 1950. You lead the first nation; \
                 the others are run by the computer.\n\n\
                 During a turn you plan: set the budget, pick what your laboratories \
                 study, send your survey team, open mines, build factories and pilot \
                 plants. Nothing happens until you end the turn (Enter, Space or the \
                 button). Until then every order can be changed or cancelled in the \
                 \"Orders this year\" list.\n\n\
                 The budget splits your nation's spending four ways: {} research, \
                 {} social (health, schools, housing), {} industry and {} green \
                 (clean energy and flood defences). The shares always add up to 100%.\n\n\
                 Click the {} buttons next to a number to open its page here.",
                icons::RESEARCH,
                icons::budget(crate::game::Share::Social),
                icons::budget(crate::game::Share::Industry),
                icons::budget(crate::game::Share::Green),
                icons::HELP,
            ),
            Topic::Map => format!(
                "Tiles are tinted with the colour of the nation that holds them; \
                 borders are drawn in the same colour. Your nation is vermilion.\n\n\
                 Hazy, greyed land is ground your geologists have not surveyed yet. \
                 Once surveyed the haze lifts, and a small coloured square shows any \
                 deposit found: {} coal, {} iron, {} copper, {} zinc, {} lead, \
                 {} nickel.\n\n\
                 Large squares are capitals. Icons mark mines ({}) and factories (the \
                 icon of what they make; faded when idle). The small white square \
                 with a coloured centre is a survey team.\n\n\
                 Pan with WASD, the arrow keys, or by dragging with the right or \
                 middle mouse button. Zoom with the wheel.",
                icons::resource(strategy_core::Resource::Coal),
                icons::resource(strategy_core::Resource::Iron),
                icons::resource(strategy_core::Resource::Copper),
                icons::resource(strategy_core::Resource::Zinc),
                icons::resource(strategy_core::Resource::Lead),
                icons::resource(strategy_core::Resource::Nickel),
                icons::MINE,
            ),
            Topic::Survey => format!(
                "What lies under the ground is hidden until a survey team looks. \
                 Every nation starts knowing the land around its capital.\n\n\
                 Your survey team surveys the tile it stands on and the tiles within \
                 {SURVEY_RADIUS} of it at the end of each turn. That is why surveyed \
                 ground appears in small patches along the team's path, and the rest \
                 stays hazy.\n\n\
                 When you give no order, your survey ministry (auto-survey) walks the \
                 team towards the nearest unknown land on its own. Select a tile and \
                 press \"Send survey team\" to choose yourself; sending it again \
                 replaces the order, it does not add a second one.\n\n\
                 A survey gives a range for the deposit size, not the exact amount: \
                 geology in 1850 was part science, part guesswork.",
            ),
            Topic::Mines => format!(
                "A mine can be opened on a surveyed deposit inside your borders. It \
                 extracts about {MINE_RATE:.0} units a year into your stockpile, less as \
                 the deposit runs low, until it is exhausted: deposits never refill.\n\n\
                 Each nation's ground is richer in some minerals than others, so no \
                 nation can make everything alone. Coal and iron are the backbone of \
                 the age; copper, zinc, lead and nickel are rarer and become critical \
                 as electricity spreads.",
            ),
            Topic::Factories => {
                let mut s = String::from(
                    "Factories turn goods into other goods once a year, if their inputs \
                     are in stock; a factory short of inputs stands idle. Build on any free \
                     land tile you hold, once the technology has reached TRL 6.\n\nRecipes:",
                );
                for k in FactoryKind::ALL {
                    let r = k.recipe();
                    let inputs: Vec<String> = r
                        .inputs
                        .iter()
                        .map(|(g, q)| format!("{q} {} {}", icons::good(*g), icons::good_name(*g)))
                        .collect();
                    s.push_str(&format!(
                        "\n{} {} ({:.0}): {} makes {} {} {}",
                        icons::factory(k),
                        factory_name(k),
                        k.build_cost(),
                        inputs.join(" + "),
                        r.output.1,
                        icons::good(r.output.0),
                        icons::good_name(r.output.0),
                    ));
                }
                s
            }
            Topic::Trade => String::from(
                "Every nation trades on a shared exchange. Your trade ministry buys \
                 what your factories and pilot plants lack, and sells surplus raw \
                 materials and parts (not finished goods) for you at \
                 the end of each turn.\n\n\
                 Trade can be cut: an embargo blocks all trade between two nations for \
                 some years. It hurts both sides, and the one who declares it loses \
                 trust and contribution score.",
            ),
            Topic::Research => String::from(
                "Your laboratories study one technology at a time. Research speed \
                 grows with the research budget and with your talent: population times \
                 education times how well basic needs are met. Unrest slows it.\n\n\
                 A technology needs its prerequisites to reach TRL 3 first. Switching \
                 focus keeps the progress already made. Science spreads: once any \
                 nation has deployed a technology, everyone else researches it a third \
                 faster.",
            ),
            Topic::Trl => format!(
                "Technology Readiness Levels (TRL) were defined by NASA in the 1970s \
                 to measure how far an idea is from everyday use. The game uses them \
                 for every invention.\n\n\
                 TRL 1 to 3, laboratory: basic principles, concept, proof in the lab. \
                 Paid with research points.\n\n\
                 TRL 4 to 6, pilot plant: a working prototype at scale. Costs \
                 treasury and consumes inputs every year it runs. At TRL \
                 {FIRST_FACTORY_TRL} you may build real factories.\n\n\
                 TRL 7 to 9, deployment: cumulative output teaches your engineers. \
                 The more you make, the cheaper each unit gets (the learning curve).",
            ),
            Topic::Tech(t) => tech_page(t),
            Topic::Society => String::from(
                "Your people are split into five income bands, from the poorest fifth \
                 to the richest. Needs met is the share of basic needs (food, housing, \
                 health, schooling) covered across the bands.\n\n\
                 Trust grows when needs are met and inequality is low, and makes taxes \
                 easier to raise. When people suffer, unrest climbs a ladder: calm, \
                 grumbling, strikes, riots, uprising. Strikes and worse cut factory \
                 work and research; years of uprising collapse a nation.\n\n\
                 The social budget lifts the poorer bands; the industry budget grows \
                 output but concentrates wealth.",
            ),
            Topic::Gini => format!(
                "The Gini coefficient measures how unequally income is shared, from 0 \
                 (everyone earns the same) to 1 (one household earns everything). It \
                 was proposed by the Italian statistician Corrado Gini in 1912.\n\n\
                 For comparison today: Nordic countries are around 0.25 to 0.28, \
                 Germany and France around 0.29 to 0.31, the United States about 0.39, \
                 South Africa about 0.63. Industrial Britain around 1870 is estimated \
                 at about 0.5.\n\n\
                 In the game, a Gini above 0.35 breeds resentment and unrest. To \
                 flourish a nation needs a Gini of {FLOURISHING_GINI:.2} or less. \
                 Social spending lowers it; industry spending raises it.",
            ),
            Topic::Climate => format!(
                "Burning coal adds carbon dioxide to the shared atmosphere. Warming \
                 follows cumulative emissions of all nations together: no nation can \
                 protect itself alone.\n\n\
                 The physics is real: Eunice Foote (1856) and John Tyndall (1859) \
                 showed that CO2 traps heat, and Svante Arrhenius estimated the warming \
                 from doubling it in 1896.\n\n\
                 Warming raises the yearly flood risk, more for nations with long \
                 coasts and wetlands. Green spending builds clean energy and flood \
                 defences. Above {WARMING_CEILING:.1} C nobody can win; at \
                 {TIPPING_POINT:.1} C the climate tips and everyone loses.",
            ),
            Topic::Crises => String::from(
                "There is no war in this game, but there are crises.\n\n\
                 Mineral shortage: a strike, flood or accident stops a nation's \
                 mines of one critical mineral for some years, and everyone who \
                 relied on it scrambles.\n\n\
                 Embargo: a nation that depends heavily on another's exports may be \
                 cut off. Diversify your suppliers and keep some stock.\n\n\
                 Floods: see Climate.",
            ),
            Topic::Victory => format!(
                "Nations win together, not against each other. A nation flourishes \
                 when, for {FLOURISHING_TURNS} years in a row, it meets at least \
                 {:.0}% of basic needs, keeps its Gini at {FLOURISHING_GINI:.2} or \
                 below, holds trust at {FLOURISHING_TRUST:.1} or more, and gets \
                 {:.0}% of its energy from clean sources.\n\n\
                 If at the end of the era at least one nation has flourished and \
                 warming stayed below {WARMING_CEILING:.1} C, the world wins together. \
                 Each nation's contribution score (emissions avoided, exports, shared \
                 science, years flourishing, minus embargoes) shows who carried the \
                 most weight.\n\n\
                 This is doughnut economics: enough for everyone (the inner ring), \
                 without overshooting what the planet can take (the outer ring).",
                100.0 * FLOURISHING_COVERAGE,
                100.0 * FLOURISHING_CLEAN,
            ),
            Topic::Saving => String::from(
                "Save (F5) writes your game to the quick-save slot; Load (F9) brings \
                 it back exactly as it was, including the random events still to \
                 come. The game also saves automatically at the start of every turn.\n\n\
                 Save files live in your user folder: %APPDATA%\\sim-strategy\\saves \
                 on Windows. They are plain JSON.\n\n\
                 The debug menu (F3) can play several years in a row for you.",
            ),
        }
    }
}

/// The history of each technology, then its numbers in the game.
fn tech_page(t: TechId) -> String {
    let info = t.info();
    let history = match t {
        TechId::DaniellCell => {
            "In 1836 the British chemist John Frederic Daniell solved the great \
             flaw of Volta's pile: its voltage collapsed within minutes as hydrogen \
             bubbles coated the copper. Daniell separated a zinc electrode in zinc \
             sulphate from a copper electrode in copper sulphate with a porous pot. \
             The cell gave a steady 1.1 volts for hours and powered the first \
             telegraph networks."
        }
        TechId::LeadAcid => {
            "The French physicist Gaston Plante built the first rechargeable \
             battery in 1859: two lead sheets rolled up in sulphuric acid. Charging \
             it turned one plate into lead dioxide; discharging gave the energy \
             back. In 1881 Camille Faure coated the plates with a lead oxide paste, \
             which made them far more practical. Lead-acid batteries still start \
             almost every car on Earth."
        }
        TechId::NickelIron => {
            "The Swede Waldemar Jungner (1899) and the American Thomas Edison \
             (1901) developed alkaline batteries with nickel oxide and iron \
             electrodes in potassium hydroxide. Edison sold them for electric cars \
             and mine lamps. They are heavy and inefficient, but almost \
             indestructible: some still work after a century."
        }
        TechId::Puddling => {
            "Henry Cort patented puddling in 1784. Molten pig iron was stirred \
             by hand in a reverberatory furnace so the air burned out its carbon, \
             leaving wrought iron. It freed ironmaking from charcoal and forests, \
             using coal instead, but puddlers did exhausting, dangerous work and \
             few lived past forty."
        }
        TechId::Bessemer => {
            "In 1856 Henry Bessemer in England, and William Kelly in the United \
             States before him, found that blowing air through molten pig iron \
             burns away the carbon in minutes, with no fuel at all: the reaction \
             heats itself. Steel, once a costly material for blades and springs, \
             became cheap enough for rails, ships and bridges. Sidney Gilchrist \
             Thomas's basic lining (1878) later allowed phosphorus-rich ores."
        }
        TechId::OpenHearth => {
            "Carl Wilhelm Siemens's regenerative furnace recycled the heat of \
             its exhaust gases; in 1865 the Frenchman Pierre-Emile Martin used it \
             to make steel. Slower than the Bessemer converter, the open hearth \
             could be tested and adjusted as it went, recycle scrap, and give \
             steel of reliable quality. It made most of the world's steel until \
             the 1960s."
        }
        TechId::Telegraph => {
            "William Cooke and Charles Wheatstone opened the first commercial \
             electric telegraph in England in 1837; Samuel Morse's single-wire \
             system and his code followed in the United States in 1844. By 1866 a \
             cable crossed the Atlantic, and news that once took weeks arrived in \
             minutes."
        }
        TechId::Telephone => {
            "Alexander Graham Bell patented the telephone in 1876, hours ahead of \
             Elisha Gray, and after Antonio Meucci's earlier experiments. A \
             membrane moved a magnet or carbon grains, turning the voice into a \
             varying current. Exchanges with operators connected towns within a \
             decade."
        }
        TechId::Radio => {
            "Heinrich Hertz proved in 1887 that Maxwell's electromagnetic waves \
             exist. Guglielmo Marconi, Alexander Popov and others turned them into \
             wireless telegraphy around 1895; Marconi's signal crossed the \
             Atlantic in 1901. Vacuum tubes then made broadcasting of voice and \
             music possible, and radio sets filled homes in the 1920s."
        }
    };
    let prereq: Vec<&str> = info.prerequisites.iter().map(|p| p.info().name).collect();
    let effect = match info.effect {
        Effect::Unlocks(k) => format!(
            "Unlocks the {} at TRL {FIRST_FACTORY_TRL}.",
            factory_name(k)
        ),
        Effect::Boosts(k, f) => format!(
            "Every {} makes {:.0}% more from TRL 7.",
            factory_name(k),
            100.0 * (f - 1.0)
        ),
    };
    let numbers = if TechId::STARTING.contains(&t) {
        format!("Known everywhere in 1850. {effect}")
    } else {
        let inputs: Vec<String> = info
            .pilot_inputs
            .iter()
            .map(|(g, q)| format!("{q} {}", icons::good_name(*g)))
            .collect();
        format!(
            "Needs: {}. Lab cost {:.0} research points. Pilot plant {:.0} treasury, \
             using {} a year. {effect}",
            if prereq.is_empty() {
                "nothing".to_string()
            } else {
                prereq.join(", ")
            },
            info.lab_cost,
            info.pilot_cost,
            inputs.join(" and "),
        )
    };
    format!(
        "{} - first demonstrated in {}.\n\n{history}\n\nIn the game: {numbers}",
        info.name, info.real_year
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_topic_has_a_title_and_text() {
        let all = Topic::all();
        assert!(all.len() > 20);
        for t in all {
            assert!(t.title().len() > 3, "{t:?}");
            assert!(t.body().len() > 100, "{t:?} is too short");
        }
    }
}
