//! Storage for the zone history, daily loot log, trade (mail) log, PvP / death log and storage snapshots.

use super::*;

/// One finished trade read from a market mail.
pub struct TradeRow {
    pub ts: i64,
    /// "sold", "bought", "sell_expired" or "buy_expired"
    pub kind: String,
    pub item: String,
    pub qty: i64,
    /// Total silver of the trade (before taxes).
    pub total: i64,
}

/// A death or a kill of your character.
pub struct PvpRow {
    pub id: i64,
    pub ts: i64,
    /// "death" or "kill"
    pub kind: String,
    pub other: String,
    pub guild: String,
    pub zone: String,
    /// What you lost (silver value), entered by you.
    pub loss: i64,
}

/// A storage container (bank tab, chest...) as last seen.
pub struct VaultRow {
    pub guid: String,
    pub name: String,
    pub zone: String,
    pub ts: i64,
    pub hidden: bool,
    pub items: Vec<(i64, i64)>,
}

impl Db {
    pub(super) fn init_logs(conn: &Connection) -> rusqlite::Result<()> {
        conn.execute_batch(
            "CREATE TABLE IF NOT EXISTS ZoneVisit(
               Id INTEGER PRIMARY KEY AUTOINCREMENT,
               Ts INTEGER NOT NULL,
               Zone TEXT NOT NULL);
             CREATE INDEX IF NOT EXISTS IX_Zone_Ts ON ZoneVisit(Ts);
             CREATE TABLE IF NOT EXISTS LootLog(
               Id INTEGER PRIMARY KEY AUTOINCREMENT,
               Ts INTEGER NOT NULL,
               ItemIndex INTEGER NOT NULL,
               Quantity INTEGER NOT NULL,
               Src TEXT NOT NULL);
             CREATE INDEX IF NOT EXISTS IX_Loot_Ts ON LootLog(Ts);
             CREATE TABLE IF NOT EXISTS Trade(
               MailId INTEGER PRIMARY KEY,
               Ts INTEGER NOT NULL,
               Kind TEXT NOT NULL,
               Item TEXT NOT NULL,
               Quantity INTEGER NOT NULL,
               Total INTEGER NOT NULL);
             CREATE INDEX IF NOT EXISTS IX_Trade_Ts ON Trade(Ts);
             CREATE TABLE IF NOT EXISTS Pvp(
               Id INTEGER PRIMARY KEY AUTOINCREMENT,
               Ts INTEGER NOT NULL,
               Kind TEXT NOT NULL,
               Other TEXT NOT NULL,
               Guild TEXT NOT NULL DEFAULT '',
               Zone TEXT NOT NULL DEFAULT '',
               Loss INTEGER NOT NULL DEFAULT 0);
             CREATE INDEX IF NOT EXISTS IX_Pvp_Ts ON Pvp(Ts);
             CREATE TABLE IF NOT EXISTS Vault(
               Guid TEXT PRIMARY KEY,
               Name TEXT NOT NULL DEFAULT '',
               Zone TEXT NOT NULL DEFAULT '',
               Ts INTEGER NOT NULL,
               Hidden INTEGER NOT NULL DEFAULT 0);
             CREATE TABLE IF NOT EXISTS VaultItem(
               Guid TEXT NOT NULL,
               ItemIndex INTEGER NOT NULL,
               Quantity INTEGER NOT NULL,
               PRIMARY KEY(Guid, ItemIndex));",
        )
    }

    // ---------- zone history ----------

    pub fn add_zone_visit(&self, ts: i64, zone: &str) -> rusqlite::Result<()> {
        self.conn.execute("INSERT INTO ZoneVisit(Ts,Zone) VALUES(?1,?2)", params![ts, zone])?;
        Ok(())
    }

    /// Zone changes of a day in time order: (time, zone id).
    pub fn zone_visits(&self, day: NaiveDate) -> rusqlite::Result<Vec<(i64, String)>> {
        let (a, b) = day_range(day);
        let mut st = self.conn.prepare("SELECT Ts,Zone FROM ZoneVisit WHERE Ts>=?1 AND Ts<?2 ORDER BY Ts, Id")?;
        let rows = st.query_map(params![a, b], |r| Ok((r.get(0)?, r.get(1)?)))?;
        rows.collect()
    }

    /// Silver and fame gained between two moments.
    pub fn range_stats(&self, from: i64, to: i64) -> rusqlite::Result<(i64, f64)> {
        let silver = self.silver_net(from, to - 1)?;
        let fame: f64 = self.conn.query_row("SELECT COALESCE(SUM(Amount),0) FROM Stat WHERE Kind='fame' AND Ts>=?1 AND Ts<?2", params![from, to], |r| r.get(0))?;
        Ok((silver, fame))
    }

    /// Items looted / harvested / fished between two moments, grouped: (item index, quantity).
    pub fn range_loot(&self, from: i64, to: i64) -> rusqlite::Result<Vec<(i64, i64)>> {
        let mut st = self.conn.prepare("SELECT ItemIndex,SUM(Quantity) FROM LootLog WHERE Ts>=?1 AND Ts<?2 GROUP BY ItemIndex")?;
        let rows = st.query_map(params![from, to], |r| Ok((r.get(0)?, r.get(1)?)))?;
        rows.collect()
    }

    // ---------- loot log ----------

    pub fn add_loot(&self, ts: i64, item: i64, qty: i64, src: &str) -> rusqlite::Result<()> {
        self.conn.execute("INSERT INTO LootLog(Ts,ItemIndex,Quantity,Src) VALUES(?1,?2,?3,?4)", params![ts, item, qty, src])?;
        Ok(())
    }

    pub fn day_loot(&self, day: NaiveDate) -> rusqlite::Result<Vec<(i64, i64)>> {
        let (a, b) = day_range(day);
        self.range_loot(a, b)
    }

    /// Days that have loot, newest first: (day, number of items).
    pub fn loot_days(&self, limit: i64) -> rusqlite::Result<Vec<(NaiveDate, i64)>> {
        let mut st = self.conn.prepare("SELECT date(Ts,'unixepoch','localtime') AS D, SUM(Quantity) FROM LootLog GROUP BY D ORDER BY D DESC LIMIT ?1")?;
        let rows = st.query_map(params![limit], |r| Ok((r.get::<_, String>(0)?, r.get::<_, i64>(1)?)))?;
        Ok(rows.flatten().filter_map(|(d, q)| NaiveDate::parse_from_str(&d, "%Y-%m-%d").ok().map(|d| (d, q))).collect())
    }

    // ---------- trades ----------

    /// Returns true when the mail was new.
    pub fn add_trade(&self, mail_id: i64, ts: i64, kind: &str, item: &str, qty: i64, total: i64) -> rusqlite::Result<bool> {
        let n = self.conn.execute("INSERT OR IGNORE INTO Trade(MailId,Ts,Kind,Item,Quantity,Total) VALUES(?1,?2,?3,?4,?5,?6)", params![mail_id, ts, kind, item, qty, total])?;
        Ok(n > 0)
    }

    pub fn day_trades(&self, day: NaiveDate) -> rusqlite::Result<Vec<TradeRow>> {
        let (a, b) = day_range(day);
        let mut st = self.conn.prepare("SELECT Ts,Kind,Item,Quantity,Total FROM Trade WHERE Ts>=?1 AND Ts<?2 ORDER BY Ts DESC")?;
        let rows = st.query_map(params![a, b], |r| Ok(TradeRow { ts: r.get(0)?, kind: r.get(1)?, item: r.get(2)?, qty: r.get(3)?, total: r.get(4)? }))?;
        rows.collect()
    }

    /// Per day: (day, silver from sales, silver spent on purchases).
    pub fn trade_days(&self, limit: i64) -> rusqlite::Result<Vec<(NaiveDate, i64, i64)>> {
        let mut st = self.conn.prepare(
            "SELECT date(Ts,'unixepoch','localtime') AS D,
                    COALESCE(SUM(CASE WHEN Kind='sold' THEN Total END),0),
                    COALESCE(SUM(CASE WHEN Kind='bought' THEN Total END),0)
             FROM Trade GROUP BY D ORDER BY D DESC LIMIT ?1",
        )?;
        let rows = st.query_map(params![limit], |r| Ok((r.get::<_, String>(0)?, r.get::<_, i64>(1)?, r.get::<_, i64>(2)?)))?;
        Ok(rows.flatten().filter_map(|(d, s, b)| NaiveDate::parse_from_str(&d, "%Y-%m-%d").ok().map(|d| (d, s, b))).collect())
    }

    // ---------- PvP: deaths and kills ----------

    pub fn add_pvp(&self, ts: i64, kind: &str, other: &str, guild: &str, zone: &str) -> rusqlite::Result<i64> {
        self.conn.execute("INSERT INTO Pvp(Ts,Kind,Other,Guild,Zone) VALUES(?1,?2,?3,?4,?5)", params![ts, kind, other, guild, zone])?;
        Ok(self.conn.last_insert_rowid())
    }

    pub fn recent_pvp(&self, limit: i64) -> rusqlite::Result<Vec<PvpRow>> {
        let mut st = self.conn.prepare("SELECT Id,Ts,Kind,Other,Guild,Zone,Loss FROM Pvp ORDER BY Ts DESC, Id DESC LIMIT ?1")?;
        let rows = st.query_map(params![limit], |r| Ok(PvpRow { id: r.get(0)?, ts: r.get(1)?, kind: r.get(2)?, other: r.get(3)?, guild: r.get(4)?, zone: r.get(5)?, loss: r.get(6)? }))?;
        rows.collect()
    }

    pub fn set_pvp_loss(&self, id: i64, loss: i64) -> rusqlite::Result<()> {
        self.conn.execute("UPDATE Pvp SET Loss=?2 WHERE Id=?1", params![id, loss])?;
        Ok(())
    }

    pub fn delete_pvp(&self, id: i64) -> rusqlite::Result<()> {
        self.conn.execute("DELETE FROM Pvp WHERE Id=?1", params![id])?;
        Ok(())
    }

    // ---------- storage snapshots ----------

    /// Saves what a container held when it was opened. Keeps the name and hidden flag you gave it.
    pub fn save_vault(&self, guid: &str, zone: &str, ts: i64, items: &[(i64, i64)]) -> rusqlite::Result<()> {
        self.conn.execute(
            "INSERT INTO Vault(Guid,Zone,Ts) VALUES(?1,?2,?3)
             ON CONFLICT(Guid) DO UPDATE SET Zone=excluded.Zone, Ts=excluded.Ts",
            params![guid, zone, ts],
        )?;
        self.conn.execute("DELETE FROM VaultItem WHERE Guid=?1", params![guid])?;
        for (item, qty) in items {
            self.conn.execute(
                "INSERT INTO VaultItem(Guid,ItemIndex,Quantity) VALUES(?1,?2,?3)
                 ON CONFLICT(Guid,ItemIndex) DO UPDATE SET Quantity=Quantity+excluded.Quantity",
                params![guid, item, qty],
            )?;
        }
        Ok(())
    }

    pub fn vaults(&self) -> rusqlite::Result<Vec<VaultRow>> {
        let mut st = self.conn.prepare("SELECT Guid,Name,Zone,Ts,Hidden FROM Vault ORDER BY Ts DESC")?;
        let heads: Vec<VaultRow> = st
            .query_map([], |r| Ok(VaultRow { guid: r.get(0)?, name: r.get(1)?, zone: r.get(2)?, ts: r.get(3)?, hidden: r.get::<_, i64>(4)? != 0, items: Vec::new() }))?
            .collect::<rusqlite::Result<_>>()?;
        let mut out = Vec::with_capacity(heads.len());
        for mut v in heads {
            let mut it = self.conn.prepare("SELECT ItemIndex,Quantity FROM VaultItem WHERE Guid=?1")?;
            v.items = it.query_map(params![v.guid], |r| Ok((r.get(0)?, r.get(1)?)))?.collect::<rusqlite::Result<_>>()?;
            out.push(v);
        }
        Ok(out)
    }

    pub fn rename_vault(&self, guid: &str, name: &str) -> rusqlite::Result<()> {
        self.conn.execute("UPDATE Vault SET Name=?2 WHERE Guid=?1", params![guid, name])?;
        Ok(())
    }

    pub fn hide_vault(&self, guid: &str, hidden: bool) -> rusqlite::Result<()> {
        self.conn.execute("UPDATE Vault SET Hidden=?2 WHERE Guid=?1", params![guid, hidden as i64])?;
        Ok(())
    }

    pub fn delete_vault(&self, guid: &str) -> rusqlite::Result<()> {
        self.conn.execute("DELETE FROM VaultItem WHERE Guid=?1", params![guid])?;
        self.conn.execute("DELETE FROM Vault WHERE Guid=?1", params![guid])?;
        Ok(())
    }
}
