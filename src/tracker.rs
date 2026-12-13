//! Turns Join / balance events into stored sessions and silver deltas.
//!
//! A new session starts on a login: first join, a different character, or after the connection
//! was silent for `IDLE_GAP_SECS`. Map changes re-send Join and do NOT start a new session.

use crate::db::Db;
use crate::log;
use crate::photon::{Message, Params};
use crate::resources;
use std::collections::{HashMap, HashSet};

mod logs;
pub mod market;
use std::sync::atomic::{AtomicBool, Ordering};

/// Event / operation codes of the current Albion client (from StatisticsAnalysisTool's enums).
/// These can shift after a big game patch.
pub const EVENT_UPDATE_MONEY: i64 = 81;
pub const OP_JOIN: i64 = 2;
/// Resource events (indexes of the game's event list): own harvest finished / loot picked up.
pub const EVENT_HARVEST_FINISHED: i64 = 61;
pub const EVENT_OTHER_GRABBED_LOOT: i64 = 278;
pub const EVENT_DIED: i64 = 164;
// Zone change, market mails (numbers from the reference tool's enum order)
pub const OP_CHANGE_CLUSTER: i64 = 41;
pub const OP_GET_MAIL_INFOS: i64 = 174;
pub const OP_READ_MAIL: i64 = 176;
/// Take the attachment (silver, items) of a mail. Op 178 is deleting mails: it carries no silver.
pub const OP_TAKE_MAIL: i64 = 180;
// PvP
pub const EVENT_KILLED_PLAYER: i64 = 163;
// Dashboard statistics
pub const EVENT_UPDATE_FAME: i64 = 82;
pub const EVENT_UPDATE_RESPEC: i64 = 84;
pub const EVENT_UPDATE_FACTION: i64 = 86;
pub const EVENT_MIGHT_FAVOR: i64 = 496;
// Fishing: a cast is start -> catch (bite) -> finish, or cancel
pub const OP_FISHING_START: i64 = 316;
pub const OP_FISHING_CATCH: i64 = 319;
pub const OP_FISHING_FINISH: i64 = 322;
pub const OP_FISHING_CANCEL: i64 = 323;
// Rewards and new item objects (the fish that was just caught shows up as a new item)
pub const EVENT_REWARD_GRANTED: i64 = 266;
pub const EVENT_NEW_EQUIPMENT_ITEM: i64 = 30;
pub const EVENT_NEW_SIMPLE_ITEM: i64 = 32;
pub const EVENT_NEW_FURNITURE_ITEM: i64 = 33;

static AUTO_GATHER: AtomicBool = AtomicBool::new(true);

/// Switch for the automatic resource capture (Gathering tab).
pub fn set_auto_gather(on: bool) {
    AUTO_GATHER.store(on, Ordering::Relaxed);
}
const IDLE_GAP_SECS: i64 = 120;
const UNKNOWN: &str = "Unknown";

pub struct Tracker {
    db: Db,
    session: Option<i64>,
    pub character: Option<String>,
    pub balance: Option<i64>,
    last_packet: i64,
    /// Object id of our character in the game world (from the Join response); needed to tell our harvests from other players'.
    pub user_object_id: Option<i64>,
    seen_loot: HashSet<i64>,
    first_seen: [bool; 2],
    /// Id of the PvE run in progress.
    pve: Option<i64>,
    fish: Fishing,
    /// Map id of the zone we are in now (from Join / ChangeCluster), e.g. "3004".
    pub zone: Option<String>,
    /// (kind, code) pairs already written to the log by the discovery log.
    seen_codes: HashSet<(u8, i64)>,
    /// Item objects seen so far: object id -> (item index, amount).
    /// Mail list: mail id -> (mail type text, time stamp).
    mail_info: HashMap<i64, (String, i64)>,
    /// Mails whose content was read (their trade is already stored with item names).
    mail_opened: HashSet<i64>,
    /// After market sale mails were taken without opening: (until when, mails not yet matched to a silver gain).
    mail_take: Option<(i64, usize)>,
    /// Premium status read from the fame events (None until one is seen).
    pub premium: Option<bool>,
    take_seq: i64,
    /// The first market message was written to the log (to check its format).
    market_logged: bool,
    /// Character of the last login (stored), used as a guess when the program starts inside a running game.
    last_character: Option<String>,
    /// The guessed name in use and when it started, until the game's Join confirms or corrects it.
    provisional: Option<(String, i64)>,
}

/// State of the cast in progress.
#[derive(Default)]
struct Fishing {
    rod: i64,
    bite: bool,
    success: Option<bool>,
    recorded: bool,
    rewards: Vec<(i64, i64)>,
    seen: Vec<(i64, i64)>,
}

impl Tracker {
    pub fn new(db: Db) -> Self {
        let pve = db.active_pve().ok().flatten().map(|r| r.id);
        // the program may be started while the game is already running: assume the zone of the last run until the game says otherwise
        let zone = db.get_kv("zone");
        let last_character = db.get_kv("character").filter(|c| !c.is_empty() && c != UNKNOWN);
        Self { db, pve, fish: Fishing::default(), zone, seen_codes: HashSet::new(), mail_info: HashMap::new(), mail_opened: HashSet::new(), mail_take: None, premium: None, take_seq: 0, market_logged: false, last_character, provisional: None, session: None, character: None, balance: None, last_packet: i64::MIN / 2, user_object_id: None, seen_loot: HashSet::new(), first_seen: [false; 2] }
    }

    pub fn db(&self) -> &Db {
        &self.db
    }

