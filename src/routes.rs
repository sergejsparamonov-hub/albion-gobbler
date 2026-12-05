//! Route planner data: open-world zones, their danger colour, connections and exit directions
//! (zones.tsv, generated from the game's own world data). Planning only: the program never moves the character.

use std::cmp::Reverse;
use std::collections::{BinaryHeap, HashMap};
use std::sync::OnceLock;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Danger {
    Blue,
    Yellow,
    Red,
    Black,
}

pub struct Zone {
    pub id: &'static str,
    pub name: &'static str,
    pub danger: Danger,
    /// Neighbour zone index and the map direction of the exit that leads there (N, NE, E, SE, S, SW, W, NW).
    pub nbrs: Vec<(usize, &'static str)>,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Mode {
    Safest,
    Shortest,
    /// Never enter red or black zones (the start and the end are always allowed).
    NoRedBlack,
}

pub const CITIES: [&str; 7] = ["Caerleon", "Bridgewatch", "Fort Sterling", "Lymhurst", "Martlock", "Thetford", "Brecilien"];

pub fn zones() -> &'static [Zone] {
    static Z: OnceLock<Vec<Zone>> = OnceLock::new();
    Z.get_or_init(|| {
        let rows: Vec<Vec<&'static str>> = include_str!("../zones.tsv").lines().map(|l| l.split('\t').collect()).filter(|f: &Vec<&str>| f.len() >= 4).collect();
        let index: HashMap<&str, usize> = rows.iter().enumerate().map(|(i, f)| (f[0], i)).collect();
        rows.iter()
            .map(|f| Zone {
                id: f[0],
                name: f[1],
                danger: match f[2] {
                    "Y" => Danger::Yellow,
                    "R" => Danger::Red,
                    "K" => Danger::Black,
                    _ => Danger::Blue,
                },
                nbrs: f[3]
                    .split(',')
                    .filter_map(|e| {
                        let (id, dir) = e.split_once(':')?;
                        Some((*index.get(id)?, dir))
                    })
                    .collect(),
            })
            .collect()
    })
}

pub fn city_index(name: &str) -> Option<usize> {
    zones().iter().position(|z| z.name == name && z.nbrs.len() > 1)
}

/// Zone index for a game map id such as "3004" (None for dungeons, islands and other zones outside the planner).
pub fn zone_by_id(id: &str) -> Option<usize> {
    static M: OnceLock<HashMap<&'static str, usize>> = OnceLock::new();
    M.get_or_init(|| zones().iter().enumerate().map(|(i, z)| (z.id, i)).collect()).get(id).copied()
}

/// Display name of a game map id: open-world zones, cities and dungeons come from the game's zone list.
pub fn zone_label(id: &str) -> String {
    static NAMES: OnceLock<HashMap<&'static str, &'static str>> = OnceLock::new();
    let names = NAMES.get_or_init(|| include_str!("../zone_names.tsv").lines().filter_map(|l| l.split_once('\t')).collect());
    if let Some(n) = names.get(id) {
        return (*n).to_string();
    }
    match id.split('@').find(|s| !s.is_empty()) {
        Some("ISLAND") => "Island".into(),
        Some("HIDEOUT") => "Hideout".into(),
        Some("MISTS") => "Mists".into(),
        Some("RANDOMDUNGEON") => "Dungeon".into(),
        _ => id.to_string(),
    }
}

pub fn is_city(i: usize) -> bool {
    CITIES.contains(&zones()[i].name) && zones()[i].nbrs.len() > 1
}

/// Direction of the exit in zone `from` that leads to zone `to`.
pub fn exit_dir(from: usize, to: usize) -> &'static str {
    zones()[from].nbrs.iter().find(|(v, _)| *v == to).map(|(_, d)| *d).unwrap_or("")
}

fn cost(d: Danger, mode: Mode) -> Option<u32> {
    match mode {
        Mode::Shortest => Some(1),
        Mode::Safest => Some(match d {
            Danger::Blue => 1,
            Danger::Yellow => 4,
            Danger::Red => 40,
            Danger::Black => 120,
        }),
        Mode::NoRedBlack => match d {
            Danger::Blue => Some(1),
            Danger::Yellow => Some(2),
            _ => None,
        },
    }
}

/// Cheapest route from `from` to `to` (both included), or None when there is none.
pub fn find(from: usize, to: usize, mode: Mode) -> Option<Vec<usize>> {
    let z = zones();
    let mut dist = vec![u32::MAX; z.len()];
    let mut prev = vec![usize::MAX; z.len()];
    let mut heap = BinaryHeap::new();
    dist[from] = 0;
    heap.push(Reverse((0u32, from)));
    while let Some(Reverse((d, u))) = heap.pop() {
        if u == to {
            break;
        }
        if d > dist[u] {
            continue;
        }
        for &(v, _) in &z[u].nbrs {
            let step = if v == to { Some(1) } else { cost(z[v].danger, mode) };
            let Some(step) = step else { continue };
            let nd = d + step;
            if nd < dist[v] {
                dist[v] = nd;
                prev[v] = u;
                heap.push(Reverse((nd, v)));
            }
        }
    }
    if dist[to] == u32::MAX {
        return None;
    }
    let mut path = vec![to];
    let mut u = to;
    while u != from {
        u = prev[u];
        path.push(u);
    }
    path.reverse();
    Some(path)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn all_royal_cities_exist() {
        for c in CITIES {
            assert!(city_index(c).is_some(), "{c}");
        }
    }

    #[test]
    fn martlock_to_thetford_is_all_safe() {
        let (a, b) = (city_index("Martlock").unwrap(), city_index("Thetford").unwrap());
        let p = find(a, b, Mode::Safest).unwrap();
        assert!(p.iter().all(|&i| zones()[i].danger == Danger::Blue));
        assert_eq!(p.first(), Some(&a));
        assert_eq!(p.last(), Some(&b));
        assert!(!exit_dir(p[0], p[1]).is_empty());
    }

    #[test]
    fn lymhurst_exit_to_ferndell_is_south_west() {
        let (a, b) = (city_index("Lymhurst").unwrap(), zones().iter().position(|z| z.name == "Ferndell").unwrap());
        assert_eq!(exit_dir(a, b), "SW");
    }

    #[test]
    fn avoid_mode_never_enters_red_or_black() {
        let (a, b) = (city_index("Martlock").unwrap(), city_index("Lymhurst").unwrap());
        let safest = find(a, b, Mode::Safest).unwrap();
        let short = find(a, b, Mode::Shortest).unwrap();
        assert!(short.len() <= safest.len());
        if let Some(p) = find(a, b, Mode::NoRedBlack) {
            assert!(p[1..p.len() - 1].iter().all(|&i| matches!(zones()[i].danger, Danger::Blue | Danger::Yellow)));
        }
    }
}
