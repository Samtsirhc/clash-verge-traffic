use anyhow::{Result, bail};
use rusqlite::{Connection, OpenFlags, OptionalExtension, params};
use serde::{Deserialize, Serialize};
use std::{
    collections::{HashMap, HashSet},
    path::Path,
};

mod grouping;
mod rollup;
pub use grouping::classify;

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct Flow {
    pub id: String,
    pub start: i64,
    pub process: String,
    pub path: String,
    pub host: String,
    pub inlet: String,
    pub outlet: String,
    pub outlet_name: String,
    pub chain: String,
    pub upload: u64,
    pub download: u64,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Classification {
    pub app: String,
    pub service: String,
    pub purpose: String,
    pub evidence: String,
}

#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct Usage {
    pub app: String,
    pub default_group: String,
    pub service: String,
    pub purpose: String,
    pub process: String,
    pub path: String,
    pub host: String,
    pub inlet: String,
    pub outlet: String,
    pub outlet_name: String,
    pub chain: String,
    pub evidence: String,
    pub upload: u64,
    pub download: u64,
}

#[derive(Default, Clone, Serialize, Deserialize)]
pub struct Status {
    pub started: i64,
    pub last_sample: i64,
    pub error: Option<String>,
    pub interval_ms: u32,
    pub precision_seconds: u32,
}

#[derive(Clone, Serialize)]
pub struct Report {
    pub status: Status,
    pub rows: Vec<Usage>,
    pub groups: HashMap<String, String>,
    pub outlets: Vec<(String, String)>,
    pub gaps: Vec<(i64, i64)>,
    pub active_outlets: Vec<String>,
}

pub struct Store {
    db: Connection,
    previous: HashMap<String, (u64, u64)>,
    known: HashSet<String>,
    dimensions: HashMap<String, i64>,
    last: i64,
    active_outlets: Vec<String>,
    pub status: Status,
}

impl Store {
    pub fn open(path: &Path, now: i64) -> Result<Self> {
        let mut db = Connection::open(path)?;
        db.busy_timeout(std::time::Duration::from_secs(5))?;
        db.execute_batch(
            "PRAGMA journal_mode=WAL; PRAGMA foreign_keys=ON;
            CREATE TABLE IF NOT EXISTS meta(key TEXT PRIMARY KEY, value INTEGER NOT NULL);
            CREATE TABLE IF NOT EXISTS outlets(id TEXT PRIMARY KEY, name TEXT NOT NULL);
            CREATE TABLE IF NOT EXISTS flows(id TEXT PRIMARY KEY, app TEXT NOT NULL,
              service TEXT NOT NULL, purpose TEXT NOT NULL, process TEXT NOT NULL,
              path TEXT NOT NULL, host TEXT NOT NULL, inlet TEXT NOT NULL,
              outlet TEXT NOT NULL, chain TEXT NOT NULL, evidence TEXT NOT NULL);
            CREATE TABLE IF NOT EXISTS usage(minute INTEGER NOT NULL, flow TEXT NOT NULL,
              up INTEGER NOT NULL, down INTEGER NOT NULL, PRIMARY KEY(minute,flow));
            CREATE INDEX IF NOT EXISTS usage_flow ON usage(flow);
            CREATE TABLE IF NOT EXISTS gaps(start INTEGER NOT NULL, end INTEGER NOT NULL);
            CREATE TABLE IF NOT EXISTS groups(app TEXT PRIMARY KEY, name TEXT NOT NULL);",
        )?;
        rollup::initialize(&mut db)?;
        db.execute("INSERT OR IGNORE INTO meta VALUES('started',?1)", [now])?;
        let started = db.query_row("SELECT value FROM meta WHERE key='started'", [], |r| r.get(0))?;
        let last = db
            .query_row("SELECT value FROM meta WHERE key='last'", [], |r| r.get::<_, i64>(0))
            .optional()?;
        if let Some(last) = last.filter(|t| now > *t + 5) {
            db.execute("INSERT INTO gaps VALUES(?1,?2)", params![last, now])?;
        }
        Ok(Self {
            db,
            previous: HashMap::new(),
            known: HashSet::new(),
            dimensions: HashMap::new(),
            last: 0,
            active_outlets: Vec::new(),
            status: Status {
                started,
                last_sample: last.unwrap_or(0),
                error: Some("waiting".into()),
                interval_ms: 1000,
                precision_seconds: 60,
            },
        })
    }

