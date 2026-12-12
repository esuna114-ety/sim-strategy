//! Placeholder icons: monochrome emoji from the bundled Noto Emoji font, so
//! goods, technologies and actions are easier to tell apart until painted
//! icons exist. Every symbol here is checked to be in the font.

use strategy_core::{Domain, FactoryKind, Good, Resource, TechId, Terrain};

pub const TREASURY: &str = "💰";
pub const OUTPUT: &str = "🏭";
pub const PEOPLE: &str = "👥";
pub const NEEDS: &str = "🍞";
pub const INEQUALITY: &str = "⚖";
pub const TRUST: &str = "🤝";
pub const UNREST: &str = "⚠";
pub const WARMING: &str = "🌡";
pub const FLOOD: &str = "🌊";
pub const CLEAN: &str = "☀";
pub const FLOURISH: &str = "🌱";
pub const SCORE: &str = "🏛";
pub const RESEARCH: &str = "🔬";
pub const PILOT: &str = "🧪";
pub const SURVEY: &str = "🧭";
pub const MINE: &str = "⛏";
pub const BUILD: &str = "🏗";
pub const TRADE: &str = "🚢";
pub const GAZETTE: &str = "📜";
pub const HELP: &str = "📖";
pub const SAVE: &str = "💾";
pub const LOAD: &str = "📂";
pub const DEBUG: &str = "🐞";
pub const FAST: &str = "⏩";
pub const CANCEL: &str = "✖";
pub const DONE: &str = "✅";
pub const MAP: &str = "🗺";
pub const CRISIS: &str = "⚠";
pub const NATIONS: &str = "🌍";

pub fn budget(share: crate::game::Share) -> &'static str {
    use crate::game::Share;
    match share {
        Share::Research => "🔬",
        Share::Social => "🏥",
        Share::Industry => "⚙",
        Share::Green => "🌱",
    }
}

pub fn domain(d: Domain) -> &'static str {
    match d {
        Domain::EnergyStorage => "🔋",
        Domain::Steel => "🔥",
        Domain::Communication => "📡",
    }
}

pub fn tech(t: TechId) -> &'static str {
    match t {
        TechId::Telephone => "☎",
        TechId::Radio => "📻",
        TechId::Telegraph => "📡",
        _ => domain(t.info().domain),
    }
}

pub fn resource(r: Resource) -> &'static str {
    match r {
        Resource::Coal => "⚫",
        Resource::Iron => "🟤",
        Resource::Copper => "🟠",
        Resource::Zinc => "⚪",
        Resource::Lead => "🪨",
        Resource::Nickel => "🧲",
    }
}

pub fn good(g: Good) -> &'static str {
    match g {
        Good::Coal => resource(Resource::Coal),
        Good::Iron => resource(Resource::Iron),
        Good::Copper => resource(Resource::Copper),
        Good::Zinc => resource(Resource::Zinc),
        Good::Lead => resource(Resource::Lead),
        Good::Nickel => resource(Resource::Nickel),
        Good::PigIron => "🧱",
        Good::CopperWire => "🔌",
        Good::ZincCopperCell | Good::LeadAcidBattery | Good::NickelIronBattery => "🔋",
        Good::TelegraphLine => "📡",
        Good::Steel => "🔩",
        Good::TelephoneSet => "☎",
        Good::RadioSet => "📻",
    }
}

pub fn factory(kind: FactoryKind) -> &'static str {
    match kind {
        FactoryKind::IronWorks => "🧱",
        FactoryKind::WireMill => "🔌",
        FactoryKind::SteelWorks => "🔩",
        FactoryKind::TelegraphWorks => "📡",
        FactoryKind::TelephoneWorks => "☎",
        FactoryKind::RadioWorks => "📻",
        FactoryKind::CellWorks | FactoryKind::LeadAcidWorks | FactoryKind::NickelIronWorks => "🔋",
    }
}

pub fn terrain(t: Terrain) -> &'static str {
    match t {
        Terrain::Ocean => "🌊",
        Terrain::Plains => "🌾",
        Terrain::Forest => "🌳",
        Terrain::Wetland => "🌫",
        Terrain::Hills => "⛰",
        Terrain::Mountains => "🏔",
    }
}

/// A good's readable name.
pub fn good_name(g: Good) -> &'static str {
    match g {
        Good::Coal => "coal",
        Good::Iron => "iron ore",
        Good::Copper => "copper ore",
        Good::Zinc => "zinc ore",
        Good::Lead => "lead ore",
        Good::Nickel => "nickel ore",
        Good::PigIron => "pig iron",
        Good::CopperWire => "copper wire",
        Good::ZincCopperCell => "zinc-copper cells",
        Good::TelegraphLine => "telegraph line",
        Good::Steel => "steel",
        Good::LeadAcidBattery => "lead-acid batteries",
        Good::NickelIronBattery => "nickel-iron batteries",
        Good::TelephoneSet => "telephone sets",
        Good::RadioSet => "radio sets",
    }
}

#[cfg(test)]
mod tests {
    /// Every icon must be a single character that the bundled emoji font
    /// draws: a missing glyph would show as an empty box on screen.
    #[test]
    fn every_icon_is_in_the_bundled_font() {
        let src = include_str!("icons.rs");
        let font = include_bytes!("../assets/fonts/NotoEmoji-Regular.ttf");
        let cmap = super::tests_support::cmap(font);
        let mut checked = 0;
        for part in src.split('"').skip(1).step_by(2) {
            let mut chars = part.chars();
            if let (Some(c), None) = (chars.next(), chars.next())
                && u32::from(c) > 0x2000
            {
                assert!(cmap.contains(&u32::from(c)), "{c} missing from Noto Emoji");
                checked += 1;
            }
        }
        assert!(checked > 40, "only {checked} icons found");
    }
}

#[cfg(test)]
mod tests_support {
    /// The code points a TrueType font maps (format 4 and 12 cmap
    /// subtables), read by hand to avoid a font-parsing dependency.
    pub fn cmap(font: &[u8]) -> Vec<u32> {
        let u16_at = |o: usize| u32::from(u16::from_be_bytes([font[o], font[o + 1]]));
        let u32_at =
            |o: usize| u32::from_be_bytes([font[o], font[o + 1], font[o + 2], font[o + 3]]);
        let tables = u16_at(4) as usize;
        let cmap = (0..tables)
            .map(|i| 12 + 16 * i)
            .find(|&r| &font[r..r + 4] == b"cmap")
            .map(|r| u32_at(r + 8) as usize)
            .unwrap_or(0);
        let mut out = Vec::new();
        for i in 0..u16_at(cmap + 2) as usize {
            let sub = cmap + u32_at(cmap + 4 + 8 * i + 4) as usize;
            match u16_at(sub) {
                4 => {
                    let segs = u16_at(sub + 6) as usize / 2;
                    for s in 0..segs {
                        let end = u16_at(sub + 14 + 2 * s);
                        let start = u16_at(sub + 16 + 2 * segs + 2 * s);
                        out.extend(start..=end.min(0xFFFE));
                    }
                }
                12 => {
                    let groups = u32_at(sub + 12) as usize;
                    for g in 0..groups {
                        let o = sub + 16 + 12 * g;
                        out.extend(u32_at(o)..=u32_at(o + 4));
                    }
                }
                _ => {}
            }
        }
        out
    }
}
