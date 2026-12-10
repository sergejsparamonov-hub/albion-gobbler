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

/// Market category of an item, or None for things that cannot be traded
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

/// Main groups of the market tree, in the order of the game's market: [English, Russian, Latvian].
pub const MAINS: [[&str; 3]; 16] = [
    ["Melee weapons", "Оружие ближнего боя", "Tuvcīņas ieroči"],
    ["Ranged weapons", "Дальнобойное оружие", "Tālcīņas ieroči"],
    ["Magic weapons", "Магическое оружие", "Burvju ieroči"],
    ["Armor", "Броня", "Bruņas"],
    ["Helmets", "Шлемы", "Ķiveres"],
    ["Shoes", "Обувь", "Apavi"],
    ["Off-hand", "Левая рука", "Otra roka"],
    ["Capes", "Плащи", "Apmetņi"],
    ["Bags", "Сумки", "Somas"],
    ["Gathering gear", "Одежда сборщика", "Vācēja ekipējums"],
    ["Tools", "Инструменты", "Instrumenti"],
    ["Mounts", "Ездовые животные", "Jājamdzīvnieki"],
    ["Resources", "Ресурсы", "Resursi"],
    ["Consumables", "Расходники", "Patērējamie"],
    ["Artefacts and journals", "Артефакты и журналы", "Artefakti un žurnāli"],
    ["Other", "Прочее", "Citi"],
];

const MAGIC: [&str; 18] = [
    "FIRESTAFF", "FROSTSTAFF", "HOLYSTAFF", "ARCANESTAFF", "CURSEDSTAFF", "NATURESTAFF", "INFERNOSTAFF", "GLACIALSTAFF", "DIVINESTAFF",
    "WILDSTAFF", "DEMONICSTAFF", "ENIGMATICSTAFF", "SKULLORB", "ENIGMATICORB", "ICEGAUNTLETS", "ICECRYSTAL", "FIRE", "ARCANE",
];

/// Market place of an item: (main group index into `MAINS`, sub group such as "SWORD" or "PLATE").
/// None for things that cannot be traded.
pub fn market_path(unique: &str) -> Option<(usize, String)> {
    category(unique)?;
    let base = unique.split('@').next().unwrap_or(unique);
    let rest = match base.split_once('_') {
        Some((t, r)) if t.len() == 2 && t.starts_with('T') && t[1..].chars().all(|c| c.is_ascii_digit()) => r,
        _ => base,
    };
    let mut parts = rest.split('_');
    let first = parts.next().unwrap_or(rest);
    let second = parts.next().unwrap_or("").to_string();
    let other = |s: &str| (15, s.to_string());
    Some(match first {
        "MOUNT" => (11, second),
        "MAIN" | "2H" => {
            let kind = second.as_str();
            if kind == "TOOL" {
                (10, second)
            } else if MAGIC.contains(&kind) || kind == "SHAPESHIFTER" {
                (2, second)
            } else if kind.contains("BOW") {
                (1, second)
            } else {
                (0, second)
            }
        }
        "OFF" => (6, second),
        "ARMOR" if second == "GATHERER" => (9, "ARMOR".into()),
        "HEAD" if second == "GATHERER" => (9, "HEAD".into()),
        "SHOES" if second == "GATHERER" => (9, "SHOES".into()),
        "BACKPACK" if second == "GATHERER" => (9, "BACKPACK".into()),
        "ARMOR" => (3, second),
        "HEAD" => (4, second),
        "SHOES" => (5, second),
        "CAPEITEM" | "CAPE" => (7, if second.is_empty() { "CAPE".into() } else { second }),
        "BACKPACK" | "BAG" => (8, if second.is_empty() { "BAG".into() } else { second }),
        "WOOD" | "HIDE" | "ORE" | "FIBER" | "ROCK" => (12, format!("RAW_{first}")),
        "PLANKS" | "LEATHER" | "METALBAR" | "CLOTH" | "STONEBLOCK" => (12, format!("REFINED_{first}")),
        "MEAL" | "POTION" | "FISH" | "ALCHEMY" => (13, if second.is_empty() { first.to_string() } else { format!("{first}_{second}") }),
        "ARTEFACT" | "RUNE" | "SOUL" | "RELIC" | "SHARD" => (14, first.to_string()),
        "JOURNAL" => (14, "JOURNAL".into()),
        _ => other(first),
    })
}