    /// Current login session (if any), used to tag gathering entries.
    /// False while the character name is only a guess or unknown (shown as a hint in the header).
    pub fn name_confirmed(&self) -> bool {
        self.provisional.is_none() && self.character.as_deref() != Some(UNKNOWN)
    }

    pub fn session_id(&self) -> Option<i64> {
        self.session
    }

    /// Unix time of the last game packet seen.
    pub fn last_packet(&self) -> i64 {
        self.last_packet
    }

    pub fn touch(&mut self, now: i64) {
        self.last_packet = now;
    }

    /// Dispatches a decoded Photon message.
    pub fn handle(&mut self, now: i64, msg: &Message) {
        self.discover(msg);
        if let Message::Response { params, .. } = msg {
            self.try_market_scan(now, params);
        }
        match msg {
            Message::Event { code, params } if *code == EVENT_UPDATE_MONEY => {
                if let Some(s) = silver(params, 1) {
                    self.on_balance(now, s);
                }
            }
            Message::Response { code, params } if *code == OP_JOIN => {
                self.user_object_id = params.get(&0).and_then(|v| v.as_i64());
                if let Some(z) = params.get(&8).and_then(|v| v.as_str()) {
                    self.set_zone(now, z);
                }
                if let Some(s) = silver(params, 33) {
                    let name = params.get(&2).and_then(|v| v.as_str());
                    self.on_join(now, name, s);
                }
            }
            Message::Response { code, params } if *code == OP_CHANGE_CLUSTER => {
                if let Some(z) = params.get(&0).and_then(|v| v.as_str()) {
                    log::info(format!("Zone: {z}"));
                    self.set_zone(now, z);
                }
            }
            Message::Event { code, params } if *code == EVENT_HARVEST_FINISHED => self.on_harvest(now, params),
            Message::Event { code, params } if *code == EVENT_OTHER_GRABBED_LOOT => self.on_loot(now, params),
            Message::Event { code, params } if *code == EVENT_DIED => self.on_died(now, params),
            Message::Event { code, params } if *code == EVENT_KILLED_PLAYER => self.log_kill(now, params),
            Message::Response { code, params } if *code == OP_GET_MAIL_INFOS => self.on_mail_infos(params),
            Message::Response { code, params } if *code == OP_READ_MAIL => self.on_mail_read(now, params),
            Message::Request { code, params } if *code == OP_TAKE_MAIL => self.on_mail_take(now, params),
            Message::Event { code, params } if *code == EVENT_UPDATE_FAME => self.on_fame(now, params),
            Message::Event { code, params } if *code == EVENT_UPDATE_RESPEC => self.stat(now, "respec", params, 2),
            Message::Event { code, params } if *code == EVENT_UPDATE_FACTION => {
                let faction = params.get(&0).and_then(|v| v.as_i64()).unwrap_or(0);
                if (1..=6).contains(&faction) {
                    self.stat(now, &format!("faction{faction}"), params, 1);
                }
            }
            Message::Event { code, params } if *code == EVENT_MIGHT_FAVOR => {
                self.stat(now, "might", params, 1);
                self.stat(now, "favor", params, 4);
            }
            Message::Request { code, params } if [OP_FISHING_START, OP_FISHING_CATCH, OP_FISHING_FINISH, OP_FISHING_CANCEL].contains(code) => self.on_fishing_op(now, *code, params),
            Message::Event { code, params } if *code == EVENT_REWARD_GRANTED => self.on_reward(now, params),
            Message::Event { code, params } if self.fish.bite && [EVENT_NEW_SIMPLE_ITEM, EVENT_NEW_EQUIPMENT_ITEM, EVENT_NEW_FURNITURE_ITEM].contains(code) => {
                let item = params.get(&1).and_then(|v| v.as_i64()).unwrap_or(-1);
                if item > 0 && item != self.fish.rod {
                    self.fish.seen.push((item, params.get(&2).and_then(|v| v.as_i64()).unwrap_or(1).max(1)));
                }
            }
            _ => {}
        }
    }

    /// Discovery log: the first time each request / event / response code is seen, one line with a short
    /// look at its parameters. Lets us find the right codes when a game patch moves them.
    fn discover(&mut self, msg: &Message) {
        let (kind, name, code, params) = match msg {
            Message::Request { code, params } => (0u8, "Request", *code, params),
            Message::Response { code, params } => (1, "Response", *code, params),
            Message::Event { code, params } => (2, "Event", *code, params),
        };
        if !self.seen_codes.insert((kind, code)) {
            return;
        }
        let mut keys: Vec<_> = params.iter().collect();
        keys.sort_by_key(|(k, _)| **k);
        let mut s = String::new();
        for (k, v) in keys {
            let v = format!("{v:?}");
            s.push_str(&format!("{k}={} ", if v.len() > 40 { &v[..40] } else { &v }));
            if s.len() > 200 {
                break;
            }
        }
        log::info(format!("Seen {name} {code}: {s}"));
    }

    /// Saves one fixed-point (x10000) value of an event for the dashboard.
    fn stat(&mut self, now: i64, kind: &str, params: &Params, key: u8) {
        let Some(v) = params.get(&key).and_then(|v| v.as_i64()) else { return };
        let amount = v as f64 / 10_000.0;
        if amount > 0.0 {
            let _ = self.db.add_stat(now, kind, amount);
        }
    }

