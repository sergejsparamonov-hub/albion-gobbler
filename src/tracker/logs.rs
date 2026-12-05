//! Extra logs built from game messages: zone history, loot log, market mails (trades), deaths and kills,
//! and storage snapshots (what was in a bank tab / chest the last time it was opened).

use super::*;

/// Zones where opened containers are bank tabs or storage (not loot chests): cities, islands and hideouts.
fn storage_zone(zone: &str) -> bool {
    zone.starts_with("@ISLAND@") || zone.starts_with("@HIDEOUT@") || crate::routes::zone_by_id(zone).map(crate::routes::is_city).unwrap_or(false)
}

/// .NET ticks (100 ns since year 1) or unix seconds -> unix seconds.
fn mail_time(v: i64, fallback: i64) -> i64 {
    const UNIX_EPOCH_TICKS: i64 = 621_355_968_000_000_000;
    let t = if v > 600_000_000_000_000_000 { (v - UNIX_EPOCH_TICKS) / 10_000_000 } else { v };
    if (1_500_000_000..4_000_000_000).contains(&t) { t } else { fallback }
}

impl Tracker {
    /// Remembers the current zone and writes a zone history entry when it really changed.
    pub(super) fn set_zone(&mut self, now: i64, zone: &str) {
        if self.zone.as_deref() != Some(zone) {
            let _ = self.db.add_zone_visit(now, zone);
        }
        self.zone = Some(zone.to_string());
    }

    /// Own loot, harvest or fishing: goes into the daily loot log.
    pub(super) fn log_loot(&mut self, now: i64, item: i64, qty: i64, src: &str) {
        if qty > 0 && item > 0 {
            let _ = self.db.add_loot(now, item, qty, src);
        }
    }

    /// New item objects (id -> item index and amount); needed to know what a container holds.
    pub(super) fn remember_item(&mut self, params: &Params) {
        let (Some(id), Some(item)) = (params.get(&0).and_then(|v| v.as_i64()), params.get(&1).and_then(|v| v.as_i64())) else { return };
        let qty = params.get(&2).and_then(|v| v.as_i64()).unwrap_or(1).max(1);
        if self.items_seen.len() > 300_000 {
            self.items_seen.clear();
        }
        self.items_seen.insert(id, (item, qty));
    }

    /// A container (bank tab, chest, inventory) was attached: param 1 guid, param 3 item object ids per slot.
    pub(super) fn on_container(&mut self, now: i64, params: &Params) {
        let (Some(guid), Some(slots)) = (params.get(&1).and_then(|v| v.as_guid()), params.get(&3).and_then(|v| v.as_ints())) else { return };
        let Some(zone) = self.zone.clone() else { return };
        if !storage_zone(&zone) {
            return;
        }
        let mut items: HashMap<i64, i64> = HashMap::new();
        for id in slots.iter().filter(|s| **s > 0) {
            if let Some((item, qty)) = self.items_seen.get(id) {
                *items.entry(*item).or_default() += qty;
            }
        }
        if items.is_empty() {
            return;
        }
        let list: Vec<(i64, i64)> = items.into_iter().collect();
        match self.db.save_vault(&guid, &zone, now, &list) {
            Ok(()) => log::info(format!("Storage: container {}.. with {} kinds of items saved", &guid[..8], list.len())),
            Err(e) => log::error(format!("Storage save failed: {e}")),
        }
    }

    /// Mail list: param 3 mail ids, 7 subjects, 11 mail types, 12 time stamps.
    pub(super) fn on_mail_infos(&mut self, params: &Params) {
        let (Some(ids), Some(types), Some(times)) = (params.get(&3).and_then(|v| v.as_ints()), params.get(&11).and_then(|v| v.as_strs()), params.get(&12).and_then(|v| v.as_ints())) else { return };
        for ((id, kind), ts) in ids.iter().zip(types).zip(times) {
            self.mail_info.insert(*id, (kind.clone(), *ts));
        }
    }

    /// A mail was opened: market mails become trades. Content: quantity|item|total price|unit price (prices x10000).
    pub(super) fn on_mail_read(&mut self, now: i64, params: &Params) {
        let (Some(id), Some(content)) = (params.get(&0).and_then(|v| v.as_i64()), params.get(&1).and_then(|v| v.as_str())) else { return };
        let Some((kind, ts)) = self.mail_info.get(&id).cloned() else { return };
        let kind = match kind.as_str() {
            "MARKETPLACE_SELLORDER_FINISHED_SUMMARY" => "sold",
            "MARKETPLACE_BUYORDER_FINISHED_SUMMARY" => "bought",
            _ => return,
        };
        let f: Vec<&str> = content.split('|').collect();
        if f.len() < 4 {
            return;
        }
        let qty: i64 = f[0].trim().parse().unwrap_or(0);
        let total: i64 = f[2].trim().parse::<i64>().unwrap_or(0) / 10_000;
        if qty <= 0 || total <= 0 {
            return;
        }
        match self.db.add_trade(id, mail_time(ts, now), kind, f[1].trim(), qty, total) {
            Ok(true) => log::info(format!("Trade ({kind}): {qty} x {} for {total}", f[1].trim())),
            Ok(false) => {}
            Err(e) => log::error(format!("Trade save failed: {e}")),
        }
    }

    /// Our character died (params: 2 name, 3 guild, 10 killed by, 11 killer guild).
    pub(super) fn log_death(&mut self, now: i64, params: &Params) {
        let s = |k: u8| params.get(&k).and_then(|v| v.as_str()).unwrap_or("").to_string();
        let killer = s(10);
        let zone = self.zone.clone().unwrap_or_default();
        let _ = self.db.add_pvp(now, "death", if killer.is_empty() { "?" } else { &killer }, &s(11), &zone);
        log::info(format!("Death logged: killed by {}", if killer.is_empty() { "?" } else { &killer }));
    }

    /// We killed a player: params 0 killer object id, 2 killed player name.
    pub(super) fn log_kill(&mut self, now: i64, params: &Params) {
        let killer = params.get(&0).and_then(|v| v.as_i64());
        if killer.is_none() || killer != self.user_object_id {
            return;
        }
        let name = params.get(&2).and_then(|v| v.as_str()).unwrap_or("?").to_string();
        let zone = self.zone.clone().unwrap_or_default();
        let _ = self.db.add_pvp(now, "kill", &name, "", &zone);
        log::info(format!("Kill logged: {name}"));
    }
}
