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
    /// Neighbour zone index and the map direction of the exit that leads there (NE, SE, SW, NW: the game has only these four sides).
    pub nbrs: Vec<(usize, &'static str)>,
    /// Position of each of those exits inside the zone (map units from the zone centre), same order as `nbrs`.
    pub exit_pos: Vec<(f32, f32)>,
}

pub const CITIES: [&str; 7] = ["Caerleon", "Bridgewatch", "Fort Sterling", "Lymhurst", "Martlock", "Thetford", "Brecilien"];

pub fn zones() -> &'static [Zone] {
    static Z: OnceLock<Vec<Zone>> = OnceLock::new();
    Z.get_or_init(|| {
        let rows: Vec<Vec<&'static str>> = include_str!("../zones.tsv").lines().map(|l| l.split('\t').collect()).filter(|f: &Vec<&str>| f.len() >= 4).collect();
        let index: HashMap<&str, usize> = rows.iter().enumerate().map(|(i, f)| (f[0], i)).collect();
        rows.iter()
            .map(|f| {
                let ents: Vec<(usize, &'static str, (f32, f32))> = f[3]
                    .split(',')
                    .filter_map(|e| {
                        let mut it = e.split(':');
                        let (id, dir) = (it.next()?, it.next()?);
                        let x: f32 = it.next().and_then(|v| v.parse().ok()).unwrap_or(0.0);
                        let y: f32 = it.next().and_then(|v| v.parse().ok()).unwrap_or(0.0);
                        Some((*index.get(id)?, dir, (x, y)))
                    })
                    .collect();
                Zone {
                id: f[0],
                name: f[1],
                danger: match f[2] {
                    "Y" => Danger::Yellow,
                    "R" => Danger::Red,
                    "K" => Danger::Black,
                    _ => Danger::Blue,
                },
                nbrs: ents.iter().map(|e| (e.0, e.1)).collect(),
                exit_pos: ents.iter().map(|e| e.2).collect(),
                }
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
        Some("EXPEDITION") => "Expedition".into(),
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

/// Where you stand when you enter zone `u` from `prev` (the exit that leads back to `prev`), or the zone centre
/// when that exit's position is unknown.
fn entry_pos(u: usize, prev: Option<usize>) -> (f32, f32) {
    let z = &zones()[u];
    prev.and_then(|p| z.nbrs.iter().position(|(v, _)| *v == p)).map(|k| z.exit_pos[k]).unwrap_or((0.0, 0.0))
}

/// Walking distance through zone `u` from the portal you came in by to the portal that leads to `next`.
fn crossing(u: usize, prev: Option<usize>, next: usize) -> f32 {
    let z = &zones()[u];
    let (a, b) = (entry_pos(u, prev), z.nbrs.iter().position(|(v, _)| *v == next).map(|k| z.exit_pos[k]).unwrap_or((0.0, 0.0)));
    ((a.0 - b.0).powi(2) + (a.1 - b.1).powi(2)).sqrt()
}

/// Walking length of a route in map units: the distance between the portals inside every zone on the way.
/// `came_from` is the zone you entered the first zone from (None = you start in the middle of it).
pub fn length(path: &[usize], came_from: Option<usize>) -> u32 {
    let mut total = 0.0;
    for k in 0..path.len().saturating_sub(1) {
        let prev = if k == 0 { came_from } else { Some(path[k - 1]) };
        total += crossing(path[k], prev, path[k + 1]);
    }
    total.round() as u32
}

/// Shortest route from `from` to `to` (both included) over our own zone graph, or None when there is none.
/// "Shortest" = the fewest zone changes; among routes with the same number of changes the shorter walk wins.
/// With `only_safe` the zones between the start and the end must be blue or yellow (the start and the end are always allowed).
/// `came_from` is the zone you arrived in `from` from (use it to recalculate after a wrong turn).
pub fn find(from: usize, to: usize, only_safe: bool, came_from: Option<usize>) -> Option<Vec<usize>> {
    let z = zones();
    if from == to {
        return Some(vec![from]);
    }
    let allowed = |v: usize| v == to || v == from || !only_safe || matches!(z[v].danger, Danger::Blue | Danger::Yellow);
    // state = (zone, zone we came from): the walk through a zone depends on the portal we entered by
    type State = (usize, usize);
    const NONE: usize = usize::MAX;
    const JUMP: u64 = 1_000_000; // one zone change outweighs any walk
    let mut dist: HashMap<State, u64> = HashMap::new();
    let mut prev: HashMap<State, State> = HashMap::new();
    let mut heap = BinaryHeap::new();
    let start = (from, came_from.unwrap_or(NONE));
    dist.insert(start, 0);
    heap.push(Reverse((0u64, start)));
    let mut end: Option<State> = None;
    while let Some(Reverse((d, st))) = heap.pop() {
        if dist.get(&st).is_some_and(|&b| d > b) {
            continue;
        }
        let (u, p) = st;
        if u == to {
            end = Some(st);
            break;
        }
        let pv = if p == NONE { None } else { Some(p) };
        for &(v, _) in &z[u].nbrs {
            if !allowed(v) {
                continue;
            }
            let nd = d + JUMP + crossing(u, pv, v).round() as u64;
            let ns = (v, u);
            if dist.get(&ns).is_none_or(|&b| nd < b) {
                dist.insert(ns, nd);
                prev.insert(ns, st);
                heap.push(Reverse((nd, ns)));
            }
        }
    }
    let mut cur = end?;
    let mut path = vec![cur.0];
    while cur != start {
        cur = *prev.get(&cur)?;
        path.push(cur.0);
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

    /// Plain breadth-first search: the least number of zone changes, the reference for `find`.
    fn bfs_jumps(from: usize, to: usize, only_safe: bool) -> Option<usize> {
        let z = zones();
        let ok = |v: usize| v == to || v == from || !only_safe || matches!(z[v].danger, Danger::Blue | Danger::Yellow);
        let mut seen = vec![false; z.len()];
        let mut q = std::collections::VecDeque::from([(from, 0usize)]);
        seen[from] = true;
        while let Some((u, d)) = q.pop_front() {
            if u == to {
                return Some(d);
            }
            for &(v, _) in &z[u].nbrs {
                if !seen[v] && ok(v) {
                    seen[v] = true;
                    q.push_back((v, d + 1));
                }
            }
        }
        None
    }

    #[test]
    fn martlock_to_thetford_is_all_safe() {
        let (a, b) = (city_index("Martlock").unwrap(), city_index("Thetford").unwrap());
        let p = find(a, b, true, None).unwrap();
        assert!(p.iter().all(|&i| matches!(zones()[i].danger, Danger::Blue | Danger::Yellow)));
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
    fn exits_only_use_the_four_diagonal_sides() {
        for z in zones() { for (i, (_, d)) in z.nbrs.iter().enumerate() { assert!(matches!(*d, "NW" | "NE" | "SE" | "SW"), "{} {} {:?}", z.name, d, z.exit_pos[i]); } }
        let by = |n: &str| zones().iter().position(|z| z.name == n).unwrap();
        // Falsestep Marsh -> Dusklight Fen: the exit stands on the y = 380 border (it was shown as N)
        assert_eq!(exit_dir(by("Falsestep Marsh"), by("Dusklight Fen")), "NE");
        // Pen Gent -> Cairn Fidair at (-270, -374) is on the south-west border (was W)
        assert_eq!(exit_dir(by("Pen Gent"), by("Cairn Fidair")), "SW");
    }

    #[test]
    fn fort_sterling_exit_to_mawar_gorge_is_south_east() {
        let by = |n: &str| zones().iter().position(|z| z.name == n).unwrap();
        assert_eq!(exit_dir(by("Fort Sterling"), by("Mawar Gorge")), "SE");
    }

    #[test]
    fn the_map_is_a_two_way_graph() {
        for (u, z) in zones().iter().enumerate() {
            assert!(!z.nbrs.is_empty(), "{} has no exits", z.name);
            for &(v, _) in &z.nbrs {
                assert!(zones()[v].nbrs.iter().any(|&(w, _)| w == u), "{} -> {} has no way back", z.name, zones()[v].name);
            }
        }
    }

    #[test]
    fn routes_have_the_fewest_zone_changes() {
        let cities: Vec<usize> = CITIES.iter().map(|c| city_index(c).unwrap()).collect();
        for &a in &cities {
            for &b in &cities {
                for only_safe in [false, true] {
                    let want = bfs_jumps(a, b, only_safe);
                    let got = find(a, b, only_safe, None).map(|p| p.len() - 1);
                    assert_eq!(got, want, "{} -> {} only_safe={only_safe}", zones()[a].name, zones()[b].name);
                }
            }
        }
    }

    #[test]
    fn only_yellow_and_blue_never_enters_red_or_black() {
        let cities: Vec<usize> = CITIES.iter().map(|c| city_index(c).unwrap()).collect();
        for &a in &cities {
            for &b in &cities {
                if let Some(p) = find(a, b, true, None).filter(|p| p.len() > 1) {
                    assert!(p[1..p.len() - 1].iter().all(|&i| matches!(zones()[i].danger, Danger::Blue | Danger::Yellow)), "{} -> {}", zones()[a].name, zones()[b].name);
                }
            }
        }
    }

    #[test]
    fn route_recalculates_from_a_wrong_turn() {
        let (a, b) = (city_index("Martlock").unwrap(), city_index("Thetford").unwrap());
        let p = find(a, b, false, None).unwrap();
        assert!(length(&p, None) > 0);
        // wrong turn: leave the route to any other neighbour; the new route starts there and still ends at the target
        let wrong = zones()[a].nbrs.iter().map(|n| n.0).find(|n| *n != p[1]).unwrap();
        let q = find(wrong, b, false, Some(a)).unwrap();
        assert_eq!((q[0], *q.last().unwrap()), (wrong, b));
        assert_eq!(find(a, a, true, None), Some(vec![a]));
    }
}