    /// Fame gained: param 2 fame with zone multiplier, param 5 premium (x1.5), param 10 satchel fame.
    fn on_fame(&mut self, now: i64, params: &Params) {
        let fix = |k: u8| params.get(&k).and_then(|v| v.as_i64()).unwrap_or(0) as f64 / 10_000.0;
        let premium = matches!(params.get(&5), Some(crate::photon::Value::Bool(true)));
        if let Some(crate::photon::Value::Bool(b)) = params.get(&5)
            && self.premium != Some(*b) {
                self.premium = Some(*b);
                let _ = self.db.fix_trade_tax(if *b { 4 } else { 8 });
                log::info(format!("Premium account detected from fame: {}", if *b { "yes (market tax 4 %)" } else { "no (market tax 8 %)" }));
            }
        let base = fix(2);
        let gained = if premium { base * 1.5 } else { base } + fix(10);
        if gained > 0.0 {
            let _ = self.db.add_stat(now, "fame", gained);
        }
    }

    /// Fishing requests: start (param 2 = rod), catch (a fish bites), finish (param 1 = success), cancel (cast over).
    fn on_fishing_op(&mut self, now: i64, code: i64, params: &Params) {
        match code {
            OP_FISHING_START => {
                self.fish_flush(now);
                self.fish = Fishing { rod: params.get(&2).and_then(|v| v.as_i64()).unwrap_or(0), ..Fishing::default() };
            }
            OP_FISHING_CATCH => {
                self.fish.bite = true;
                self.fish.success = None;
                self.fish.recorded = false;
                self.fish.rewards.clear();
                self.fish.seen.clear();
            }
            OP_FISHING_FINISH => {
                let ok = matches!(params.get(&1), Some(crate::photon::Value::Bool(true)));
                if self.fish.bite {
                    self.fish.success = Some(ok);
                    if ok {
                        self.fish_record(now);
                    } else {
                        let _ = self.db.add_fish(now, crate::db::FISH_LOST, 1);
                        log::info("Fishing: the fish got away");
                        self.fish.bite = false;
                    }
                }
            }
            _ => self.fish_flush(now), // cancel: the cast is over
        }
    }

    fn on_reward(&mut self, now: i64, params: &Params) {
        if !self.fish.bite {
            return;
        }
        let item = params.get(&1).and_then(|v| v.as_i64()).unwrap_or(-1);
        let qty = params.get(&3).and_then(|v| v.as_i64()).unwrap_or(1).max(1);
        if item > 0 {
            self.fish.rewards.push((item, qty));
            self.fish_record(now);
        }
    }

    /// Saves the confirmed catch once the cast is known to have succeeded.
    fn fish_record(&mut self, now: i64) {
        if self.fish.success != Some(true) || self.fish.rewards.is_empty() {
            return;
        }
        for (item, qty) in std::mem::take(&mut self.fish.rewards) {
            self.log_loot(now, item, qty, "fish");
            match self.db.add_fish(now, item, qty) {
                Ok(()) => log::info(format!("Fishing: caught {qty} x item #{item}")),
                Err(e) => log::error(format!("Fishing save failed: {e}")),
            }
            self.fish.recorded = true;
        }
    }

    /// End of a cast: if no reward event was seen, fall back to the items that appeared during the catch.
    fn fish_flush(&mut self, now: i64) {
        self.fish_record(now);
        if self.fish.bite && self.fish.success == Some(true) && !self.fish.recorded {
            self.fish.rewards = std::mem::take(&mut self.fish.seen);
            self.fish_record(now);
        }
        self.fish.bite = false;
    }

    fn add_resource(&mut self, now: i64, item: i64, qty: i64, source: &str) -> bool {
        let Some(r) = resources::lookup(item) else { return false };
        if qty <= 0 {
            return false;
        }
        match self.db.add_gather_auto(self.session, now, r.key, r.tier, r.enchant, qty) {
            Ok(()) => log::info(format!("Auto gathered ({source}): {qty} x {} T{}.{}", r.key, r.tier, r.enchant)),
            Err(e) => log::error(format!("Auto gather save failed: {e}")),
        }
        true
    }

    /// Counts an item for the running PvE run (if any).
    fn pve_add(&mut self, item: i64, qty: i64) {
        if let Some(run) = self.pve
            && qty > 0 {
                let _ = self.db.add_pve_item(run, item, qty);
            }
    }

    /// Own harvest finished: params 0 user object id, 4 item index, 5/6/7 standard / collector / premium amount.
    fn on_harvest(&mut self, now: i64, params: &Params) {
        let uid = params.get(&0).and_then(|v| v.as_i64());
        if !self.first_seen[0] {
            // proves that the event number matches the running game version
            self.first_seen[0] = true;
            log::info(format!("First harvest event seen (code {EVENT_HARVEST_FINISHED}): user {uid:?}, item {:?}, own id {:?}", params.get(&4), self.user_object_id));
        }
        if uid.is_none() || uid != self.user_object_id {
            return; // another player's harvest, or our own id is not known yet
        }
        let Some(item) = params.get(&4).and_then(|v| v.as_i64()) else { return };
        let qty: i64 = [5u8, 6, 7].iter().filter_map(|k| params.get(k).and_then(|v| v.as_i64())).sum();
        self.pve_add(item, qty);
        self.log_loot(now, item, qty, "harvest");
        if AUTO_GATHER.load(Ordering::Relaxed) {
            self.add_resource(now, item, qty, "harvest");
        }
    }

