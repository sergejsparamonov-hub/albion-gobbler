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

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Mode {
    Safest,
    Shortest,
    /// Never enter red or black zones (the start and the end are always allowed).
    NoRedBlack,
}

pub const CITIES: [&str; 7] = ["Caerleon", "Bridgewatch", "Fort Sterling", "Lymhurst", "Martlock", "Thetford", "Brecilien"];

/// Exits without a known position: the old eight-way name becomes the side next to it (N -> NE, E -> SE, S -> SW, W -> NW).
fn side_of_name(d: &str) -> &'static str {
    match d {
        "NE" | "N" => "NE",
        "SE" | "E" => "SE",
        "SW" | "S" => "SW",
        _ => "NW",
    }
}

/// The side of the zone an exit at `pos` is on, as the game's map shows it: x < 0 is NW, x > 0 is SE, y > 0 is NE,
/// y < 0 is SW. `ex` and `ey` are the half sizes of the zone; the border the exit is closest to wins.
fn exit_side(pos: (f32, f32), ex: f32, ey: f32) -> &'static str {
    let (rx, ry) = (pos.0.abs() / ex, pos.1.abs() / ey);
    let x_side = if (rx - ry).abs() < 0.001 { pos.0.abs() >= pos.1.abs() } else { rx > ry };
    match (x_side, pos.0 < 0.0, pos.1 > 0.0) {
        (true, true, _) => "NW",
        (true, false, _) => "SE",
        (false, _, true) => "NE",
        (false, _, false) => "SW",
    }
}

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
                // The game only has four exit sides (NW, NE, SE, SW): the side is the zone border the exit stands on.
                let ents = {
                    let mut ex = ents.iter().map(|e| e.2 .0.abs()).fold(1.0f32, f32::max);
                    let mut ey = ents.iter().map(|e| e.2 .1.abs()).fold(1.0f32, f32::max);
                    if ents.len() < 3 {
                        ex = ex.max(ey);
                        ey = ex;
                    }
                    ents.into_iter().map(|(i, dir, pos)| (i, if pos == (0.0, 0.0) { side_of_name(dir) } else { exit_side(pos, ex, ey) }, pos)).collect::<Vec<_>>()
                };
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

/// Extra cost of every zone change (loading screen, standing at the portal), in map units.
const PORTAL_COST: f32 = 40.0;

/// Where you stand when you enter zone `u` from `prev` (the exit that leads back to `prev`), or the zone centre.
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

/// How much one unit of walking in a zone of this danger colour "costs" in each mode (None = never enter).
fn weight(d: Danger, mode: Mode) -> Option<f32> {
    match mode {
        Mode::Shortest => Some(1.0),
        Mode::Safest => Some(match d {
            Danger::Blue => 1.0,
            Danger::Yellow => 3.0,
            Danger::Red => 25.0,
            Danger::Black => 60.0,
        }),
        Mode::NoRedBlack => match d {
            Danger::Blue => Some(1.0),
            Danger::Yellow => Some(1.5),
            _ => None,
        },
    }
}

/// Real walking length of a route in map units: the distance between the portals inside every zone on the way.
/// `came_from` is the zone you entered the first zone from (None = you start in the middle of it).
pub fn length(path: &[usize], came_from: Option<usize>) -> u32 {
    let mut total = 0.0;
    for k in 0..path.len().saturating_sub(1) {
        let prev = if k == 0 { came_from } else { Some(path[k - 1]) };
        total += crossing(path[k], prev, path[k + 1]) + PORTAL_COST;
    }
    total.round() as u32
}

/// Cheapest route from `from` to `to` (both included), or None when there is none.
/// The cost of crossing a zone is the walking distance between the portal you enter by and the portal you leave by,
/// weighted by the zone's danger colour, so a route over a few small zones beats one over a few huge ones.
/// `came_from` is the zone you arrived in `from` from (use it to recalculate after a wrong turn).
pub fn find(from: usize, to: usize, mode: Mode, came_from: Option<usize>) -> Option<Vec<usize>> {
    let z = zones();
    if from == to {
        return Some(vec![from]);
    }
    // state = (zone, zone we came from): the cost of leaving a zone depends on the portal we entered by
    type State = (usize, usize);
    const NONE: usize = usize::MAX;
    let mut dist: HashMap<State, u32> = HashMap::new();
    let mut prev: HashMap<State, State> = HashMap::new();
    let mut heap = BinaryHeap::new();
    let start = (from, came_from.unwrap_or(NONE));
    dist.insert(start, 0);
    heap.push(Reverse((0u32, start)));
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
        let Some(w) = weight(z[u].danger, mode).or(if u == from { Some(1.0) } else { None }) else { continue };
        let pv = if p == NONE { None } else { Some(p) };
        for &(v, _) in &z[u].nbrs {
            // the end is always allowed, even when it is a red or black zone
            if v != to && weight(z[v].danger, mode).is_none() {
                continue;
            }
            let step = ((crossing(u, pv, v) + PORTAL_COST) * w).round().max(1.0) as u32;
            let ns = (v, u);
            let nd = d + step;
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

    #[test]
    fn martlock_to_thetford_is_all_safe() {
        let (a, b) = (city_index("Martlock").unwrap(), city_index("Thetford").unwrap());
        let p = find(a, b, Mode::Safest, None).unwrap();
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
    fn exits_only_use_the_four_diagonal_sides() {
        for z in zones() { for (i, (_, d)) in z.nbrs.iter().enumerate() { assert!(matches!(*d, "NW" | "NE" | "SE" | "SW"), "{} {} {:?}", z.name, d, z.exit_pos[i]); } }
        let by = |n: &str| zones().iter().position(|z| z.name == n).unwrap();
        // Falsestep Marsh -> Dusklight Fen: the exit stands on the y = 380 border (it was shown as N)
        assert_eq!(exit_dir(by("Falsestep Marsh"), by("Dusklight Fen")), "NE");
        // Pen Gent -> Cairn Fidair at (-270, -374) is on the south-west border (was W)
        assert_eq!(exit_dir(by("Pen Gent"), by("Cairn Fidair")), "SW");
    }

    #[test]
    fn avoid_mode_never_enters_red_or_black() {
        let (a, b) = (city_index("Martlock").unwrap(), city_index("Lymhurst").unwrap());
        let safest = find(a, b, Mode::Safest, None).unwrap();
        let short = find(a, b, Mode::Shortest, None).unwrap();
        assert!(length(&short, None) <= length(&safest, None));
        if let Some(p) = find(a, b, Mode::NoRedBlack, None) {
            assert!(p[1..p.len() - 1].iter().all(|&i| matches!(zones()[i].danger, Danger::Blue | Danger::Yellow)));
        }
    }

    #[test]
    fn route_uses_portal_distances_and_recalculates_from_a_wrong_turn() {
        let (a, b) = (city_index("Martlock").unwrap(), city_index("Thetford").unwrap());
        let p = find(a, b, Mode::Shortest, None).unwrap();
        assert!(length(&p, None) > 0);
        // wrong turn: from the second zone of the route the new route must start there and still end at the target
        let q = find(p[1], b, Mode::Safest, Some(a)).unwrap();
        assert_eq!((q[0], *q.last().unwrap()), (p[1], b));
        assert_eq!(find(a, a, Mode::Safest, None), Some(vec![a]));
    }
}
