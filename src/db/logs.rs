//! Storage for the daily loot log, trade (mail) log and PvP / death log.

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
    /// Market tax percent fixed for this sale (None until the premium status is known).
    pub tax: Option<i64>,
}

/// What the game's market table showed for one item in one city (silver, unix seconds; 0 = not seen).
#[derive(Clone, Debug, PartialEq)]
pub struct MarketScan {
    pub city: String,
    pub sell_min: i64,
    pub sell_ts: i64,
    pub buy_max: i64,
    pub buy_ts: i64,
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

impl Db {
    pub(super) fn init_logs(conn: &Connection) -> rusqlite::Result<()> {
        conn.execute_batch(
            "CREATE TABLE IF NOT EXISTS Kv(Key TEXT PRIMARY KEY, Value TEXT NOT NULL);
             CREATE TABLE IF NOT EXISTS MarketScan(
               City TEXT NOT NULL, Item TEXT NOT NULL, Quality INTEGER NOT NULL,
               SellMin INTEGER NOT NULL DEFAULT 0, SellTs INTEGER NOT NULL DEFAULT 0,
               BuyMax INTEGER NOT NULL DEFAULT 0, BuyTs INTEGER NOT NULL DEFAULT 0,
               PRIMARY KEY(City, Item, Quality));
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
             CREATE INDEX IF NOT EXISTS IX_Pvp_Ts ON Pvp(Ts);",
        )
    }

    /// Stores what the market table of a city showed: the lowest sell offer and/or the highest buy order.
    /// A side that was not in the message keeps its older value.
    pub fn save_market_scan(&self, city: &str, item: &str, quality: i64, ts: i64, sell: Option<i64>, buy: Option<i64>) {
        if let Some(v) = sell {
            let _ = self.conn.execute(
                "INSERT INTO MarketScan(City,Item,Quality,SellMin,SellTs) VALUES(?1,?2,?3,?4,?5)
                 ON CONFLICT(City,Item,Quality) DO UPDATE SET SellMin=excluded.SellMin, SellTs=excluded.SellTs",
                params![city, item, quality, v, ts],
            );
        }
        if let Some(v) = buy {
            let _ = self.conn.execute(
                "INSERT INTO MarketScan(City,Item,Quality,BuyMax,BuyTs) VALUES(?1,?2,?3,?4,?5)
                 ON CONFLICT(City,Item,Quality) DO UPDATE SET BuyMax=excluded.BuyMax, BuyTs=excluded.BuyTs",
                params![city, item, quality, v, ts],
            );
        }
    }

    /// Market scans of one item and quality, one row per city.
    pub fn market_scans(&self, item: &str, quality: i64) -> Vec<MarketScan> {
        let Ok(mut st) = self.conn.prepare("SELECT City,SellMin,SellTs,BuyMax,BuyTs FROM MarketScan WHERE Item=?1 AND Quality=?2") else { return Vec::new() };
        st.query_map(params![item, quality], |r| Ok(MarketScan { city: r.get(0)?, sell_min: r.get(1)?, sell_ts: r.get(2)?, buy_max: r.get(3)?, buy_ts: r.get(4)? }))
            .map(|rows| rows.flatten().collect())
            .unwrap_or_default()
    }

    /// Forgets scans older than a week.
    pub fn purge_market_scans(&self, now: i64) {
        let _ = self.conn.execute("DELETE FROM MarketScan WHERE MAX(SellTs,BuyTs) < ?1", params![now - 7 * 86_400]);
    }

    /// Small remembered values (for example the last known zone).
    pub fn set_kv(&self, key: &str, value: &str) {
        let _ = self.conn.execute("INSERT INTO Kv(Key,Value) VALUES(?1,?2) ON CONFLICT(Key) DO UPDATE SET Value=excluded.Value", params![key, value]);
    }

    pub fn get_kv(&self, key: &str) -> Option<String> {
        self.conn.query_row("SELECT Value FROM Kv WHERE Key=?1", params![key], |r| r.get(0)).ok()
    }

    /// Items looted / harvested / fished between two moments, grouped: (item index, quantity).
    pub fn range_loot(&self, from: i64, to: i64) -> rusqlite::Result<Vec<(i64, i64)>> {
        let mut st = self.conn.prepare(&format!("SELECT ItemIndex,SUM(Quantity) FROM LootLog WHERE Ts>=?1 AND Ts<?2{} GROUP BY ItemIndex", self.vc("Character")))?;
        let rows = st.query_map(params![from, to], |r| Ok((r.get(0)?, r.get(1)?)))?;
        rows.collect()
    }

    // ---------- loot log ----------

    pub fn add_loot(&self, ts: i64, item: i64, qty: i64, src: &str) -> rusqlite::Result<()> {
        self.conn.execute("INSERT INTO LootLog(Ts,ItemIndex,Quantity,Src,Character) VALUES(?1,?2,?3,?4,?5)", params![ts, item, qty, src, self.who()])?;
        Ok(())
    }