    /// Loot picked up by someone: params 2 looter name, 3 silver flag, 4 item index, 5 quantity. Only our own loot counts.
    fn on_loot(&mut self, now: i64, params: &Params) {
        let looter = params.get(&2).and_then(|v| v.as_str());
        if !self.first_seen[1] {
            self.first_seen[1] = true;
            log::info(format!("First loot event seen (code {EVENT_OTHER_GRABBED_LOOT}): looter {looter:?}, item {:?}, own name {:?}", params.get(&4), self.character));
        }
        if looter.is_none() || looter != self.character.as_deref() {
            return;
        }
        let qty = params.get(&5).and_then(|v| v.as_i64());
        if params.get(&3) == Some(&crate::photon::Value::Bool(true)) {
            // silver loot: only the PvE run counts it (the silver log has its own tracking)
            if let Some(q) = qty {
                self.pve_add(crate::db::PVE_SILVER, q / 10_000);
            }
            return;
        }
        let (Some(item), Some(qty)) = (params.get(&4).and_then(|v| v.as_i64()), qty) else { return };
        self.pve_add(item, qty);
        self.log_loot(now, item, qty, "loot");
        if !AUTO_GATHER.load(Ordering::Relaxed) {
            return;
        }
        if !self.add_resource(now, item, qty, "loot") && self.seen_loot.insert(item) {
            // helps to find out what an unexpected item is (look the number up in the game's item list)
            log::info(format!("Loot item #{item} x{qty} is not a raw resource (ignored)"));
        }
    }

    /// Our character died: remember it on the running PvE run so the UI can ask for the loss.
    fn on_died(&mut self, now: i64, params: &Params) {
        let name = params.get(&2).and_then(|v| v.as_str());
        if name.is_none() || name != self.character.as_deref() {
            return;
        }
        self.log_death(now, params);
        if let Some(run) = self.pve {
            let _ = self.db.mark_pve_died(run);
            log::info("Character died during a PvE run");
        }
    }

    #[cfg(test)]
    pub fn pve_active(&self) -> Option<i64> {
        self.pve
    }

    pub fn start_pve(&mut self, name: &str, now: i64) -> Option<i64> {
        if self.pve.is_some() {
            return self.pve;
        }
        let character = self.character.clone().unwrap_or_default();
        self.pve = self.db.start_pve(name.trim(), &character, now).ok();
        log::info(format!("PvE run started: '{}'", name.trim()));
        self.pve
    }

    /// Ends the active run, freezing the given prices (item index -> unit price). Returns the total value.
    pub fn stop_pve(&mut self, now: i64, prices: &std::collections::HashMap<i64, i64>) -> Option<i64> {
        let run = self.pve.take()?;
        let total = self.db.stop_pve(run, now, prices).ok();
        log::info(format!("PvE run stopped, estimated value {total:?}"));
        total
    }

    pub fn on_join(&mut self, now: i64, name: Option<&str>, silver: i64) {
        let name = name.filter(|n| !n.trim().is_empty()).unwrap_or(UNKNOWN);
        // the name guessed at start-up is confirmed or corrected by the first Join
        if let Some((guess, since)) = self.provisional.take()
            && name != UNKNOWN && guess != name {
                if let Some(id) = self.session {
                    let _ = self.db.rename_session(id, name);
                }
                self.db.rename_character(&guess, name, since);
                log::info(format!("Guessed character '{guess}' was wrong, it is '{name}'"));
                self.character = Some(name.to_string());
            }
        let stale = now - self.last_packet > IDLE_GAP_SECS;
        let same_login = self.session.is_some()
            && !stale
            && (self.character.as_deref() == Some(name) || self.character.as_deref() == Some(UNKNOWN));

        if same_login {
            // the character name arrived after the session had been started under the placeholder name
            if let (Some(id), Some(UNKNOWN)) = (self.session, self.character.as_deref()) {
                let _ = self.db.rename_session(id, name);
            }
        } else {
            if let Some(id) = self.session {
                let _ = self.db.end_session(id, if self.last_packet > 0 { self.last_packet } else { now });
            }
            self.session = self.db.start_session(name, now).ok();
            self.balance = None; // new login: balance is only a baseline
        }
        log::info(format!("Join: character '{name}', silver {silver}, {}", if same_login { "same login (map change)" } else { "new session" }));
        if same_login && self.character.as_deref() == Some(UNKNOWN) && name != UNKNOWN {
            self.db.rename_character(UNKNOWN, name, self.last_packet.min(now) - 86_400);
        }
        if name != UNKNOWN {
            self.db.set_kv("character", name);
            self.last_character = Some(name.to_string());
        }
        self.character = Some(name.to_string());
        self.db.set_writer(name);
        self.apply(now, silver);
    }

    pub fn on_balance(&mut self, now: i64, silver: i64) {
        if self.session.is_none() {
            // App started after the game login: no Join seen, create a session lazily.
            // The character of the last login is the best guess; the next Join (zone change) confirms or corrects it.
            let name = self.last_character.clone().unwrap_or_else(|| UNKNOWN.to_string());
            self.provisional = (name != UNKNOWN).then(|| (name.clone(), now));
            self.character = Some(name.clone());
            self.db.set_writer(&name);
            self.session = self.db.start_session(&name, now).ok();
        }
        self.apply(now, silver);
    }

    fn apply(&mut self, now: i64, silver: i64) {
        if let (Some(prev), Some(id)) = (self.balance, self.session)
            && prev != silver {
                log::info(format!("Silver {:+} -> balance {}", silver - prev, silver));
                let _ = self.db.add_change(id, now, silver - prev, silver);
                if silver > prev {
                    self.on_mail_silver(now, silver - prev);
                }
                crate::tray::large_change(silver - prev, silver);
            }
        self.balance = Some(silver);
    }
}