    pub fn open_reader(path: &Path) -> Result<Self> {
        let db = Connection::open_with_flags(path, OpenFlags::SQLITE_OPEN_READ_ONLY)?;
        db.busy_timeout(std::time::Duration::from_secs(5))?;
        Ok(Self {
            db,
            previous: HashMap::new(),
            known: HashSet::new(),
            dimensions: HashMap::new(),
            last: 0,
            active_outlets: Vec::new(),
            status: Status::default(),
        })
    }

    pub fn update_outlets(&mut self, outlets: &[(String, String)]) -> Result<()> {
        let tx = self.db.transaction()?;
        for (id, name) in outlets {
            tx.execute(
                "INSERT INTO outlets VALUES(?1,?2) ON CONFLICT(id) DO UPDATE SET name=excluded.name",
                params![id, name],
            )?;
        }
        tx.commit()?;
        self.active_outlets = outlets.iter().map(|(id, _)| id.clone()).collect();
        Ok(())
    }

    pub fn sample(&mut self, now: i64, flows: &[Flow]) -> Result<()> {
        let result = self.sample_inner(now, flows);
        if result.is_err() {
            self.dimensions.clear();
            self.known.clear();
        }
        result
    }

    fn sample_inner(&mut self, now: i64, flows: &[Flow]) -> Result<()> {
        let contiguous = self.last > 0 && now >= self.last && now - self.last <= 5;
        let tx = self.db.transaction()?;
        if self.last > 0 && !contiguous && now > self.last {
            tx.execute("INSERT INTO gaps VALUES(?1,?2)", params![self.last, now])?;
        }
        let mut next = HashMap::with_capacity(flows.len());
        let mut next_known = HashSet::new();
        let mut increments: HashMap<i64, (i64, i64)> = HashMap::new();
        for flow in flows {
            let id = format!("{}:{}", flow.id, flow.start);
            next.insert(id.clone(), (flow.upload, flow.download));
            let delta = if contiguous {
                match self.previous.get(&id) {
                    Some((up, down)) if flow.upload >= *up && flow.download >= *down => {
                        (flow.upload - up, flow.download - down)
                    }
                    None if flow.start >= self.last => (flow.upload, flow.download),
                    _ => (0, 0),
                }
            } else {
                (0, 0)
            };
            if delta == (0, 0) {
                continue;
            }
            // A route or attribution change creates a new immutable observation dimension.
            let dimension = serde_json::to_string(&(
                &id,
                &flow.process,
                &flow.path,
                &flow.host,
                &flow.inlet,
                &flow.outlet,
                &flow.chain,
            ))?;
            let key = serde_json::to_string(&(
                &flow.process,
                &flow.path,
                &flow.host,
                &flow.inlet,
                &flow.outlet,
                &flow.chain,
            ))?;
            let compact = if let Some(id) = self.dimensions.get(&key) {
                *id
            } else {
                let c = classify(&flow.process, &flow.path, &flow.host);
                let values = params![
                    c.app,
                    c.service,
                    c.purpose,
                    flow.process,
                    flow.path,
                    flow.host,
                    flow.inlet,
                    flow.outlet,
                    flow.chain,
                    c.evidence
                ];
                tx.prepare_cached("INSERT OR IGNORE INTO traffic_dimensions(app,service,purpose,process,path,host,inlet,outlet,chain,evidence) VALUES(?1,?2,?3,?4,?5,?6,?7,?8,?9,?10)")?.execute(values)?;
                let id = tx.prepare_cached("SELECT id FROM traffic_dimensions WHERE app=?1 AND service=?2 AND purpose=?3 AND process=?4 AND path=?5 AND host=?6 AND inlet=?7 AND outlet=?8 AND chain=?9 AND evidence=?10")?.query_row(values, |r| r.get(0))?;
                if self.dimensions.len() >= 8192 {
                    self.dimensions.clear();
                }
                self.dimensions.insert(key, id);
                id
            };
            next_known.insert(dimension.clone());
            if !self.known.contains(&dimension) {
                tx.prepare_cached(
                "INSERT OR IGNORE INTO flows SELECT ?1,app,service,purpose,process,path,host,inlet,outlet,chain,evidence FROM traffic_dimensions WHERE id=?2")?.execute(params![dimension,compact])?;
                tx.prepare_cached("INSERT OR IGNORE INTO outlets VALUES(?1,?2)")?
                    .execute(params![flow.outlet, flow.outlet_name])?;
            }
            let up = i64::try_from(delta.0)?;
            let down = i64::try_from(delta.1)?;
            let sum = increments.entry(compact).or_default();
            sum.0 += up;
            sum.1 += down;
            tx.prepare_cached("INSERT INTO usage VALUES(?1,?2,?3,?4) ON CONFLICT(minute,flow) DO UPDATE SET up=up+excluded.up,down=down+excluded.down")?.execute(
                params![now/60*60, dimension, up, down])?;
        }
        for (dimension, (up, down)) in increments {
            rollup::add(&tx, now / 60 * 60, dimension, up, down)?;
        }
        tx.execute(
            "INSERT INTO meta VALUES('rollup_last',?1) ON CONFLICT(key) DO UPDATE SET value=excluded.value",
            [now],
        )?;
        tx.execute(
            "INSERT INTO meta VALUES('last',?1) ON CONFLICT(key) DO UPDATE SET value=excluded.value",
            [now],
        )?;
        tx.commit()?;
        self.previous = next;
        self.known = next_known;
        self.last = now;
        self.status.last_sample = now;
        self.status.error = None;
        Ok(())
    }

