use anyhow::Result;
use rusqlite::{Connection, Transaction, params};

const FIELDS: &str = "app,service,purpose,process,path,host,inlet,outlet,chain,evidence";

pub fn initialize(db: &mut Connection) -> Result<()> {
    db.execute_batch(
        "CREATE INDEX IF NOT EXISTS flows_path ON flows(path);
        CREATE TABLE IF NOT EXISTS traffic_dimensions(
          id INTEGER PRIMARY KEY, app TEXT NOT NULL, service TEXT NOT NULL, purpose TEXT NOT NULL,
          process TEXT NOT NULL, path TEXT NOT NULL, host TEXT NOT NULL, inlet TEXT NOT NULL,
          outlet TEXT NOT NULL, chain TEXT NOT NULL, evidence TEXT NOT NULL,
          UNIQUE(app,service,purpose,process,path,host,inlet,outlet,chain,evidence));
        CREATE TABLE IF NOT EXISTS traffic_minutes(
          minute INTEGER NOT NULL, dimension INTEGER NOT NULL, up INTEGER NOT NULL, down INTEGER NOT NULL,
          PRIMARY KEY(minute,dimension)) WITHOUT ROWID;
        CREATE TABLE IF NOT EXISTS traffic_days(
          day INTEGER NOT NULL, dimension INTEGER NOT NULL, up INTEGER NOT NULL, down INTEGER NOT NULL,
          PRIMARY KEY(day,dimension)) WITHOUT ROWID;",
    )?;
    let current: bool = db.query_row(
        "SELECT EXISTS(SELECT 1 FROM meta WHERE key='rollup_last' AND value=COALESCE((SELECT value FROM meta WHERE key='last'),0))",
        [], |r| r.get(0))?;
    if current {
        return Ok(());
    }
    // Rebuild after an older executable has written raw records; commit the watermark with the summaries.
    let tx = db.transaction()?;
    tx.execute_batch("DELETE FROM traffic_minutes; DELETE FROM traffic_days; DELETE FROM traffic_dimensions;")?;
    tx.execute_batch(&format!(
        "INSERT INTO traffic_dimensions({FIELDS}) SELECT DISTINCT {FIELDS} FROM flows;"
    ))?;
    let join = FIELDS
        .split(',')
        .map(|f| format!("f.{f}=d.{f}"))
        .collect::<Vec<_>>()
        .join(" AND ");
    tx.execute_batch(&format!("CREATE TEMP TABLE traffic_mapping AS SELECT f.id AS flow,d.id AS dimension FROM flows f JOIN traffic_dimensions d ON {join};
        CREATE INDEX traffic_mapping_flow ON traffic_mapping(flow);
        INSERT INTO traffic_minutes SELECT u.minute,m.dimension,SUM(u.up),SUM(u.down)
          FROM usage u JOIN traffic_mapping m ON m.flow=u.flow GROUP BY u.minute,m.dimension;
        DROP TABLE traffic_mapping;
        INSERT INTO traffic_days SELECT minute/86400*86400,dimension,SUM(up),SUM(down)
          FROM traffic_minutes GROUP BY minute/86400*86400,dimension;
        INSERT INTO meta VALUES('rollup_last',COALESCE((SELECT value FROM meta WHERE key='last'),0))
          ON CONFLICT(key) DO UPDATE SET value=excluded.value;"))?;
    tx.commit()?;
    Ok(())
}

pub fn add(tx: &Transaction<'_>, minute: i64, dimension: i64, up: i64, down: i64) -> Result<()> {
    tx.prepare_cached(
        "INSERT INTO traffic_minutes VALUES(?1,?2,?3,?4)
        ON CONFLICT(minute,dimension) DO UPDATE SET up=up+excluded.up,down=down+excluded.down",
    )?
    .execute(params![minute, dimension, up, down])?;
    tx.prepare_cached(
        "INSERT INTO traffic_days VALUES(?1,?2,?3,?4)
        ON CONFLICT(day,dimension) DO UPDATE SET up=up+excluded.up,down=down+excluded.down",
    )?
    .execute(params![minute / 86400 * 86400, dimension, up, down])?;
    Ok(())
}

// Whole UTC days use daily summaries; only the two partial days use minute summaries.
// The caller preserves the original minute-rounded lower bound and exclusive upper bound.
pub const REPORT_SQL: &str = "WITH totals AS (
    SELECT dimension,SUM(up) AS up,SUM(down) AS down FROM (
      SELECT dimension,up,down FROM traffic_days WHERE day>=?3 AND day<?4
      UNION ALL
      SELECT dimension,up,down FROM traffic_minutes WHERE minute>=?1 AND minute<?2 AND minute<?3
      UNION ALL
      SELECT dimension,up,down FROM traffic_minutes WHERE minute>=?1 AND minute<?2 AND minute>=?4 AND minute>=?3
    ) GROUP BY dimension)
    SELECT f.app,f.service,f.purpose,f.process,f.path,f.host,f.inlet,f.outlet,o.name,f.chain,f.evidence,t.up,t.down
    FROM totals t JOIN traffic_dimensions f ON f.id=t.dimension JOIN outlets o ON o.id=f.outlet";
