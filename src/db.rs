//! SQLite storage: one row per login session, one row per silver change.

use chrono::{DateTime, Duration, Local, NaiveDate, TimeZone, Utc};
use rusqlite::{params, Connection, OptionalExtension};
use std::collections::HashMap;
use std::path::Path;

mod logs;
pub use logs::{MarketScan, TradeRow};

pub struct SessionRow {
    pub character: String,
    pub start: DateTime<Local>,
    pub gained: i64,
    pub spent: i64,
}

pub struct ChangeRow {
    pub time: DateTime<Local>,
    pub delta: i64,
    pub balance_after: i64,
}

/// Note text of entries recorded automatically from the game traffic.
pub const AUTO_NOTE: &str = "auto";

pub struct GatherRow {
    pub id: i64,
    pub time: DateTime<Local>,
    pub character: String,
    pub resource: String,
    pub tier: i64,
    pub enchant: i64,
    pub quantity: i64,
    pub note: String,
}

/// Item index used for silver picked up during a run (real item indexes start at 1).
pub const FISH_LOST: i64 = -1;
pub const PVE_SILVER: i64 = 0;

pub struct PveRunRow {
    pub id: i64,
    pub name: String,
    #[allow(dead_code)] // stored with the run for later use (shown nowhere yet)
    pub character: String,
    pub start_ts: i64,
    pub end_ts: Option<i64>,
    pub loss_gear: i64,
    pub loss_loot: i64,
    pub died: bool,
    pub note: String,
    pub total: Option<i64>,
}

fn run_row(r: &rusqlite::Row) -> rusqlite::Result<PveRunRow> {
    Ok(PveRunRow {
        id: r.get(0)?,
        name: r.get(1)?,
        character: r.get(2)?,
        start_ts: r.get(3)?,
        end_ts: r.get(4)?,
        loss_gear: r.get(5)?,
        loss_loot: r.get(6)?,
        died: r.get::<_, i64>(7)? != 0,
        note: r.get(8)?,
        total: r.get(9)?,
    })
}

const RUN_COLS: &str = "Id,Name,Character,StartTs,EndTs,LossGear,LossLoot,Died,Note,TotalValue";

pub struct Db {
    conn: Connection,
    /// Character whose data the screens show (None = all characters).
    view: std::cell::RefCell<Option<String>>,
    /// Character that new rows are written for (the one that is logged in).
    writer: std::cell::RefCell<String>,
}

/// SQL text of a string literal.
fn quote(s: &str) -> String {
    format!("'{}'", s.replace('\'', "''"))
}

/// First and last second (exclusive) of a local day, as unix timestamps.
pub fn day_bounds(day: NaiveDate) -> (i64, i64) {
    day_range(day)
}

fn day_range(day: NaiveDate) -> (i64, i64) {
    let start = Local
        .from_local_datetime(&day.and_hms_opt(0, 0, 0).unwrap())
        .earliest()
        .unwrap_or_else(Local::now);
    let end = start + Duration::days(1);
    (start.timestamp(), end.timestamp())
}

fn local(ts: i64) -> DateTime<Local> {
    DateTime::<Utc>::from_timestamp(ts, 0).unwrap_or_default().with_timezone(&Local)
}

impl Db {
    pub fn open(path: &Path) -> rusqlite::Result<Self> {
        if let Some(dir) = path.parent() {
            let _ = std::fs::create_dir_all(dir);
        }
        Self::init(Connection::open(path)?)
    }

    #[cfg(test)]
    pub fn memory() -> rusqlite::Result<Self> {
        Self::init(Connection::open_in_memory()?)
    }

