//! Extra logs built from game messages: the current zone, the daily loot log, market mails (trades),
//! and deaths and kills (PvP).

use super::*;

/// .NET ticks (100 ns since year 1) or unix seconds -> unix seconds.
fn mail_time(v: i64, fallback: i64) -> i64 {
    const UNIX_EPOCH_TICKS: i64 = 621_355_968_000_000_000;
    let t = if v > 600_000_000_000_000_000 { (v - UNIX_EPOCH_TICKS) / 10_000_000 } else { v };
    if (1_500_000_000..4_000_000_000).contains(&t) { t } else { fallback }
}

impl Tracker {
    /// Remembers the current zone (death log, route planner) and keeps it for the next start of the program.
    pub(super) fn set_zone(&mut self, _now: i64, zone: &str) {
        if self.zone.as_deref() != Some(zone) {
            self.db.set_kv("zone", zone);
        }
        self.zone = Some(zone.to_string());
    }

    /// Own loot, harvest or fishing: goes into the daily loot log.
    pub(super) fn log_loot(&mut self, now: i64, item: i64, qty: i64, src: &str) {
        if qty > 0 && item > 0 {
            let _ = self.db.add_loot(now, item, qty, src);
        }
    }

    /// Mail list: param 3 mail ids, 7 subjects, 11 mail types, 12 time stamps.
    pub(super) fn on_mail_infos(&mut self, params: &Params) {
        let (Some(ids), Some(types), Some(times)) = (params.get(&3).and_then(|v| v.as_ints()), params.get(&11).and_then(|v| v.as_strs()), params.get(&12).and_then(|v| v.as_ints())) else { return };
        for ((id, kind), ts) in ids.iter().zip(types).zip(times) {
            self.mail_info.insert(*id, (kind.clone(), *ts));
        }
        let market = types.iter().filter(|t| t.starts_with("MARKETPLACE_")).count();
        log::info(format!("Mail list: {} mails, {market} from the market", ids.len()));
    }

    /// Mails were taken (the request lists their ids). Market sale mails that were never opened carry no item
    /// data, so the silver that arrives next is recorded as an anonymous sale instead.
    pub(super) fn on_mail_take(&mut self, now: i64, params: &Params) {
        let mut ids: Vec<i64> = params.get(&2).and_then(|v| v.as_ints()).map(|l| l.to_vec()).unwrap_or_default();
        ids.extend(params.get(&0).and_then(|v| v.as_i64()));
        ids.sort_unstable();
        ids.dedup();
        let unread = ids.iter().filter(|id| !self.mail_opened.contains(id) && self.mail_info.get(id).is_some_and(|i| i.0.starts_with("MARKETPLACE_SELLORDER"))).count();
        self.mail_take = (unread > 0).then_some((now + 20, unread));
        if unread > 0 {
            log::info(format!("Taking {unread} market sale mail(s) that were not opened: the silver will be counted without item names"));
        }
    }

    /// Silver arrived: if it follows the taking of unopened sale mails, store it as a sale.
    pub(super) fn on_mail_silver(&mut self, now: i64, gained: i64) {
        let Some((until, left)) = self.mail_take else { return };
        // one silver gain covers all the mails taken in one go
        self.mail_take = None;
        if now > until || gained <= 0 {
            return;
        }
        self.take_seq += 1;
        // negative ids never clash with real mail ids
        let id = -(now * 1000 + self.take_seq % 1000);
        match self.db.add_trade(id, now, "received", "", left as i64, gained, None) {
            Ok(_) => log::info(format!("Trade (silver from {left} unopened sale mail(s)): {gained}")),
            Err(e) => log::error(format!("Trade save failed: {e}")),
        }
    }

    /// A mail was opened: market mails become trades. Content: quantity|item|total price|unit price (prices x10000).
    /// The mail type is param 1 of the answer (or the earlier mail list); the content is found in whichever parameter holds it.
    pub(super) fn on_mail_read(&mut self, now: i64, params: &Params) {
        use crate::photon::Value;
        let Some(id) = params.get(&0).and_then(|v| v.as_i64()) else { return };
        let info = self.mail_info.get(&id).cloned();
        let shown = |v: Option<&crate::photon::Value>| v.map(|v| format!("{v:?}")).unwrap_or_default();
        log::info(format!("Mail {id} opened: type {}", shown(params.get(&1)).chars().take(60).collect::<String>()));
        let kind_name = params.get(&1).and_then(|v| v.as_str()).filter(|s| s.starts_with("MARKETPLACE_")).map(|s| s.to_string()).or_else(|| info.as_ref().map(|i| i.0.clone())).unwrap_or_default();
        let kind = if kind_name.starts_with("MARKETPLACE_SELLORDER") {
            "sold"
        } else if kind_name.starts_with("MARKETPLACE_BUYORDER") {
            "bought"
        } else {
            return;
        };
        let mut texts: Vec<&str> = Vec::new();
        for v in params.values() {
            match v {
                Value::Str(s) => texts.push(s),
                Value::Strs(l) => texts.extend(l.iter().map(|s| s.as_str())),
                _ => {}
            }
        }
        let Some(content) = texts.into_iter().find(|s| s.matches('|').count() >= 3) else {
            log::info(format!("Market mail {id} ({kind_name}) has no readable content"));
            return;
        };
        let f: Vec<&str> = content.split('|').collect();
        let qty: i64 = f[0].trim().parse().unwrap_or(0);
        let total: i64 = f[2].trim().parse::<i64>().unwrap_or(0) / 10_000;
        if qty <= 0 || total <= 0 {
            return;
        }
        self.mail_opened.insert(id);
        let ts = info.map(|i| mail_time(i.1, now)).unwrap_or(now);
        match self.db.add_trade(id, ts, kind, f[1].trim(), qty, total, self.premium.map(|p| if p { 4 } else { 8 })) {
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