/// Silver values are sent as fixed point (x10000).
fn silver(params: &Params, key: u8) -> Option<i64> {
    params.get(&key)?.as_i64().map(|v| v / 10_000)
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::{Local, TimeZone};

    fn tracker() -> Tracker {
        Tracker::new(Db::memory().unwrap())
    }

    fn today() -> chrono::NaiveDate {
        Local::now().date_naive()
    }

    #[test]
    fn counts_gained_and_spent() {
        let mut t = tracker();
        let now = Local::now().timestamp();
        t.touch(now);
        t.on_join(now, Some("Bob"), 1_000);
        t.on_balance(now + 1, 1_500); // +500
        t.on_balance(now + 2, 1_200); // -300
        t.on_balance(now + 3, 1_200); // no change
        assert_eq!(t.db().day_totals(today()).unwrap(), (500, 300));
        assert_eq!(t.balance, Some(1_200));
    }

    #[test]
    fn map_change_keeps_session_and_new_login_starts_one() {
        let mut t = tracker();
        let now = Local::now().timestamp();
        t.touch(now);
        t.on_join(now, Some("Bob"), 1_000);
        t.touch(now + 10);
        t.on_join(now + 10, Some("Bob"), 1_000); // map change
        assert_eq!(t.db().day_sessions(today()).unwrap().len(), 1);

        t.touch(now + 20);
        t.on_join(now + 20, Some("Alice"), 50); // different character => new session, no fake delta
        let s = t.db().day_sessions(today()).unwrap();
        assert_eq!(s.len(), 2);
        assert_eq!(t.db().day_totals(today()).unwrap(), (0, 0));

        // game restart: long silence then same character joins => new session
        t.touch(now + 30);
        t.on_join(now + 30 + IDLE_GAP_SECS + 5, Some("Alice"), 80);
        assert_eq!(t.db().day_sessions(today()).unwrap().len(), 3);
    }

    #[test]
    fn today_only() {
        let mut t = tracker();
        let yesterday = Local::now().timestamp() - 2 * 86_400;
        t.touch(yesterday);
        t.on_join(yesterday, Some("Bob"), 100);
        t.on_balance(yesterday + 1, 900);
        assert_eq!(t.db().day_totals(today()).unwrap(), (0, 0));
        let y = Local.timestamp_opt(yesterday, 0).unwrap().date_naive();
        assert_eq!(t.db().day_totals(y).unwrap(), (800, 0));
    }

    fn msg_event(code: i64, kv: Vec<(u8, crate::photon::Value)>) -> Message {
        Message::Event { code, params: kv.into_iter().collect() }
    }

    #[test]
    fn auto_gathers_only_own_resources() {
        use crate::photon::Value::{Bool, Int, Str};
        let mut t = tracker();
        let now = Local::now().timestamp();
        t.touch(now);
        let join = Message::Response { code: OP_JOIN, params: [(0u8, Int(555)), (2, Str("Bob".into())), (33, Int(10_000_000))].into_iter().collect() };
        t.handle(now, &join);
        assert_eq!(t.user_object_id, Some(555));
        // own harvest: 3 standard + 1 bonus of T4_WOOD (index 950)
        t.handle(now, &msg_event(EVENT_HARVEST_FINISHED, vec![(0, Int(555)), (4, Int(950)), (5, Int(3)), (6, Int(1)), (7, Int(0))]));
        // someone else's harvest is ignored
        t.handle(now, &msg_event(EVENT_HARVEST_FINISHED, vec![(0, Int(999)), (4, Int(950)), (5, Int(9))]));
        // own loot of the same item stacks into the same row; other looter and silver loot are ignored
        t.handle(now + 5, &msg_event(EVENT_OTHER_GRABBED_LOOT, vec![(2, Str("Bob".into())), (4, Int(950)), (5, Int(2))]));
        t.handle(now + 5, &msg_event(EVENT_OTHER_GRABBED_LOOT, vec![(2, Str("Eve".into())), (4, Int(950)), (5, Int(7))]));
        t.handle(now + 5, &msg_event(EVENT_OTHER_GRABBED_LOOT, vec![(2, Str("Bob".into())), (3, Bool(true)), (5, Int(5000))]));
        t.handle(now + 5, &msg_event(EVENT_OTHER_GRABBED_LOOT, vec![(2, Str("Bob".into())), (4, Int(1)), (5, Int(1))])); // not a resource
        let rows = t.db().day_gathers(today()).unwrap();
        assert_eq!(rows.len(), 1);
        assert_eq!((rows[0].resource.as_str(), rows[0].tier, rows[0].quantity), ("wood", 4, 6));
        // silver untouched
        assert_eq!(t.db().day_totals(today()).unwrap(), (0, 0));
    }

    #[test]
    fn pve_run_counts_loot_value_and_death() {
        use crate::photon::Value::{Bool, Int, Str};
        let mut t = tracker();
        let now = Local::now().timestamp();
        t.touch(now);
        t.handle(now, &Message::Response { code: OP_JOIN, params: [(0u8, Int(7)), (2, Str("Bob".into())), (33, Int(10_000_000))].into_iter().collect() });
        // loot before the run starts is not counted
        t.handle(now, &msg_event(EVENT_OTHER_GRABBED_LOOT, vec![(2, Str("Bob".into())), (4, Int(950)), (5, Int(1))]));
        let run = t.start_pve("XP farming", now).unwrap();
        t.handle(now + 1, &msg_event(EVENT_OTHER_GRABBED_LOOT, vec![(2, Str("Bob".into())), (4, Int(950)), (5, Int(4))]));
        t.handle(now + 2, &msg_event(EVENT_OTHER_GRABBED_LOOT, vec![(2, Str("Bob".into())), (4, Int(950)), (5, Int(6))]));
        t.handle(now + 2, &msg_event(EVENT_OTHER_GRABBED_LOOT, vec![(2, Str("Eve".into())), (4, Int(950)), (5, Int(50))]));
        t.handle(now + 3, &msg_event(EVENT_OTHER_GRABBED_LOOT, vec![(2, Str("Bob".into())), (3, Bool(true)), (5, Int(1_550_000))])); // 155 silver
        t.handle(now + 4, &msg_event(EVENT_HARVEST_FINISHED, vec![(0, Int(7)), (4, Int(951)), (5, Int(2))]));
        t.handle(now + 5, &msg_event(EVENT_DIED, vec![(2, Str("Bob".into()))]));
        let items = t.db().pve_items(run).unwrap();
        assert_eq!(items, vec![(0, 155, None), (950, 10, None), (951, 2, None)]);
        assert!(t.db().pve_run(run).unwrap().unwrap().died);
        let prices: std::collections::HashMap<i64, i64> = [(950, 100), (951, 300)].into_iter().collect();
        let total = t.stop_pve(now + 10, &prices).unwrap();
        assert_eq!(total, 155 + 10 * 100 + 2 * 300);
        assert!(t.pve_active().is_none());
        let done = t.db().finished_pve(10).unwrap();
        assert_eq!(done.len(), 1);
        assert_eq!(done[0].total, Some(total));
        // later price changes do not touch the saved run
        assert_eq!(t.db().pve_items(run).unwrap()[1], (950, 10, Some(100)));
    }

    #[test]
    fn fishing_records_catch_and_lost_fish() {
        use crate::photon::Value::*;
        let mut t = tracker();
        let now = chrono::Local::now().timestamp();
        let req = |code: i64, kv: Vec<(u8, crate::photon::Value)>| Message::Request { code, params: kv.into_iter().collect() };
        t.handle(now, &req(OP_FISHING_START, vec![(0, Int(1)), (2, Int(777))]));
        t.handle(now, &req(OP_FISHING_CATCH, vec![(0, Int(5))]));
        t.handle(now, &req(318, vec![(2, Bool(true))]));
        t.handle(now, &req(320, vec![]));
        t.handle(now, &req(321, vec![]));
        t.handle(now, &msg_event(EVENT_REWARD_GRANTED, vec![(1, Int(950)), (3, Int(2))]));
        t.handle(now, &req(OP_FISHING_FINISH, vec![(1, Bool(true))]));
        t.handle(now, &req(OP_FISHING_CANCEL, vec![]));
        // second cast: the fish escapes
        t.handle(now + 5, &req(OP_FISHING_START, vec![(0, Int(2)), (2, Int(777))]));
        t.handle(now + 6, &req(OP_FISHING_CATCH, vec![(0, Int(6))]));
        t.handle(now + 7, &req(OP_FISHING_FINISH, vec![(1, Bool(false))]));
        // third cast: no reward event, only an item that appeared (fallback)
        t.handle(now + 9, &req(OP_FISHING_START, vec![(0, Int(3)), (2, Int(777))]));
        t.handle(now + 10, &req(OP_FISHING_CATCH, vec![(0, Int(7))]));
        t.handle(now + 10, &msg_event(EVENT_NEW_SIMPLE_ITEM, vec![(0, Int(99)), (1, Int(951)), (2, Int(1))]));
        t.handle(now + 11, &req(OP_FISHING_FINISH, vec![(1, Bool(true))]));
        t.handle(now + 11, &req(OP_FISHING_CANCEL, vec![]));
        let day = chrono::Local::now().date_naive();
        let mut fish = t.db().day_fish(day).unwrap();
        fish.sort();
        assert_eq!(fish, vec![(950, 2), (951, 1)]);
        assert_eq!(t.db().day_fish_lost(day).unwrap(), 1);
    }

    #[test]
    fn zone_follows_join_and_change_cluster() {
        use crate::photon::Value::*;
        let mut t = tracker();
        let now = chrono::Local::now().timestamp();
        assert_eq!(t.zone, None);
        t.handle(now, &Message::Response { code: OP_JOIN, params: [(0u8, Int(1)), (2, Str("Bob".into())), (8, Str("3004".into())), (33, Int(10_000_000))].into_iter().collect() });
        assert_eq!(t.zone.as_deref(), Some("3004"));
        t.handle(now + 1, &Message::Response { code: OP_CHANGE_CLUSTER, params: [(0u8, Str("3206".into()))].into_iter().collect() });
        assert_eq!(t.zone.as_deref(), Some("3206"));
    }

    #[test]
    fn sales_keep_the_tax_they_had() {
        use crate::photon::Value::*;
        let mut t = tracker();
        let now = chrono::Local::now().timestamp();
        let day = chrono::Local::now().date_naive();
        let sell = |t: &mut Tracker, id: i64| {
            t.handle(now, &Message::Response { code: OP_GET_MAIL_INFOS, params: [(3u8, Ints(vec![id])), (11, Strs(vec!["MARKETPLACE_SELLORDER_FINISHED_SUMMARY".into()])), (12, Ints(vec![now]))].into_iter().collect() });
            t.handle(now, &Message::Response { code: OP_READ_MAIL, params: [(0u8, Int(id)), (1, Str("1|T4_BAG|1000000|1000000".into()))].into_iter().collect() });
        };
        let fame = |t: &mut Tracker, premium: bool| t.handle(now, &msg_event(EVENT_UPDATE_FAME, vec![(2, Int(400_000)), (5, Bool(premium))]));
        sell(&mut t, 1); // premium not known yet
        assert_eq!(t.db().day_trades(day).unwrap()[0].tax, None);
        fame(&mut t, true); // detected: the earlier sale gets 4 %
        sell(&mut t, 2);
        fame(&mut t, false); // premium ran out: old sales stay at 4 %, new ones get 8 %
        sell(&mut t, 3);
        let mut taxes: Vec<Option<i64>> = t.db().day_trades(day).unwrap().iter().map(|r| r.tax).collect();
        taxes.sort();
        assert_eq!(taxes, vec![Some(4), Some(4), Some(8)]);
    }

    #[test]
    fn dashboard_stats_are_counted() {
        use crate::photon::Value::*;
        let mut t = tracker();
        let now = chrono::Local::now().timestamp();
        // 40.0 fame with premium = 60, plus 10.0 satchel fame
        t.handle(now, &msg_event(EVENT_UPDATE_FAME, vec![(1, Int(51_000_000_000)), (2, Int(400_000)), (5, Bool(true)), (10, Int(100_000))]));
        t.handle(now, &msg_event(EVENT_UPDATE_RESPEC, vec![(2, Int(25_000))]));
        t.handle(now, &msg_event(EVENT_UPDATE_FACTION, vec![(0, Int(2)), (1, Int(120_000))]));
        t.handle(now, &msg_event(EVENT_UPDATE_FACTION, vec![(0, Int(9)), (1, Int(999_000))])); // unknown faction: ignored
        t.handle(now, &msg_event(EVENT_MIGHT_FAVOR, vec![(1, Int(30_000)), (4, Int(70_000))]));
        let m = t.db().day_stats(chrono::Local::now().date_naive()).unwrap();
        assert_eq!(m.get("fame").copied(), Some(70.0));
        assert_eq!(m.get("respec").copied(), Some(2.5));
        assert_eq!(m.get("faction2").copied(), Some(12.0));
        assert!(!m.contains_key("faction9"));
        assert_eq!(m.get("might").copied(), Some(3.0));
        assert_eq!(m.get("favor").copied(), Some(7.0));
    }

    #[test]
    fn zone_history_loot_log_and_pvp_log() {
        use crate::photon::Value::*;
        let mut t = tracker();
        let now = chrono::Local::now().timestamp();
        let day = chrono::Local::now().date_naive();
        t.handle(now, &Message::Response { code: OP_JOIN, params: [(0u8, Int(7)), (2, Str("Bob".into())), (8, Str("3004".into())), (33, Int(10_000_000))].into_iter().collect() });
        // map change re-sends Join for the same zone: no second entry; a real change adds one
        t.handle(now + 1, &Message::Response { code: OP_JOIN, params: [(0u8, Int(7)), (2, Str("Bob".into())), (8, Str("3004".into())), (33, Int(10_000_000))].into_iter().collect() });
        t.handle(now + 2, &Message::Response { code: OP_CHANGE_CLUSTER, params: [(0u8, Str("3206".into()))].into_iter().collect() });
        // own loot and harvest go to the loot log, other players' do not
        t.handle(now + 3, &msg_event(EVENT_OTHER_GRABBED_LOOT, vec![(2, Str("Bob".into())), (4, Int(950)), (5, Int(3))]));
        t.handle(now + 3, &msg_event(EVENT_OTHER_GRABBED_LOOT, vec![(2, Str("Eve".into())), (4, Int(950)), (5, Int(9))]));
        t.handle(now + 4, &msg_event(EVENT_HARVEST_FINISHED, vec![(0, Int(7)), (4, Int(951)), (5, Int(2))]));
        let mut loot = t.db().day_loot(day).unwrap();
        loot.sort();
        assert_eq!(loot, vec![(950, 3), (951, 2)]);
        // a kill by us and our own death
        t.handle(now + 5, &msg_event(EVENT_KILLED_PLAYER, vec![(0, Int(7)), (1, Int(99)), (2, Str("Victim".into()))]));
        t.handle(now + 5, &msg_event(EVENT_KILLED_PLAYER, vec![(0, Int(8)), (1, Int(99)), (2, Str("Other".into()))])); // not ours
        t.handle(now + 6, &msg_event(EVENT_DIED, vec![(2, Str("Bob".into())), (10, Str("Killer".into())), (11, Str("Guild".into()))]));
        let pvp = t.db().recent_pvp(10).unwrap();
        assert_eq!(pvp.len(), 2);
        assert!(pvp.iter().any(|r| r.kind == "death" && r.other == "Killer" && r.guild == "Guild" && r.zone == "3206"));
        assert!(pvp.iter().any(|r| r.kind == "kill" && r.other == "Victim"));
    }

    #[test]
    fn market_mails_become_trades() {
        use crate::photon::Value::*;
        let mut t = tracker();
        let now = chrono::Local::now().timestamp();
        let day = chrono::Local::now().date_naive();
        // mail list, then the opened sell mail: 5 x T4_BAG for 12 345.0 silver
        t.handle(now, &Message::Response { code: OP_GET_MAIL_INFOS, params: [(3u8, Ints(vec![500, 501])), (11, Strs(vec!["MARKETPLACE_SELLORDER_FINISHED_SUMMARY".into(), "OTHER".into()])), (12, Ints(vec![now, now]))].into_iter().collect() });
        t.handle(now, &Message::Response { code: OP_READ_MAIL, params: [(0u8, Int(500)), (1, Str("5|T4_BAG|123450000|24690000".into()))].into_iter().collect() });
        t.handle(now, &Message::Response { code: OP_READ_MAIL, params: [(0u8, Int(500)), (1, Str("5|T4_BAG|123450000|24690000".into()))].into_iter().collect() }); // read twice: one trade
        t.handle(now, &Message::Response { code: OP_READ_MAIL, params: [(0u8, Int(501)), (1, Str("1|T4_BAG|10000|10000".into()))].into_iter().collect() }); // not a market mail
        let trades = t.db().day_trades(day).unwrap();
        assert_eq!(trades.len(), 1);
        assert_eq!((trades[0].kind.as_str(), trades[0].item.as_str(), trades[0].qty, trades[0].total), ("sold", "T4_BAG", 5, 12_345));

        // a buy mail whose content sits in a list parameter
        t.handle(now, &Message::Response { code: OP_READ_MAIL, params: [(0u8, Int(700)), (1, Str("MARKETPLACE_BUYORDER_FINISHED_SUMMARY".into())), (4, Strs(vec!["3|T4_BAG|30000|10000".into()]))].into_iter().collect() });
        assert_eq!(t.db().day_trades(day).unwrap().len(), 2);
    }

    #[test]
    fn sales_taken_without_opening_are_counted_from_the_silver() {
        use crate::photon::Value::*;
        let mut t = tracker();
        let now = chrono::Local::now().timestamp();
        let day = chrono::Local::now().date_naive();
        t.on_join(now, Some("Alice"), 1000);
        t.handle(now, &Message::Response { code: OP_GET_MAIL_INFOS, params: [(3u8, Ints(vec![600, 601, 602])), (11, Strs(vec!["MARKETPLACE_SELLORDER_FINISHED_SUMMARY".into(), "MARKETPLACE_SELLORDER_FINISHED_SUMMARY".into(), "OTHER".into()])), (12, Ints(vec![now, now, now]))].into_iter().collect() });
        t.handle(now + 1, &Message::Request { code: OP_TAKE_MAIL, params: [(0u8, Int(600)), (2, Ints(vec![600, 601, 602]))].into_iter().collect() });
        t.on_balance(now + 2, 3000); // +2000 from the two sales
        t.on_balance(now + 3, 3500); // later silver is not a sale
        let rows = t.db().day_trades(day).unwrap();
        assert_eq!(rows.len(), 1);
        assert_eq!((rows[0].kind.as_str(), rows[0].total), ("received", 2000));
        // nothing is taken without a request
        t.on_balance(now + 100, 9000);
        assert_eq!(t.db().day_trades(day).unwrap().len(), 1);
    }

    #[test]
    fn the_last_character_is_the_guess_when_the_program_starts_in_a_running_game() {
        let db = Db::memory().unwrap();
        db.set_kv("character", "Alice");
        let mut t = Tracker::new(db);
        let now = chrono::Local::now().timestamp();
        let day = today();
        t.on_balance(now, 1000);
        t.on_balance(now + 1, 1500); // no Join yet: counted for the remembered character
        assert_eq!(t.character.as_deref(), Some("Alice"));
        assert!(!t.name_confirmed());
        assert_eq!(t.db().day_totals(day).unwrap(), (500, 0));
        // the game says it is Bob: the rows move to Bob
        t.on_join(now + 5, Some("Bob"), 1500);
        assert!(t.name_confirmed());
        t.db().set_view(Some("Alice".into()));
        assert_eq!(t.db().day_totals(day).unwrap(), (0, 0));
        t.db().set_view(Some("Bob".into()));
        assert_eq!(t.db().day_totals(day).unwrap(), (500, 0));
        assert_eq!(t.db().get_kv("character").as_deref(), Some("Bob"));
    }

    #[test]
    fn a_right_guess_is_just_confirmed() {
        let db = Db::memory().unwrap();
        db.set_kv("character", "Alice");
        let mut t = Tracker::new(db);
        let now = chrono::Local::now().timestamp();
        t.on_balance(now, 1000);
        t.on_balance(now + 1, 1200);
        t.on_join(now + 5, Some("Alice"), 1200);
        assert!(t.name_confirmed());
        assert_eq!(t.db().characters(), vec!["Alice".to_string()]);
    }

    #[test]
    fn every_character_has_its_own_statistics() {
        let mut t = tracker();
        let now = chrono::Local::now().timestamp();
        let day = chrono::Local::now().date_naive();
        t.on_join(now, Some("Alice"), 1000);
        t.on_balance(now + 1, 1500); // Alice +500
        t.db().add_fish(now + 2, 7, 3).unwrap();
        t.db().add_stat(now + 2, "fame", 100.0).unwrap();
        t.on_join(now + 10, Some("Bob"), 50);
        t.on_balance(now + 11, 20); // Bob -30
        t.db().add_fish(now + 12, 7, 5).unwrap();
        t.db().add_stat(now + 12, "fame", 40.0).unwrap();

        t.db().set_view(Some("Alice".into()));
        assert_eq!(t.db().day_totals(day).unwrap(), (500, 0));
        assert_eq!(t.db().day_fish(day).unwrap(), vec![(7, 3)]);
        assert_eq!(t.db().day_stats(day).unwrap().get("fame").copied(), Some(100.0));
        t.db().set_view(Some("Bob".into()));
        assert_eq!(t.db().day_totals(day).unwrap(), (0, 30));
        assert_eq!(t.db().day_fish(day).unwrap(), vec![(7, 5)]);
        assert_eq!(t.db().day_sessions(day).unwrap().len(), 1);
        t.db().set_view(None);
        assert_eq!(t.db().day_totals(day).unwrap(), (500, 30));
        assert_eq!(t.db().day_fish(day).unwrap(), vec![(7, 8)]);
        assert_eq!(t.db().characters(), vec!["Bob".to_string(), "Alice".to_string()]);
    }

    #[test]
    fn lazy_session_when_join_missed() {
        let mut t = tracker();
        let now = Local::now().timestamp();
        t.on_balance(now, 100); // baseline only
        t.on_balance(now + 1, 70);
        assert_eq!(t.db().day_totals(today()).unwrap(), (0, 30));
    }
}