/// Sub groups present in each main group, sorted: the left tree of the Prices tab.
pub fn market_tree() -> &'static Vec<Vec<String>> {
    static T: OnceLock<Vec<Vec<String>>> = OnceLock::new();
    T.get_or_init(|| {
        let mut tree: Vec<std::collections::BTreeSet<String>> = vec![Default::default(); MAINS.len()];
        for it in all() {
            if let Some((m, s)) = market_path(it.unique) {
                tree[m].insert(s);
            }
        }
        tree.into_iter().map(|s| s.into_iter().collect()).collect()
    })
}

/// Readable name of a sub group ("MAIN"...): known words are translated, the rest is shown in English style.
pub fn sub_name(sub: &str, lang: Lang) -> String {
    const RU: [(&str, &str); 22] = [
        ("SWORD", "Мечи"), ("AXE", "Топоры"), ("MACE", "Булавы"), ("HAMMER", "Молоты"), ("SPEAR", "Копья"), ("DAGGER", "Кинжалы"),
        ("BOW", "Луки"), ("CROSSBOW", "Арбалеты"), ("PLATE", "Латы"), ("LEATHER", "Кожа"), ("CLOTH", "Ткань"), ("SHIELD", "Щиты"),
        ("TORCH", "Факелы"), ("BOOK", "Книги"), ("HORSE", "Лошади"), ("JOURNAL", "Журналы"), ("ARTEFACT", "Артефакты"),
        ("RUNE", "Руны"), ("SOUL", "Души"), ("RELIC", "Реликвии"), ("POTION", "Зелья"), ("FIRESTAFF", "Огненные посохи"),
    ];
    if lang == Lang::Ru && let Some((_, n)) = RU.iter().find(|(k, _)| *k == sub) {
        return n.to_string();
    }
    let words: Vec<String> = sub
        .split('_')
        .map(|w| {
            let w = w.to_lowercase();
            let mut c = w.chars();
            c.next().map(|f| f.to_uppercase().collect::<String>() + c.as_str()).unwrap_or_default()
        })
        .collect();
    words.join(" ")
}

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
    fn market_tree_groups() {
        assert_eq!(market_path("T4_MOUNT_HORSE"), Some((11, "HORSE".into())));
        assert_eq!(market_path("T5_MAIN_SWORD@2"), Some((0, "SWORD".into())));
        assert_eq!(market_path("T6_2H_LONGBOW"), Some((1, "LONGBOW".into())));
        assert_eq!(market_path("T4_MAIN_FIRESTAFF"), Some((2, "FIRESTAFF".into())));
        assert_eq!(market_path("T4_ARMOR_PLATE_SET1"), Some((3, "PLATE".into())));
        assert_eq!(market_path("T4_HEAD_LEATHER_SET2"), Some((4, "LEATHER".into())));
        assert_eq!(market_path("T4_ARMOR_GATHERER_FIBER"), Some((9, "ARMOR".into())));
        assert_eq!(market_path("T4_WOOD"), Some((12, "RAW_WOOD".into())));
        assert_eq!(market_path("UNIQUE_LOOTCHEST_STANDARD"), None);
        assert!(market_tree().iter().all(|g| g.windows(2).all(|w| w[0] < w[1])));
        assert!(!market_tree()[0].is_empty());
        assert_eq!(sub_name("DUAL_AXE", Lang::En), "Dual Axe");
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
