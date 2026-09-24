use anyhow::{Context as _, Result};
use clash_verge_traffic::{Flow, Report, Status, Store};
use parking_lot::{Mutex, RwLock};
use serde_yaml_ng::Value;
use std::{
    collections::HashMap,
    sync::{Arc, OnceLock},
    time::{Duration, Instant},
};

use crate::{config::Config, core::handle::Handle, process::AsyncHandler, utils::dirs};

#[cfg(windows)]
#[path = "traffic_windows.rs"]
mod windows;

#[cfg(windows)]
#[path = "traffic_icons.rs"]
mod icons;

static STORE: OnceLock<Arc<Mutex<Store>>> = OnceLock::new();
static READER: OnceLock<Mutex<ReportReader>> = OnceLock::new();
static STATUS: RwLock<Option<Status>> = RwLock::new(None);
static ACTIVE_OUTLETS: RwLock<Vec<String>> = RwLock::new(Vec::new());

struct ReportReader {
    store: Store,
    cache: HashMap<(i64, i64), (Instant, Report)>,
}

fn now() -> i64 {
    chrono::Utc::now().timestamp()
}

pub fn start() {
    AsyncHandler::spawn(|| async {
        let result = tokio::task::spawn_blocking(|| {
            dirs::app_home_dir().and_then(|p| Store::open(&p.join("traffic-history.sqlite3"), now()))
        })
        .await
        .context("Traffic database initialization task failed")
        .and_then(|result| result);
        let store = match result {
            Ok(store) => Arc::new(Mutex::new(store)),
            Err(error) => {
                log::error!("Traffic history unavailable: {error}");
                return;
            }
        };
        if STORE.set(Arc::clone(&store)).is_err() {
            return;
        }
        *STATUS.write() = Some(store.lock().status.clone());
        match dirs::app_home_dir().and_then(|p| Store::open_reader(&p.join("traffic-history.sqlite3"))) {
            Ok(reader) => {
                let _ = READER.set(Mutex::new(ReportReader {
                    store: reader,
                    cache: HashMap::new(),
                }));
            }
            Err(e) => log::error!("Traffic reader unavailable: {e}"),
        }
        #[cfg(windows)]
        let mut process_paths: HashMap<String, String> = HashMap::new();
        let mut routes = HashMap::new();
        let mut captured: HashMap<String, (String, String)> = HashMap::new();
        let mut generation = String::new();
        let mut refresh = 0;
        loop {
            let config = Config::runtime().await.latest_arc();
            let signature = config
                .config
                .as_ref()
                .and_then(|c| serde_json::to_string(c).ok())
                .unwrap_or_default();
            if signature != generation || now() - refresh >= 30 {
                match route_catalog().await {
                    Ok((new_routes, outlets)) => {
                        routes = new_routes;
                        *ACTIVE_OUTLETS.write() = outlets.iter().map(|(id, _)| id.clone()).collect();
                        let updated = store.lock().update_outlets(&outlets);
                        if let Err(e) = updated {
                            log::error!("Traffic catalog: {e}");
                        }
                        generation = signature;
                        refresh = now();
                    }
                    Err(e) => {
                        routes.clear();
                        log::warn!("Traffic attribution unavailable: {e}");
                        refresh = now();
                    }
                }
            }
            let snapshot = tokio::time::timeout(Duration::from_secs(4), Handle::mihomo().get_connections()).await;
            match snapshot {
                Ok(Ok(snapshot)) => {
                    let mut flows = Vec::new();
                    let mut live_ids = std::collections::HashSet::new();
                    let connections = snapshot.connections.unwrap_or_default();
                    #[cfg(windows)]
                    let owners = {
                        let live: std::collections::HashSet<_> =
                            connections.iter().map(|c| format!("{}:{}", c.id, c.start)).collect();
                        process_paths.retain(|key, _| live.contains(key));
                        let missing: std::collections::HashSet<_> = connections
                            .iter()
                            .filter(|c| {
                                c.metadata.process_path.is_empty()
                                    && !process_paths.contains_key(&format!("{}:{}", c.id, c.start))
                            })
                            .map(|c| {
                                (
                                    c.metadata.source_ip.to_string(),
                                    c.metadata.source_port.parse().unwrap_or(0),
                                    c.metadata.inbound_port.parse().unwrap_or(0),
                                )
                            })
                            .collect();
                        if missing.is_empty() {
                            HashMap::new()
                        } else {
                            tokio::task::spawn_blocking(move || windows::owners(&missing))
                                .await
                                .unwrap_or_default()
                        }
                    };
                    for c in connections {
                        let m = c.metadata;
                        let mut path = m.process_path.to_string();
                        let mut process = m.process.to_string();
                        #[cfg(windows)]
                        if path.is_empty()
                            && let Some(owner) = process_paths.get(&format!("{}:{}", c.id, c.start)).or_else(|| {
                                owners.get(&(
                                    m.source_ip.to_string(),
                                    m.source_port.parse().unwrap_or(0),
                                    m.inbound_port.parse().unwrap_or(0),
                                ))
                            })
                        {
                            path = owner.clone();
                            process_paths.insert(format!("{}:{}", c.id, c.start), path.clone());
                            if process.is_empty() {
                                process = path.rsplit(['\\', '/']).next().unwrap_or("").to_owned();
                            }
                        }
                        let node = c.chains.first().map(|s| s.as_str()).unwrap_or("");
                        let (outlet, outlet_name) = if node == "DIRECT" {
                            ("direct".into(), "直连".into())
                        } else if matches!(node, "REJECT" | "REJECT-DROP") {
                            continue;
                        } else {
                            let key = format!("{}:{}", c.id, c.start);
                            live_ids.insert(key.clone());
                            let known = routes.get(node).cloned().or_else(|| {
                                let matches: std::collections::HashSet<_> = c
                                    .provider_chains
                                    .iter()
                                    .flatten()
                                    .filter_map(|p| routes.get(&format!("provider:{p}")).cloned())
                                    .collect();
                                if matches.len() == 1 {
                                    matches.into_iter().next()
                                } else {
                                    None
                                }
                            });
                            captured
                                .entry(key)
                                .or_insert_with(|| {
                                    known.unwrap_or_else(|| ("unknown-proxy".into(), "未归属代理".into()))
                                })
                                .clone()
                        };
                        flows.push(Flow {
                            id: c.id.to_string(),
                            start: chrono::DateTime::parse_from_rfc3339(&c.start)
                                .map(|d| d.timestamp())
                                .unwrap_or(0),
                            process,
                            path,
                            host: m.host.to_string(),
                            inlet: m.connection_type.as_str().to_owned(),
                            outlet,
                            outlet_name,
                            chain: c.chains.iter().map(|s| s.as_str()).collect::<Vec<_>>().join(" → "),
                            upload: c.upload,
                            download: c.download,
                        });
                    }
                    captured.retain(|id, _| live_ids.contains(id));
                    let copy = Arc::clone(&store);
                    if let Err(e) = tokio::task::spawn_blocking(move || {
                        let mut s = copy.lock();
                        if let Err(e) = s.sample(now(), &flows) {
                            s.status.error = Some(format!("Database: {e}"));
                        }
                        *STATUS.write() = Some(s.status.clone());
                    })
                    .await
                    {
                        log::error!("Traffic recorder: {e}");
                    }
                }
                _ => {
                    let mut s = store.lock();
                    s.status.error = Some("core-unavailable".into());
                    *STATUS.write() = Some(s.status.clone());
                }
            }
            tokio::time::sleep(Duration::from_secs(1)).await;
        }
    });
}