    fn init(conn: Connection) -> rusqlite::Result<Self> {
        conn.execute_batch(
            "CREATE TABLE IF NOT EXISTS Session(
               Id INTEGER PRIMARY KEY AUTOINCREMENT,
               Character TEXT NOT NULL,
               StartTs INTEGER NOT NULL,
               EndTs INTEGER NULL);
             CREATE TABLE IF NOT EXISTS SilverChange(
               Id INTEGER PRIMARY KEY AUTOINCREMENT,
               SessionId INTEGER NOT NULL REFERENCES Session(Id),
               Ts INTEGER NOT NULL,
               Delta INTEGER NOT NULL,
               BalanceAfter INTEGER NOT NULL);
             CREATE INDEX IF NOT EXISTS IX_Change_Ts ON SilverChange(Ts);
             CREATE TABLE IF NOT EXISTS GatherLog(
               Id INTEGER PRIMARY KEY AUTOINCREMENT,
               SessionId INTEGER NULL REFERENCES Session(Id),
               Ts INTEGER NOT NULL,
               Resource TEXT NOT NULL,
               Tier INTEGER NOT NULL,
               Enchant INTEGER NOT NULL,
               Quantity INTEGER NOT NULL,
               Note TEXT NOT NULL DEFAULT '');
             CREATE INDEX IF NOT EXISTS IX_Gather_Ts ON GatherLog(Ts);
             CREATE TABLE IF NOT EXISTS PveRun(
               Id INTEGER PRIMARY KEY AUTOINCREMENT,
               Name TEXT NOT NULL,
               Character TEXT NOT NULL DEFAULT '',
               StartTs INTEGER NOT NULL,
               EndTs INTEGER NULL,
               LossGear INTEGER NOT NULL DEFAULT 0,
               LossLoot INTEGER NOT NULL DEFAULT 0,
               Died INTEGER NOT NULL DEFAULT 0,
               Note TEXT NOT NULL DEFAULT '',
               TotalValue INTEGER NULL);
             CREATE TABLE IF NOT EXISTS PveItem(
               RunId INTEGER NOT NULL REFERENCES PveRun(Id),
               ItemIndex INTEGER NOT NULL,
               Quantity INTEGER NOT NULL,
               UnitPrice INTEGER NULL,
               PRIMARY KEY(RunId, ItemIndex));
             CREATE TABLE IF NOT EXISTS FishCatch(
               Id INTEGER PRIMARY KEY AUTOINCREMENT,
               Ts INTEGER NOT NULL,
               ItemIndex INTEGER NOT NULL,
               Quantity INTEGER NOT NULL);
             CREATE INDEX IF NOT EXISTS IX_Fish_Ts ON FishCatch(Ts);
             CREATE TABLE IF NOT EXISTS Stat(
               Id INTEGER PRIMARY KEY AUTOINCREMENT,
               Ts INTEGER NOT NULL,
               Kind TEXT NOT NULL,
               Amount REAL NOT NULL);
             CREATE INDEX IF NOT EXISTS IX_Stat_Ts ON Stat(Ts);
             CREATE TABLE IF NOT EXISTS ItemPrice(
               UniqueName TEXT PRIMARY KEY,
               Price INTEGER NOT NULL,
               Manual INTEGER NOT NULL DEFAULT 0,
               Ts INTEGER NOT NULL);",
        )?;
        Self::init_logs(&conn)?;
        let db = Self { conn, view: Default::default(), writer: Default::default() };
        db.migrate_characters()?;
        Ok(db)
    }

    /// Per-character statistics: every log row knows which character it belongs to. Older rows get the character
    /// of the login session that was running at that time.
    fn migrate_characters(&self) -> rusqlite::Result<()> {
        for (table, ts) in [("Stat", "Ts"), ("FishCatch", "Ts"), ("LootLog", "Ts"), ("Trade", "Ts"), ("Pvp", "Ts")] {
            let has: bool = self.conn.prepare(&format!("SELECT 1 FROM pragma_table_info('{table}') WHERE name='Character'"))?.exists([])?;
            if !has {
                self.conn.execute(&format!("ALTER TABLE {table} ADD COLUMN Character TEXT NOT NULL DEFAULT ''"), [])?;
            }
            self.conn.execute(
                &format!("UPDATE {table} SET Character=COALESCE((SELECT s.Character FROM Session s WHERE s.StartTs<={table}.{ts} ORDER BY s.StartTs DESC LIMIT 1),'') WHERE Character=''"),
                [],
            )?;
        }
        // market tax percent fixed for a sale when it is known (NULL = premium not detected yet)
        if !self.conn.prepare("SELECT 1 FROM pragma_table_info('Trade') WHERE name='Tax'")?.exists([])? {
            self.conn.execute("ALTER TABLE Trade ADD COLUMN Tax INTEGER", [])?;
        }
        Ok(())
    }

    /// Writes a consistent copy of the whole database to `path`; the program settings are stored inside the copy,
    /// so one file holds everything.
    pub fn backup_to(&self, path: &Path, settings: &str) -> Result<(), String> {
        if let Some(dir) = path.parent() {
            std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
        }
        let _ = std::fs::remove_file(path);
        self.conn.execute("VACUUM INTO ?1", params![path.to_string_lossy()]).map_err(|e| e.to_string())?;
        let copy = Connection::open(path).map_err(|e| e.to_string())?;
        copy.execute_batch("CREATE TABLE IF NOT EXISTS Kv(Key TEXT PRIMARY KEY, Value TEXT NOT NULL)").map_err(|e| e.to_string())?;
        copy.execute("INSERT INTO Kv(Key,Value) VALUES('settings.ini',?1) ON CONFLICT(Key) DO UPDATE SET Value=excluded.Value", params![settings]).map_err(|e| e.to_string())?;
        Ok(())
    }

    /// Replaces all data with the content of a backup file (older backups are fine: missing columns get defaults).
    /// Returns the settings text stored in the backup, if any.
    pub fn restore_from(&self, path: &Path) -> Result<Option<String>, String> {
        if !path.is_file() {
            return Err("file not found".into());
        }
        let quoted = quote(&path.to_string_lossy());
        self.conn.execute_batch(&format!("ATTACH DATABASE {quoted} AS bk")).map_err(|e| e.to_string())?;
        let result = (|| -> Result<Option<String>, String> {
            let e = |x: rusqlite::Error| x.to_string();
            let is_backup = self.conn.prepare("SELECT 1 FROM bk.sqlite_master WHERE type='table' AND name='Session'").map_err(e)?.exists([]).map_err(e)?;
            if !is_backup {
                return Err("this is not an Albion Gobbler backup".into());
            }
            let cols = |schema: &str, table: &str| -> Result<Vec<String>, String> {
                let mut st = self.conn.prepare(&format!("SELECT name FROM pragma_table_info('{table}','{schema}')")).map_err(e)?;
                let v: Vec<String> = st.query_map([], |r| r.get(0)).map_err(e)?.flatten().collect();
                Ok(v)
            };
            self.conn.execute_batch("BEGIN").map_err(e)?;
            let copy = (|| -> Result<(), String> {
                for table in ["Session", "SilverChange", "GatherLog", "PveRun", "PveItem", "FishCatch", "Stat", "ItemPrice", "LootLog", "Trade", "Pvp"] {
                    self.conn.execute(&format!("DELETE FROM main.{table}"), []).map_err(e)?;
                    let theirs = cols("bk", table)?;
                    let common: Vec<String> = cols("main", table)?.into_iter().filter(|c| theirs.contains(c)).collect();
                    if !common.is_empty() {
                        let list = common.join(",");
                        self.conn.execute(&format!("INSERT INTO main.{table}({list}) SELECT {list} FROM bk.{table}"), []).map_err(e)?;
                    }
                }
                Ok(())
            })();
            match copy {
                Ok(()) => self.conn.execute_batch("COMMIT").map_err(e)?,
                Err(err) => {
                    let _ = self.conn.execute_batch("ROLLBACK");
                    return Err(err);
                }
            }
            let settings = self.conn.query_row("SELECT Value FROM bk.Kv WHERE Key='settings.ini'", [], |r| r.get::<_, String>(0)).ok();
            Ok(settings)
        })();
        let _ = self.conn.execute_batch("DETACH DATABASE bk");
        let settings = result?;
        self.migrate_characters().map_err(|x| x.to_string())?;
        Ok(settings)
    }

    /// Chooses whose data the screens show (None = everybody).
    pub fn set_view(&self, character: Option<String>) {
        *self.view.borrow_mut() = character;
    }

    /// Sets the character that new rows are written for.
    pub fn set_writer(&self, character: &str) {
        *self.writer.borrow_mut() = character.to_string();
    }

    fn who(&self) -> String {
        self.writer.borrow().clone()
    }

    /// " AND col='name'" for tables that have a Character column (empty when all characters are shown).
    fn vc(&self, col: &str) -> String {
        // rows written before the character name was known ('Unknown') belong to whoever is playing now
        self.view.borrow().as_ref().map(|c| format!(" AND {col} IN ({}, 'Unknown')", quote(c))).unwrap_or_default()
    }

    /// Same for tables that only know a login session id.
    fn vs(&self, col: &str) -> String {
        self.view.borrow().as_ref().map(|c| format!(" AND {col} IN (SELECT Id FROM Session WHERE Character IN ({}, 'Unknown'))", quote(c))).unwrap_or_default()
    }

    /// Characters that have logged in, most recently used first.
    pub fn characters(&self) -> Vec<String> {
        let Ok(mut st) = self.conn.prepare("SELECT Character FROM Session WHERE Character<>'' GROUP BY Character ORDER BY MAX(StartTs) DESC") else { return Vec::new() };
        st.query_map([], |r| r.get(0)).map(|r| r.flatten().collect()).unwrap_or_default()
    }

    /// A session that started under a placeholder or guessed name got its real name: move the rows written meanwhile.
    pub fn rename_character(&self, from: &str, name: &str, since: i64) {
        for table in ["Stat", "FishCatch", "LootLog", "Trade", "Pvp"] {
            let _ = self.conn.execute(&format!("UPDATE {table} SET Character=?1 WHERE Character=?3 AND Ts>=?2"), params![name, since, from]);
        }
    }

    pub fn start_session(&self, character: &str, ts: i64) -> rusqlite::Result<i64> {
        self.conn.execute("INSERT INTO Session(Character,StartTs) VALUES(?1,?2)", params![character, ts])?;
        Ok(self.conn.last_insert_rowid())
    }

    pub fn rename_session(&self, id: i64, character: &str) -> rusqlite::Result<()> {
        self.conn.execute("UPDATE Session SET Character=?1 WHERE Id=?2", params![character, id])?;
        Ok(())
    }

    pub fn end_session(&self, id: i64, ts: i64) -> rusqlite::Result<()> {
        self.conn.execute("UPDATE Session SET EndTs=?1 WHERE Id=?2", params![ts, id])?;
        Ok(())
    }

    pub fn add_change(&self, session: i64, ts: i64, delta: i64, balance_after: i64) -> rusqlite::Result<()> {
        self.conn.execute(
            "INSERT INTO SilverChange(SessionId,Ts,Delta,BalanceAfter) VALUES(?1,?2,?3,?4)",
            params![session, ts, delta, balance_after],
        )?;
        Ok(())
    }

    /// (gained, spent) for a local calendar day; spent is a positive number.
    pub fn day_totals(&self, day: NaiveDate) -> rusqlite::Result<(i64, i64)> {
        let (a, b) = day_range(day);
        self.conn.query_row(
            &format!("SELECT COALESCE(SUM(CASE WHEN Delta>0 THEN Delta END),0),
                    COALESCE(SUM(CASE WHEN Delta<0 THEN -Delta END),0)
             FROM SilverChange WHERE Ts>=?1 AND Ts<?2{}", self.vs("SessionId")),
            params![a, b],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )
    }

    pub fn day_sessions(&self, day: NaiveDate) -> rusqlite::Result<Vec<SessionRow>> {
        let (a, b) = day_range(day);
        let mut st = self.conn.prepare(&format!(
            "SELECT s.Character, s.StartTs,
               COALESCE(SUM(CASE WHEN c.Delta>0 AND c.Ts>=?1 AND c.Ts<?2 THEN c.Delta END),0),
               COALESCE(SUM(CASE WHEN c.Delta<0 AND c.Ts>=?1 AND c.Ts<?2 THEN -c.Delta END),0)
             FROM Session s LEFT JOIN SilverChange c ON c.SessionId=s.Id
             WHERE ((s.StartTs>=?1 AND s.StartTs<?2) OR EXISTS
               (SELECT 1 FROM SilverChange x WHERE x.SessionId=s.Id AND x.Ts>=?1 AND x.Ts<?2)){}
             GROUP BY s.Id ORDER BY s.StartTs DESC", self.vc("s.Character")
        ))?;
        let rows = st.query_map(params![a, b], |r| {
            Ok(SessionRow { character: r.get(0)?, start: local(r.get(1)?), gained: r.get(2)?, spent: r.get(3)? })
        })?;
        rows.collect()
    }

    pub fn recent_changes(&self, day: NaiveDate, limit: i64) -> rusqlite::Result<Vec<ChangeRow>> {
        let (a, b) = day_range(day);
        let mut st = self.conn.prepare(&format!(
            "SELECT Ts,Delta,BalanceAfter FROM SilverChange WHERE Ts>=?1 AND Ts<?2{} ORDER BY Id DESC LIMIT ?3", self.vs("SessionId")
        ))?;
        let rows = st.query_map(params![a, b, limit], |r| {
            Ok(ChangeRow { time: local(r.get(0)?), delta: r.get(1)?, balance_after: r.get(2)? })
        })?;
        rows.collect()
    }

    /// (day, gained, spent) for the last `days` days, oldest first, ending today.
    pub fn last_days(&self, days: i64) -> rusqlite::Result<Vec<(NaiveDate, i64, i64)>> {
        let today = Local::now().date_naive();
        (0..days)
            .rev()
            .map(|i| {
                let d = today - Duration::days(i);
                self.day_totals(d).map(|(g, s)| (d, g, s))
            })
            .collect()
    }

    #[allow(clippy::too_many_arguments)]
    pub fn add_gather(&self, session: Option<i64>, ts: i64, resource: &str, tier: i64, enchant: i64, quantity: i64, note: &str) -> rusqlite::Result<()> {
        self.conn.execute(
            "INSERT INTO GatherLog(SessionId,Ts,Resource,Tier,Enchant,Quantity,Note) VALUES(?1,?2,?3,?4,?5,?6,?7)",
            params![session, ts, resource, tier, enchant, quantity, note],
        )?;
        Ok(())
    }

    /// Entry written by the automatic capture. Stacks with a recent auto entry of the same kind
    /// (same session, resource, tier, enchant within 90 s) so one loot run is one row.
    pub fn add_gather_auto(&self, session: Option<i64>, ts: i64, resource: &str, tier: i64, enchant: i64, quantity: i64) -> rusqlite::Result<()> {
        let recent: Option<i64> = self
            .conn
            .query_row(
                "SELECT Id FROM GatherLog WHERE Note=?6 AND Resource=?1 AND Tier=?2 AND Enchant=?3
                   AND IFNULL(SessionId,0)=IFNULL(?4,0) AND Ts>=?5 ORDER BY Id DESC LIMIT 1",
                params![resource, tier, enchant, session, ts - 90, AUTO_NOTE],
                |r| r.get(0),
            )
            .optional()?;
        match recent {
            Some(id) => {
                self.conn.execute("UPDATE GatherLog SET Quantity=Quantity+?1, Ts=?2 WHERE Id=?3", params![quantity, ts, id])?;
                Ok(())
            }
            None => self.add_gather(session, ts, resource, tier, enchant, quantity, AUTO_NOTE),
        }
    }

    pub fn delete_gather(&self, id: i64) -> rusqlite::Result<()> {
        self.conn.execute("DELETE FROM GatherLog WHERE Id=?1", params![id])?;
        Ok(())
    }

    /// Entries of a day, newest first.
    pub fn day_gathers(&self, day: NaiveDate) -> rusqlite::Result<Vec<GatherRow>> {
        let (a, b) = day_range(day);
        let mut st = self.conn.prepare(&format!(
            "SELECT g.Id,g.Ts,COALESCE(s.Character,''),g.Resource,g.Tier,g.Enchant,g.Quantity,g.Note
             FROM GatherLog g LEFT JOIN Session s ON s.Id=g.SessionId
             WHERE g.Ts>=?1 AND g.Ts<?2{} ORDER BY g.Id DESC", self.vc("s.Character")
        ))?;
        let rows = st.query_map(params![a, b], |r| {
            Ok(GatherRow { id: r.get(0)?, time: local(r.get(1)?), character: r.get(2)?, resource: r.get(3)?, tier: r.get(4)?, enchant: r.get(5)?, quantity: r.get(6)?, note: r.get(7)? })
        })?;
        rows.collect()
    }

    /// (resource, tier, enchant, total quantity) for a day.
    pub fn day_gather_totals(&self, day: NaiveDate) -> rusqlite::Result<Vec<(String, i64, i64, i64)>> {
        let (a, b) = day_range(day);
        let mut st = self.conn.prepare(&format!(
            "SELECT Resource,Tier,Enchant,SUM(Quantity) FROM GatherLog WHERE Ts>=?1 AND Ts<?2{}
             GROUP BY Resource,Tier,Enchant ORDER BY Resource,Tier,Enchant", self.vs("SessionId")
        ))?;
        let rows = st.query_map(params![a, b], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)))?;
        rows.collect()
    }

    /// (day, total quantity) for the last `days` days, oldest first.
    pub fn last_gather_days(&self, days: i64) -> rusqlite::Result<Vec<(NaiveDate, i64)>> {
        let today = Local::now().date_naive();
        (0..days)
            .rev()
            .map(|i| {
                let d = today - Duration::days(i);
                let (a, b) = day_range(d);
                self.conn
                    .query_row(&format!("SELECT COALESCE(SUM(Quantity),0) FROM GatherLog WHERE Ts>=?1 AND Ts<?2{}", self.vs("SessionId")), params![a, b], |r| r.get(0))
                    .map(|q| (d, q))
            })
            .collect()
    }

    pub fn all_gathers(&self) -> rusqlite::Result<Vec<crate::export::GatherExport>> {
        let mut st = self.conn.prepare(
            "SELECT g.Ts,COALESCE(s.Character,''),g.Resource,g.Tier,g.Enchant,g.Quantity,g.Note
             FROM GatherLog g LEFT JOIN Session s ON s.Id=g.SessionId ORDER BY g.Id",
        )?;
        let rows = st.query_map([], |r| {
            Ok(crate::export::GatherExport {
                time: local(r.get(0)?).format("%Y-%m-%d %H:%M:%S").to_string(),
                character: r.get(1)?,
                resource: r.get(2)?,
                tier: r.get(3)?,
                enchant: r.get(4)?,
                quantity: r.get(5)?,
                note: r.get(6)?,
            })
        })?;
        rows.collect()
    }

    // ---------- PvE runs ----------

    pub fn start_pve(&self, name: &str, character: &str, ts: i64) -> rusqlite::Result<i64> {
        self.conn.execute("INSERT INTO PveRun(Name,Character,StartTs) VALUES(?1,?2,?3)", params![name, character, ts])?;
        Ok(self.conn.last_insert_rowid())
    }

    /// The run that was started and not stopped yet (survives a program restart).
    pub fn active_pve(&self) -> rusqlite::Result<Option<PveRunRow>> {
        self.conn
            .query_row(&format!("SELECT {RUN_COLS} FROM PveRun WHERE EndTs IS NULL ORDER BY Id DESC LIMIT 1"), [], run_row)
            .optional()
    }

    /// Finished runs, newest first.
    #[cfg(test)]
    pub fn pve_run(&self, id: i64) -> rusqlite::Result<Option<PveRunRow>> {
        self.conn.query_row(&format!("SELECT {RUN_COLS} FROM PveRun WHERE Id=?1"), params![id], run_row).optional()
    }

    pub fn finished_pve(&self, limit: i64) -> rusqlite::Result<Vec<PveRunRow>> {
        let mut st = self.conn.prepare(&format!("SELECT {RUN_COLS} FROM PveRun WHERE EndTs IS NOT NULL{} ORDER BY Id DESC LIMIT ?1", self.vc("Character")))?;
        let rows = st.query_map(params![limit], run_row)?;
        rows.collect()
    }

    pub fn add_pve_item(&self, run: i64, item: i64, qty: i64) -> rusqlite::Result<()> {
        self.conn.execute(
            "INSERT INTO PveItem(RunId,ItemIndex,Quantity) VALUES(?1,?2,?3)
             ON CONFLICT(RunId,ItemIndex) DO UPDATE SET Quantity=Quantity+excluded.Quantity",
            params![run, item, qty],
        )?;
        Ok(())
    }

    /// (item index, quantity, saved unit price) of a run.
    pub fn pve_items(&self, run: i64) -> rusqlite::Result<Vec<(i64, i64, Option<i64>)>> {
        let mut st = self.conn.prepare("SELECT ItemIndex,Quantity,UnitPrice FROM PveItem WHERE RunId=?1 ORDER BY ItemIndex")?;
        let rows = st.query_map(params![run], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))?;
        rows.collect()
    }

    /// Ends the run and freezes the prices (item index -> unit price) so later price changes do not rewrite history.
    /// Returns the total value.
    pub fn stop_pve(&self, run: i64, ts: i64, prices: &HashMap<i64, i64>) -> rusqlite::Result<i64> {
        let mut total = 0;
        for (item, qty, _) in self.pve_items(run)? {
            let price = if item == PVE_SILVER { Some(1) } else { prices.get(&item).copied() };
            total += qty * price.unwrap_or(0);
            self.conn.execute("UPDATE PveItem SET UnitPrice=?1 WHERE RunId=?2 AND ItemIndex=?3", params![price, run, item])?;
        }
        self.conn.execute("UPDATE PveRun SET EndTs=?1, TotalValue=?2 WHERE Id=?3", params![ts, total, run])?;
        Ok(total)
    }

    pub fn set_pve_loss(&self, run: i64, loot: i64, gear: i64, note: &str) -> rusqlite::Result<()> {
        self.conn.execute("UPDATE PveRun SET LossLoot=?1, LossGear=?2, Note=?3 WHERE Id=?4", params![loot, gear, note, run])?;
        Ok(())
    }

    pub fn mark_pve_died(&self, run: i64) -> rusqlite::Result<()> {
        self.conn.execute("UPDATE PveRun SET Died=1 WHERE Id=?1", params![run])?;
        Ok(())
    }

    pub fn delete_pve(&self, run: i64) -> rusqlite::Result<()> {
        self.conn.execute("DELETE FROM PveItem WHERE RunId=?1", params![run])?;
        self.conn.execute("DELETE FROM PveRun WHERE Id=?1", params![run])?;
        Ok(())
    }

    /// Net silver balance change between two moments (from the silver log).
    pub fn silver_net(&self, from: i64, to: i64) -> rusqlite::Result<i64> {
        self.conn.query_row(&format!("SELECT COALESCE(SUM(Delta),0) FROM SilverChange WHERE Ts>=?1 AND Ts<=?2{}", self.vs("SessionId")), params![from, to], |r| r.get(0))
    }

    // ---------- dashboard stats (fame, re-spec, might, favor, faction) ----------

    pub fn add_stat(&self, ts: i64, kind: &str, amount: f64) -> rusqlite::Result<()> {
        self.conn.execute("INSERT INTO Stat(Ts,Kind,Amount,Character) VALUES(?1,?2,?3,?4)", params![ts, kind, amount, self.who()])?;
        Ok(())
    }

    /// Sum per kind for one day.
    #[cfg(test)]
    pub fn day_stats(&self, day: NaiveDate) -> rusqlite::Result<HashMap<String, f64>> {
        let (a, b) = day_range(day);
        let mut st = self.conn.prepare(&format!("SELECT Kind,SUM(Amount) FROM Stat WHERE Ts>=?1 AND Ts<?2{} GROUP BY Kind", self.vc("Character")))?;
        let rows = st.query_map(params![a, b], |r| Ok((r.get::<_, String>(0)?, r.get::<_, f64>(1)?)))?;
        rows.collect()
    }

    /// Sum per kind for each of the last `days` days (days without stats are missing).
    pub fn stat_days(&self, days: i64) -> rusqlite::Result<HashMap<NaiveDate, HashMap<String, f64>>> {
        let from = Local::now().date_naive() - Duration::days(days);
        let (a, _) = day_range(from);
        let mut st = self.conn.prepare(&format!("SELECT date(Ts,'unixepoch','localtime'),Kind,SUM(Amount) FROM Stat WHERE Ts>=?1{} GROUP BY 1,2", self.vc("Character")))?;
        let rows = st.query_map(params![a], |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?, r.get::<_, f64>(2)?)))?;
        let mut out: HashMap<NaiveDate, HashMap<String, f64>> = HashMap::new();
        for r in rows.flatten() {
            if let Ok(d) = NaiveDate::parse_from_str(&r.0, "%Y-%m-%d") {
                out.entry(d).or_default().insert(r.1, r.2);
            }
        }
        Ok(out)
    }

    /// Login sessions that overlap a day: (start, end); the running session has no end.
    pub fn day_session_spans(&self, day: NaiveDate) -> rusqlite::Result<Vec<(i64, Option<i64>)>> {
        let (a, b) = day_range(day);
        // a session that was never closed (program or game ended abruptly) ends where the next session starts
        let mut st = self.conn.prepare(&format!(
            "SELECT StartTs, E FROM (SELECT StartTs, Character, COALESCE(EndTs,(SELECT MIN(s2.StartTs) FROM Session s2 WHERE s2.StartTs>Session.StartTs)) AS E FROM Session) \
             WHERE StartTs<?2 AND (E IS NULL OR E>?1){} ORDER BY StartTs", self.vc("Character")))?;
        let rows = st.query_map(params![a, b], |r| Ok((r.get(0)?, r.get(1)?)))?;
        rows.collect()
    }

    // ---------- fishing ----------

    /// One caught item; `FISH_LOST` (-1) marks a fish that got away.
    pub fn add_fish(&self, ts: i64, item: i64, qty: i64) -> rusqlite::Result<()> {
        self.conn.execute("INSERT INTO FishCatch(Ts,ItemIndex,Quantity,Character) VALUES(?1,?2,?3,?4)", params![ts, item, qty, self.who()])?;
        Ok(())
    }

    /// Catch of one day grouped by item: (item index, quantity), without lost fish.
    pub fn day_fish(&self, day: NaiveDate) -> rusqlite::Result<Vec<(i64, i64)>> {
        let (a, b) = day_range(day);
        let mut st = self.conn.prepare(&format!("SELECT ItemIndex,SUM(Quantity) FROM FishCatch WHERE Ts>=?1 AND Ts<?2 AND ItemIndex>=0{} GROUP BY ItemIndex", self.vc("Character")))?;
        let rows = st.query_map(params![a, b], |r| Ok((r.get(0)?, r.get(1)?)))?;
        rows.collect()
    }

    /// Days with fishing, newest first: (day, fish caught, fish lost).
    pub fn fish_days(&self, limit: i64) -> rusqlite::Result<Vec<(NaiveDate, i64, i64)>> {
        let mut st = self.conn.prepare(&format!(
            "SELECT date(Ts,'unixepoch','localtime') AS D,
                    COALESCE(SUM(CASE WHEN ItemIndex>=0 THEN Quantity END),0),
                    COALESCE(SUM(CASE WHEN ItemIndex<0 THEN Quantity END),0)
             FROM FishCatch WHERE 1=1{} GROUP BY D ORDER BY D DESC LIMIT ?1", self.vc("Character")
        ))?;
        let rows = st.query_map(params![limit], |r| {
            let d: String = r.get(0)?;
            Ok((d, r.get::<_, i64>(1)?, r.get::<_, i64>(2)?))
        })?;
        Ok(rows.filter_map(|r| r.ok()).filter_map(|(d, c, l)| NaiveDate::parse_from_str(&d, "%Y-%m-%d").ok().map(|d| (d, c, l))).collect())
    }

    /// Number of fish that got away on a day.
    pub fn day_fish_lost(&self, day: NaiveDate) -> rusqlite::Result<i64> {
        let (a, b) = day_range(day);
        self.conn.query_row(&format!("SELECT COALESCE(SUM(Quantity),0) FROM FishCatch WHERE Ts>=?1 AND Ts<?2 AND ItemIndex<0{}", self.vc("Character")), params![a, b], |r| r.get(0))
    }

    /// Latest catches of a day, newest first: (ts, item index, quantity).
    pub fn recent_fish(&self, day: NaiveDate, limit: i64) -> rusqlite::Result<Vec<(i64, i64, i64)>> {
        let (a, b) = day_range(day);
        let mut st = self.conn.prepare(&format!("SELECT Ts,ItemIndex,Quantity FROM FishCatch WHERE Ts>=?1 AND Ts<?2{} ORDER BY Id DESC LIMIT ?3", self.vc("Character")))?;
        let rows = st.query_map(params![a, b, limit], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))?;
        rows.collect()
    }

    // ---------- item prices ----------

    pub fn prices(&self) -> rusqlite::Result<HashMap<String, i64>> {
        let mut st = self.conn.prepare("SELECT UniqueName,Price FROM ItemPrice")?;
        let rows = st.query_map([], |r| Ok((r.get(0)?, r.get(1)?)))?;
        rows.collect()
    }

    /// Your own price: it is kept and never overwritten by an online update.
    pub fn set_manual_price(&self, unique: &str, price: i64, ts: i64) -> rusqlite::Result<()> {
        self.conn.execute(
            "INSERT INTO ItemPrice(UniqueName,Price,Manual,Ts) VALUES(?1,?2,1,?3)
             ON CONFLICT(UniqueName) DO UPDATE SET Price=excluded.Price, Manual=1, Ts=excluded.Ts",
            params![unique, price, ts],
        )?;
        Ok(())
    }

    /// Online prices: update everything except your own manual prices.
    pub fn set_auto_prices(&self, prices: &HashMap<String, i64>, ts: i64) -> rusqlite::Result<()> {
        for (unique, price) in prices {
            self.conn.execute(
                "INSERT INTO ItemPrice(UniqueName,Price,Manual,Ts) VALUES(?1,?2,0,?3)
                 ON CONFLICT(UniqueName) DO UPDATE SET Price=excluded.Price, Ts=excluded.Ts WHERE ItemPrice.Manual=0",
                params![unique, price, ts],
            )?;
        }
        Ok(())
    }

    /// Every silver change with its character, oldest first (for export).
    pub fn all_changes(&self) -> rusqlite::Result<Vec<crate::export::ExportRow>> {
        let mut st = self.conn.prepare(
            "SELECT c.Ts, s.Character, c.Delta, c.BalanceAfter
             FROM SilverChange c JOIN Session s ON s.Id=c.SessionId ORDER BY c.Id",
        )?;
        let rows = st.query_map([], |r| {
            Ok(crate::export::ExportRow {
                time: local(r.get(0)?).format("%Y-%m-%d %H:%M:%S").to_string(),
                character: r.get(1)?,
                change: r.get(2)?,
                balance: r.get(3)?,
            })
        })?;
        rows.collect()
    }
}