    pub fn report(&self, start: i64, end: i64) -> Result<Report> {
        if start < 0 || end <= start {
            bail!("Invalid time range");
        }
        let mut statement = self.db.prepare_cached(rollup::REPORT_SQL)?;
        let rows = statement
            .query_map(
                params![
                    start / 60 * 60,
                    end,
                    ((start / 60 * 60 + 86399) / 86400) * 86400,
                    end / 86400 * 86400
                ],
                |r| {
                    let app: String = r.get(0)?;
                    let path: String = r.get(4)?;
                    Ok(Usage {
                        default_group: grouping::software_group(&app, &path),
                        app,
                        service: r.get(1)?,
                        purpose: r.get(2)?,
                        process: r.get(3)?,
                        path,
                        host: r.get(5)?,
                        inlet: r.get(6)?,
                        outlet: r.get(7)?,
                        outlet_name: r.get(8)?,
                        chain: r.get(9)?,
                        evidence: r.get(10)?,
                        upload: r.get(11)?,
                        download: r.get(12)?,
                    })
                },
            )?
            .collect::<rusqlite::Result<Vec<_>>>()?;
        let groups = self
            .db
            .prepare("SELECT app,name FROM groups")?
            .query_map([], |r| Ok((r.get(0)?, r.get(1)?)))?
            .collect::<rusqlite::Result<HashMap<_, _>>>()?;
        let outlets = self
            .db
            .prepare("SELECT id,name FROM outlets ORDER BY name")?
            .query_map([], |r| Ok((r.get(0)?, r.get(1)?)))?
            .collect::<rusqlite::Result<Vec<_>>>()?;
        let gaps = self
            .db
            .prepare("SELECT start,end FROM gaps WHERE end>?1 AND start<?2")?
            .query_map(params![start, end], |r| Ok((r.get(0)?, r.get(1)?)))?
            .collect::<rusqlite::Result<Vec<_>>>()?;
        Ok(Report {
            status: self.status.clone(),
            rows,
            groups,
            outlets,
            gaps,
            active_outlets: self.active_outlets.clone(),
        })
    }

    pub fn has_process_path(&self, path: &str) -> Result<bool> {
        Ok(self
            .db
            .query_row("SELECT EXISTS(SELECT 1 FROM flows WHERE path=?1)", [path], |r| r.get(0))?)
    }