fn identity(v: &Value) -> Vec<String> {
    [
        "type",
        "server",
        "port",
        "uuid",
        "password",
        "username",
        "cipher",
        "network",
        "sni",
        "servername",
        "public-key",
    ]
    .iter()
    .map(|k| {
        v.get(*k)
            .map(|x| serde_json::to_string(x).unwrap_or_default())
            .unwrap_or_default()
    })
    .collect()
}

async fn route_catalog() -> Result<(HashMap<String, (String, String)>, Vec<(String, String)>)> {
    let profiles = Config::profiles().await.latest_arc();
    let runtime = Config::runtime().await.latest_arc();
    let runtime = runtime.config.as_ref().context("Runtime is not ready")?;
    let mut provider_sources: HashMap<String, Vec<(String, String, String)>> = HashMap::new();
    let mut sources: HashMap<String, Vec<(String, String, Vec<String>)>> = HashMap::new();
    let mut outlets = vec![
        ("direct".into(), "直连".into()),
        ("unknown-proxy".into(), "未归属代理".into()),
    ];
    for p in profiles
        .items
        .iter()
        .flatten()
        .filter(|p| matches!(p.itype.as_deref(), Some("remote" | "local")))
    {
        let (Some(uid), Some(file)) = (&p.uid, &p.file) else {
            continue;
        };
        let name = p.name.as_deref().unwrap_or(uid).to_string();
        let id = format!("profile:{uid}");
        outlets.push((id.clone(), name.clone()));
        let raw = tokio::fs::read_to_string(dirs::app_profiles_dir()?.join(file.as_str())).await?;
        let value: Value = serde_yaml_ng::from_str(&raw)?;
        for (key, provider) in value
            .get("proxy-providers")
            .and_then(Value::as_mapping)
            .into_iter()
            .flatten()
        {
            if let (Some(key), Some(url)) = (key.as_str(), provider.get("url").and_then(Value::as_str)) {
                provider_sources
                    .entry(key.into())
                    .or_default()
                    .push((id.clone(), name.clone(), url.into()));
            }
        }
        for node in value.get("proxies").and_then(Value::as_sequence).into_iter().flatten() {
            if let Some(node_name) = node.get("name").and_then(Value::as_str) {
                sources
                    .entry(node_name.to_owned())
                    .or_default()
                    .push((id.clone(), name.clone(), identity(node)));
            }
        }
    }
    let mut routes = HashMap::new();
    for node in runtime
        .get("proxies")
        .and_then(Value::as_sequence)
        .into_iter()
        .flatten()
    {
        let Some(name) = node.get("name").and_then(Value::as_str) else {
            continue;
        };
        let Some(candidates) = sources.get(name) else {
            continue;
        };
        let identity = identity(node);
        let matches: Vec<_> = candidates.iter().filter(|c| c.2 == identity).collect();
        if matches.len() == 1 {
            routes.insert(name.into(), (matches[0].0.clone(), matches[0].1.clone()));
        }
    }
    for (key, provider) in runtime
        .get("proxy-providers")
        .and_then(Value::as_mapping)
        .into_iter()
        .flatten()
    {
        if let (Some(key), Some(url)) = (key.as_str(), provider.get("url").and_then(Value::as_str)) {
            let matches: Vec<_> = provider_sources
                .get(key)
                .into_iter()
                .flatten()
                .filter(|p| p.2 == url)
                .collect();
            if matches.len() == 1 {
                routes.insert(format!("provider:{key}"), (matches[0].0.clone(), matches[0].1.clone()));
            }
        }
    }
    Ok((routes, outlets))
}

