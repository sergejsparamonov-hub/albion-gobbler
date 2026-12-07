//! Item names by game item index (items.tsv: index, unique name, English name, Russian name).
//! Generated from the game's own item list; indexes can change after a big patch.

use crate::settings::Lang;
use std::collections::HashMap;
use std::sync::OnceLock;

pub struct Item {
    pub unique: &'static str,
    en: &'static str,
    ru: &'static str,
}

impl Item {
    /// Display name in the UI language (Latvian falls back to English).
    pub fn name(&self, lang: Lang) -> &'static str {
        let n = if lang == Lang::Ru && !self.ru.is_empty() { self.ru } else { self.en };
        if n.is_empty() { self.unique } else { n }
    }

    /// "T4.1" from "T4_MAIN_SWORD@1"; empty when the item has no tier.
    pub fn tier(&self) -> String {
        tier_of(self.unique)
    }
}

pub fn tier_of(unique: &str) -> String {
    let Some(t) = unique.split('_').next().and_then(|t| t.strip_prefix('T')).and_then(|t| t.parse::<u8>().ok()) else { return String::new() };
    let ench = unique.rsplit_once('@').and_then(|(_, e)| e.parse::<u8>().ok()).unwrap_or(0);
    format!("T{t}.{ench}")
}

fn table() -> &'static HashMap<i64, Item> {
    static T: OnceLock<HashMap<i64, Item>> = OnceLock::new();
    T.get_or_init(|| {
        include_str!("../items.tsv")
            .lines()
            .filter_map(|l| {
                let mut f = l.split('\t');
                let idx = f.next()?.trim().parse().ok()?;
                let unique = f.next()?;
                Some((idx, Item { unique, en: f.next().unwrap_or(""), ru: f.next().unwrap_or("") }))
            })
            .collect()
    })
}

pub fn lookup(index: i64) -> Option<&'static Item> {
    table().get(&index)
}

/// Every known item (unordered).
pub fn all() -> impl Iterator<Item = &'static Item> {
    table().values()
}

/// Market category of an item (see `CATEGORIES`), or None for things that cannot be traded
/// (quest items, avatars, loot chests ...).
pub fn category(unique: &str) -> Option<usize> {
    let base = unique.split('@').next().unwrap_or(unique);
    let rest = match base.split_once('_') {
        Some((t, r)) if t.len() == 2 && t.starts_with('T') && t[1..].chars().all(|c| c.is_ascii_digit()) => r,
        _ => base,
    };
    let first = rest.split('_').next().unwrap_or(rest);
    if rest.contains("MOUNT_") {
        return Some(1);
    }
    if rest.starts_with("UNIQUE_") || matches!(first, "QUESTITEM" | "RANDOM" | "PLAYERISLAND" | "LABOURER" | "LOOTBAG" | "SKIN" | "TOKEN" | "TRASH" | "UNIQUE") {
        return None;
    }
    Some(match first {
        "MAIN" | "2H" | "OFF" => 2,
        "ARMOR" => 3,
        "HEAD" => 4,
        "SHOES" => 5,
        "CAPEITEM" | "BACKPACK" | "BAG" => 6,
        "WOOD" | "HIDE" | "ORE" | "FIBER" | "ROCK" | "PLANKS" | "LEATHER" | "METALBAR" | "CLOTH" | "STONEBLOCK" => 7,
        "MEAL" | "POTION" | "FISH" => 8,
        "ARTEFACT" | "RUNE" | "SOUL" | "RELIC" | "SHARD" => 9,
        "JOURNAL" => 10,
        _ => 11,
    })
}

/// Number of market categories: 0 = all, then mounts, weapons, armor, helmets, shoes, capes and bags,
/// resources, food and potions, artefacts, journals, other.
pub const CATEGORIES: usize = 12;

/// Item index for a unique name.
pub fn index_of(unique: &str) -> Option<i64> {
    static T: OnceLock<HashMap<&'static str, i64>> = OnceLock::new();
    T.get_or_init(|| table().iter().map(|(i, it)| (it.unique, *i)).collect()).get(unique).copied()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn finds_items_and_names() {
        let it = lookup(950).unwrap();
        assert_eq!(it.unique, "T4_WOOD");
        assert_eq!(it.name(Lang::En), "Pine Logs");
        assert_eq!(it.tier(), "T4.0");
        assert_eq!(index_of("T4_WOOD"), Some(950));
        assert!(lookup(-5).is_none());
    }

    #[test]
    fn categories() {
        assert_eq!(category("T4_MOUNT_HORSE"), Some(1));
        assert_eq!(category("T5_MAIN_SWORD@2"), Some(2));
        assert_eq!(category("T4_WOOD_LEVEL1@1"), Some(7));
        assert_eq!(category("UNIQUE_LOOTCHEST_STANDARD"), None);
        assert_eq!(category("T3_JOURNAL_HUNTER_EMPTY"), Some(10));
    }

    #[test]
    fn tier_parsing() {
        assert_eq!(tier_of("T5_MAIN_SWORD@2"), "T5.2");
        assert_eq!(tier_of("UNIQUE_HIDEOUT"), "");
        assert_eq!(tier_of("T4_WOOD_LEVEL1@1"), "T4.1");
    }
}
