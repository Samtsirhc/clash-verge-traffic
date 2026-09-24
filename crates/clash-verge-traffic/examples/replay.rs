use anyhow::Result;
use clash_verge_traffic::{Flow, Store};
use serde::Deserialize;
use std::{
    io::{self, BufRead},
    path::Path,
};

#[derive(Deserialize)]
struct Snapshot {
    time: i64,
    flows: Vec<Flow>,
}

fn main() -> Result<()> {
    let path = std::env::args()
        .nth(1)
        .ok_or_else(|| anyhow::anyhow!("Usage: replay DATABASE < snapshots.jsonl"))?;
    let mut store = None;
    let mut start = 0;
    let mut end = 0;
    for line in io::stdin().lock().lines() {
        let snapshot: Snapshot = serde_json::from_str(&line?)?;
        if store.is_none() {
            start = snapshot.time;
            store = Some(Store::open(Path::new(&path), start)?);
        }
        if let Some(store) = store.as_mut() {
            store.sample(snapshot.time, &snapshot.flows)?;
        }
        end = snapshot.time + 1;
    }
    if let Some(store) = store {
        println!("{}", serde_json::to_string(&store.report(start, end)?)?);
    }
    Ok(())
}