#[tauri::command]
pub fn traffic_status() -> Option<Status> {
    STATUS.read().clone()
}

#[tauri::command]
pub async fn traffic_report(start: i64, end: i64) -> Result<Report, String> {
    tokio::task::spawn_blocking(move || {
        let mut reader = READER.get().ok_or("Traffic database is preparing")?.lock();
        let key = (start, end);
        let cached = reader
            .cache
            .get(&key)
            .filter(|(at, _)| at.elapsed() < Duration::from_secs(10))
            .map(|(_, report)| report.clone());
        let mut report = match cached {
            Some(report) => report,
            None => {
                let report = reader.store.report(start, end).map_err(|e| e.to_string())?;
                reader.cache.retain(|_, (at, _)| at.elapsed() < Duration::from_secs(10));
                if reader.cache.len() >= 8 {
                    reader.cache.clear();
                }
                reader.cache.insert(key, (Instant::now(), report.clone()));
                report
            }
        };
        drop(reader);
        report.status = STATUS.read().clone().unwrap_or_default();
        report.active_outlets = ACTIVE_OUTLETS.read().clone();
        Ok(report)
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
pub async fn traffic_app_icon(paths: Vec<String>) -> Result<Option<String>, String> {
    #[cfg(windows)]
    {
        let reader = READER.get().ok_or("Traffic database is preparing")?;
        let cache = dirs::app_home_dir()
            .map_err(|e| e.to_string())?
            .join("cache/traffic-icons-v1");
        tokio::task::spawn_blocking(move || {
            for path in paths.into_iter().take(8) {
                let known = reader.lock().store.has_process_path(&path).unwrap_or(false);
                if known && let Some(icon) = icons::load(&path, &cache) {
                    return Some(icon);
                }
            }
            None
        })
        .await
        .map_err(|e| e.to_string())
    }
    #[cfg(not(windows))]
    {
        let _ = paths;
        Ok(None)
    }
}

#[tauri::command]
pub async fn traffic_set_group(apps: Vec<String>, name: Option<String>) -> Result<(), String> {
    let store = Arc::clone(STORE.get().ok_or("Traffic database has not started")?);
    tokio::task::spawn_blocking(move || {
        store
            .lock()
            .set_group(&apps, name.as_deref())
            .map_err(|e| e.to_string())?;
        if let Some(reader) = READER.get() {
            reader.lock().cache.clear();
        }
        Ok(())
    })
    .await
    .map_err(|e| e.to_string())?
}
