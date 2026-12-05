//! Raw resource items (hide, fiber, ore, wood, stone) by game item index.
//! The table in resources.txt comes from the game's own item list; indexes can change after a big patch.

use std::collections::HashMap;
use std::sync::OnceLock;

pub struct Res {
    /// Same keys as the Gathering tab: hide, fiber, ore, wood, stone
    pub key: &'static str,
    pub tier: i64,
    pub enchant: i64,
}

/// "T4_WOOD_LEVEL1@1" -> wood, tier 4, enchant 1
fn parse_name(name: &str) -> Option<Res> {
    let (t, rest) = name.split_once('_')?;
    let tier: i64 = t.strip_prefix('T')?.parse().ok()?;
    let key = match rest.split('_').next()? {
        "HIDE" => "hide",
        "FIBER" => "fiber",
        "ORE" => "ore",
        "WOOD" => "wood",
        "ROCK" => "stone",
        _ => return None,
    };
    let enchant = name.rsplit_once('@').and_then(|(_, e)| e.parse().ok()).unwrap_or(0);
    ((1..=8).contains(&tier) && (0..=4).contains(&enchant)).then_some(Res { key, tier, enchant })
}

fn table() -> &'static HashMap<i64, Res> {
    static T: OnceLock<HashMap<i64, Res>> = OnceLock::new();
    T.get_or_init(|| {
        include_str!("../resources.txt")
            .lines()
            .filter(|l| !l.starts_with('#'))
            .filter_map(|l| {
                let (i, name) = l.split_once(' ')?;
                Some((i.trim().parse().ok()?, parse_name(name.trim())?))
            })
            .collect()
    })
}

pub fn lookup(item_index: i64) -> Option<&'static Res> {
    table().get(&item_index)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_names() {
        let r = parse_name("T4_WOOD_LEVEL1@1").unwrap();
        assert_eq!((r.key, r.tier, r.enchant), ("wood", 4, 1));
        let r = parse_name("T3_ROCK").unwrap();
        assert_eq!((r.key, r.tier, r.enchant), ("stone", 3, 0));
        assert!(parse_name("T4_LEATHER").is_none());
        assert!(parse_name("UNIQUE_HIDEOUT").is_none());
    }

    #[test]
    fn table_has_known_items() {
        assert_eq!(lookup(947).map(|r| (r.key, r.tier)), Some(("wood", 1))); // T1_WOOD
        assert_eq!(lookup(950).map(|r| (r.key, r.tier)), Some(("wood", 4))); // T4_WOOD
        assert!(lookup(1).is_none());
        assert!(table().len() > 100);
        assert!(table().values().any(|r| r.key == "hide"));
    }
}