    pub fn set_group(&mut self, apps: &[String], name: Option<&str>) -> Result<()> {
        if apps.is_empty() || apps.len() > 100 {
            bail!("Select 1–100 applications");
        }
        if name.is_some_and(|s| s.trim().is_empty() || s.len() > 120) {
            bail!("Invalid group name");
        }
        let tx = self.db.transaction()?;
        for app in apps {
            if let Some(name) = name {
                tx.execute(
                    "INSERT INTO groups VALUES(?1,?2) ON CONFLICT(app) DO UPDATE SET name=excluded.name",
                    params![app, name.trim()],
                )?;
            } else {
                tx.execute("DELETE FROM groups WHERE app=?1", [app])?;
            }
        }
        tx.commit()?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn flow(up: u64, down: u64) -> Flow {
        Flow {
            id: "a".into(),
            start: 90,
            process: "steam.exe".into(),
            path: "C:/Steam/steam.exe".into(),
            host: "cdn.steamcontent.com".into(),
            outlet: "direct".into(),
            outlet_name: "DIRECT".into(),
            upload: up,
            download: down,
            ..Flow::default()
        }
    }
    #[test]
    fn failed_sample_rolls_back_summaries_and_cached_dimensions() -> Result<()> {
        let mut s = Store::open(Path::new(":memory:"), 100)?;
        s.sample(100, &[])?;
        s.db.execute_batch("CREATE TRIGGER reject_summary BEFORE INSERT ON traffic_minutes BEGIN SELECT RAISE(ABORT,'test failure'); END;")?;
        let mut f = flow(20, 50);
        f.start = 100;
        assert!(s.sample(101, &[f.clone()]).is_err());
        assert!(s.dimensions.is_empty());
        assert!(s.report(0, 200)?.rows.is_empty());
        assert_eq!(
            s.db.query_row("SELECT count(*) FROM usage", [], |r| r.get::<_, i64>(0))?,
            0
        );
        s.db.execute_batch("DROP TRIGGER reject_summary;")?;
        s.sample(102, &[f])?;
        let r = s.report(0, 200)?;
        assert_eq!(r.rows.len(), 1);
        assert_eq!(r.rows[0].upload + r.rows[0].download, 70);
        Ok(())
    }

    #[test]
    fn rollups_match_raw_ranges_and_rebuild_after_legacy_writes() -> Result<()> {
        let mut s = Store::open(Path::new(":memory:"), 1)?;
        for (minute, up, down) in [
            (0, 2, 3),
            (60, 5, 7),
            (86340, 11, 13),
            (86400, 17, 19),
            (86460, 23, 29),
            (172800, 31, 37),
        ] {
            s.last = minute;
            s.previous.clear();
            let mut f = flow(up, down);
            f.id = format!("{minute}");
            f.start = minute;
            s.sample(minute + 1, &[f])?;
        }
        for start in [0, 1, 59, 60, 61, 86340, 86399, 86400, 86401, 172800] {
            for end in [1, 60, 61, 86399, 86400, 86401, 86460, 172800, 172861, 259200] {
                if end <= start {
                    continue;
                }
                let expected: (u64, u64) = s.db.query_row(
                    "SELECT COALESCE(SUM(up),0),COALESCE(SUM(down),0) FROM usage WHERE minute>=?1 AND minute<?2",
                    params![start / 60 * 60, end],
                    |r| Ok((r.get(0)?, r.get(1)?)),
                )?;
                let report = s.report(start, end)?;
                let actual = report
                    .rows
                    .iter()
                    .fold((0, 0), |(up, down), r| (up + r.upload, down + r.download));
                assert_eq!(actual, expected, "range {start}..{end}");
            }
        }
        s.db.execute("UPDATE usage SET down=down+41 WHERE minute=86400", [])?;
        s.db.execute("UPDATE meta SET value=value+1 WHERE key='last'", [])?;
        rollup::initialize(&mut s.db)?;
        let raw: u64 = s.db.query_row("SELECT SUM(down) FROM usage", [], |r| r.get(0))?;
        assert_eq!(s.report(0, 259200)?.rows.iter().map(|r| r.download).sum::<u64>(), raw);
        Ok(())
    }

    #[test]
    fn read_snapshot_does_not_block_recording() -> Result<()> {
        let path = std::env::temp_dir().join(format!("traffic-reader-{}.sqlite3", std::process::id()));
        {
            let mut writer = Store::open(&path, 100)?;
            writer.sample(100, &[])?;
            let reader = Store::open_reader(&path)?;
            reader.db.execute_batch("BEGIN")?;
            assert!(reader.report(0, 1000)?.rows.is_empty());
            let mut f = flow(17, 29);
            f.start = 100;
            writer.sample(101, &[f])?;
            assert!(reader.report(0, 1000)?.rows.is_empty());
            reader.db.execute_batch("COMMIT")?;
            assert_eq!(reader.report(0, 1000)?.rows[0].download, 29);
        }
        std::fs::remove_file(path)?;
        Ok(())
    }

    #[test]
    fn historical_openai_rows_gain_a_default_group_without_rewriting_ownership() -> Result<()> {
        let mut s = Store::open(Path::new(":memory:"), 100)?;
        let mut f = flow(20, 100);
        f.process = "ChatGPT.exe".into();
        f.path = "C:/Program Files/WindowsApps/OpenAI.Codex_1.0/app/ChatGPT.exe".into();
        s.sample(100, &[])?;
        f.start = 100;
        s.sample(101, &[f.clone()])?;
        s.set_group(&["ChatGPT".into()], Some("My tools"))?;
        let r = s.report(60, 180)?;
        assert_eq!(r.rows[0].app, "ChatGPT");
        assert_eq!(r.rows[0].default_group, "OpenAI");
        assert_eq!(r.rows[0].upload + r.rows[0].download, 120);
        assert_eq!(r.groups["ChatGPT"], "My tools");
        assert!(s.has_process_path(&f.path)?);
        assert!(!s.has_process_path("C:/Unrecorded.exe")?);
        Ok(())
    }
    #[test]
    fn accounting_baselines_deduplicates_gaps_and_groups_without_changing_bytes() -> Result<()> {
        let mut s = Store::open(Path::new(":memory:"), 100)?;
        s.sample(100, &[flow(10, 100)])?;
        s.sample(101, &[flow(20, 120)])?;
        s.sample(102, &[flow(20, 120)])?;
        s.sample(120, &[flow(900, 900)])?;
        s.sample(121, &[flow(902, 905)])?;
        let r = s.report(60, 180)?;
        assert_eq!(r.rows.iter().map(|r| r.upload + r.download).sum::<u64>(), 37);
        assert_eq!(r.gaps, vec![(102, 120)]);
        s.set_group(&["Steam".into()], Some("Games"))?;
        assert_eq!(s.report(60, 180)?.groups["Steam"], "Games");
        s.set_group(&["Steam".into()], None)?;
        assert!(s.report(60, 180)?.groups.is_empty());
        Ok(())
    }
    #[test]
    fn reopening_preserves_history_and_subscription_renames() -> Result<()> {
        let path = std::env::temp_dir().join(format!(
            "traffic-test-{}-{}.sqlite3",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)?
                .as_nanos()
        ));
        {
            let mut s = Store::open(&path, 100)?;
            let mut f = flow(10, 100);
            f.outlet = "profile:stable".into();
            f.outlet_name = "Old name".into();
            s.sample(100, &[f.clone()])?;
            f.upload = 20;
            s.sample(101, &[f.clone()])?;
            s.update_outlets(&[("profile:stable".into(), "New name".into())])?;
            f.upload = 30;
            s.sample(102, &[f])?;
            assert_eq!(s.report(60, 180)?.rows[0].outlet_name, "New name");
        }
        {
            let mut s = Store::open(&path, 200)?;
            let before = s.report(60, 240)?;
            assert_eq!(before.rows[0].upload, 20);
            assert_eq!(before.gaps, vec![(102, 200)]);
            s.sample(200, &[flow(900, 900)])?;
            assert_eq!(s.report(60, 240)?.rows[0].upload, 20);
        }
        std::fs::remove_file(path)?;
        Ok(())
    }
    #[test]
    fn new_connections_count_once_and_counter_reset_never_subtracts() -> Result<()> {
        let mut s = Store::open(Path::new(":memory:"), 100)?;
        s.sample(100, &[])?;
        let mut f = flow(20, 100);
        f.start = 100;
        s.sample(101, &[f.clone()])?;
        f.download = 3;
        f.upload = 1;
        s.sample(102, &[f.clone()])?;
        f.download = 5;
        s.sample(103, &[f])?;
        assert_eq!(
            s.report(60, 180)?
                .rows
                .iter()
                .map(|r| r.upload + r.download)
                .sum::<u64>(),
            122
        );
        Ok(())
    }
}