#[cfg(test)]
mod first_run_tests {
    use super::*;

    /// A new PC has no data folder and no database: opening must create both, empty and ready to use.
    #[test]
    fn first_start_creates_its_own_empty_database() {
        let dir = std::env::temp_dir().join(format!("albion-gobbler-first-run-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let path = dir.join("nested").join("stats.db");
        let db = Db::open(&path).unwrap();
        assert!(path.exists());
        let day = chrono::Local::now().date_naive();
        assert_eq!(db.day_totals(day).unwrap(), (0, 0));
        assert!(db.day_fish(day).unwrap().is_empty());
        drop(db);
        let _ = std::fs::remove_dir_all(&dir);
    }
}

#[cfg(test)]
mod backup_tests {
    use super::*;

    fn temp(name: &str) -> std::path::PathBuf {
        let dir = std::env::temp_dir().join(format!("albion-gobbler-backup-{}-{name}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn backup_and_restore_round_trip_on_a_new_pc() {
        let dir = temp("rt");
        let old = Db::open(&dir.join("old.db")).unwrap();
        old.set_writer("Alice");
        let s = old.start_session("Alice", 1_000).unwrap();
        old.add_change(s, 1_010, 500, 500).unwrap();
        old.add_fish(1_020, 7, 3).unwrap();
        old.add_stat(1_030, "fame", 10.0).unwrap();
        old.backup_to(&dir.join("backup.db"), "language=ru\n").unwrap();

        // "new PC": empty database that already has some data of its own, which the restore replaces
        let fresh = Db::open(&dir.join("new.db")).unwrap();
        fresh.start_session("Nobody", 5).unwrap();
        let settings = fresh.restore_from(&dir.join("backup.db")).unwrap();
        assert_eq!(settings.as_deref(), Some("language=ru\n"));
        let day = DateTime::<Utc>::from_timestamp(1_000, 0).unwrap().with_timezone(&Local).date_naive();
        assert_eq!(fresh.day_totals(day).unwrap(), (500, 0));
        assert_eq!(fresh.day_fish(day).unwrap(), vec![(7, 3)]);
        assert_eq!(fresh.characters(), vec!["Alice".to_string()]);
        assert!(fresh.restore_from(&dir.join("missing.db")).is_err());
        // not a backup at all
        std::fs::write(dir.join("junk.db"), b"hello").unwrap();
        assert!(fresh.restore_from(&dir.join("junk.db")).is_err());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn an_old_backup_without_character_columns_is_restored_and_assigned_to_its_character() {
        let dir = temp("old");
        let path = dir.join("v1.db");
        let c = Connection::open(&path).unwrap();
        c.execute_batch(
            "CREATE TABLE Session(Id INTEGER PRIMARY KEY AUTOINCREMENT, Character TEXT NOT NULL, StartTs INTEGER NOT NULL, EndTs INTEGER NULL);
             INSERT INTO Session(Character,StartTs) VALUES('Alice',100);
             CREATE TABLE FishCatch(Id INTEGER PRIMARY KEY AUTOINCREMENT, Ts INTEGER NOT NULL, ItemIndex INTEGER NOT NULL, Quantity INTEGER NOT NULL);
             INSERT INTO FishCatch(Ts,ItemIndex,Quantity) VALUES(200,9,4);",
        )
        .unwrap();
        drop(c);
        let db = Db::memory().unwrap();
        db.restore_from(&path).unwrap();
        db.set_view(Some("Alice".into()));
        let day = DateTime::<Utc>::from_timestamp(200, 0).unwrap().with_timezone(&Local).date_naive();
        assert_eq!(db.day_fish(day).unwrap(), vec![(9, 4)]);
        let _ = std::fs::remove_dir_all(&dir);
    }
}