    pub fn day_loot(&self, day: NaiveDate) -> rusqlite::Result<Vec<(i64, i64)>> {
        let (a, b) = day_range(day);
        self.range_loot(a, b)
    }

    /// Days that have loot, newest first: (day, number of items).
    pub fn loot_days(&self, limit: i64) -> rusqlite::Result<Vec<(NaiveDate, i64)>> {
        let mut st = self.conn.prepare(&format!("SELECT date(Ts,'unixepoch','localtime') AS D, SUM(Quantity) FROM LootLog WHERE 1=1{} GROUP BY D ORDER BY D DESC LIMIT ?1", self.vc("Character")))?;
        let rows = st.query_map(params![limit], |r| Ok((r.get::<_, String>(0)?, r.get::<_, i64>(1)?)))?;
        Ok(rows.flatten().filter_map(|(d, q)| NaiveDate::parse_from_str(&d, "%Y-%m-%d").ok().map(|d| (d, q))).collect())
    }

    // ---------- trades ----------

    /// Returns true when the mail was new.
    pub fn add_trade(&self, mail_id: i64, ts: i64, kind: &str, item: &str, qty: i64, total: i64, tax: Option<i64>) -> rusqlite::Result<bool> {
        let n = self.conn.execute("INSERT OR IGNORE INTO Trade(MailId,Ts,Kind,Item,Quantity,Total,Character,Tax) VALUES(?1,?2,?3,?4,?5,?6,?7,?8)", params![mail_id, ts, kind, item, qty, total, self.who(), tax])?;
        Ok(n > 0)
    }

    /// Premium status became known: sales saved before that (no tax yet) get this tax and keep it from now on.
    pub fn fix_trade_tax(&self, tax: i64) -> rusqlite::Result<usize> {
        self.conn.execute("UPDATE Trade SET Tax=?1 WHERE Tax IS NULL AND Kind='sold'", params![tax])
    }

    pub fn day_trades(&self, day: NaiveDate) -> rusqlite::Result<Vec<TradeRow>> {
        let (a, b) = day_range(day);
        let mut st = self.conn.prepare(&format!("SELECT Ts,Kind,Item,Quantity,Total,Tax FROM Trade WHERE Ts>=?1 AND Ts<?2{} ORDER BY Ts DESC", self.vc("Character")))?;
        let rows = st.query_map(params![a, b], |r| Ok(TradeRow { ts: r.get(0)?, kind: r.get(1)?, item: r.get(2)?, qty: r.get(3)?, total: r.get(4)?, tax: r.get(5)? }))?;
        rows.collect()
    }

    /// Per day: (day, sales after tax, silver from sales with unknown items (already after tax), purchases).
    /// Each sale uses the tax saved with it; `default_tax` is for sales whose tax is not known yet.
    pub fn trade_days(&self, limit: i64, default_tax: i64) -> rusqlite::Result<Vec<(NaiveDate, i64, i64, i64)>> {
        let mut st = self.conn.prepare(&format!(
            "SELECT date(Ts,'unixepoch','localtime') AS D,
                    COALESCE(SUM(CASE WHEN Kind='sold' THEN Total*(100-COALESCE(Tax,?2))/100 END),0),
                    COALESCE(SUM(CASE WHEN Kind='received' THEN Total END),0),
                    COALESCE(SUM(CASE WHEN Kind='bought' THEN Total END),0)
             FROM Trade WHERE 1=1{} GROUP BY D ORDER BY D DESC LIMIT ?1", self.vc("Character")
        ))?;
        let rows = st.query_map(params![limit, default_tax], |r| Ok((r.get::<_, String>(0)?, r.get::<_, i64>(1)?, r.get::<_, i64>(2)?, r.get::<_, i64>(3)?)))?;
        Ok(rows.flatten().filter_map(|(d, s, r, b)| NaiveDate::parse_from_str(&d, "%Y-%m-%d").ok().map(|d| (d, s, r, b))).collect())
    }

    // ---------- PvP: deaths and kills ----------

    pub fn add_pvp(&self, ts: i64, kind: &str, other: &str, guild: &str, zone: &str) -> rusqlite::Result<i64> {
        self.conn.execute("INSERT INTO Pvp(Ts,Kind,Other,Guild,Zone,Character) VALUES(?1,?2,?3,?4,?5,?6)", params![ts, kind, other, guild, zone, self.who()])?;
        Ok(self.conn.last_insert_rowid())
    }

    pub fn recent_pvp(&self, limit: i64) -> rusqlite::Result<Vec<PvpRow>> {
        let mut st = self.conn.prepare(&format!("SELECT Id,Ts,Kind,Other,Guild,Zone,Loss FROM Pvp WHERE 1=1{} ORDER BY Ts DESC, Id DESC LIMIT ?1", self.vc("Character")))?;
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
}
