//! Enchantments beyond vanilla: the server's registry through the helper plugin (vanilla,
//! datapacks and plugins), otherwise the definitions in the world's datapacks and in the mods
//! (`data/<ns>/enchantment/<name>.json`, data-driven since 1.21).

use crate::{
    ctx::Ctx,
    mc::fs::{self, ServerFs},
};
use parking_lot::Mutex;
use serde::Serialize;
use serde_json::Value;
use std::{
    collections::{BTreeMap, HashMap},
    io::Read,
    sync::LazyLock,
    time::{Duration, Instant},
};

#[derive(Serialize, Clone, Debug, utoipa::ToSchema)]
pub struct EnchantmentDef {
    pub id: String,
    /// The definition's `description` (a text component), when known.
    #[schema(value_type = Option<Object>)]
    pub name: Option<Value>,
    pub max_level: Option<i64>,
    /// `plugin`, `datapack` or `mod`
    pub source: &'static str,
}

type Cached = (Instant, Vec<EnchantmentDef>);
static CACHE: LazyLock<Mutex<HashMap<uuid::Uuid, Cached>>> = LazyLock::new(|| Mutex::new(HashMap::new()));
const TTL: Duration = Duration::from_secs(60);

fn from_definition(id: String, json: &Value, source: &'static str) -> EnchantmentDef {
    EnchantmentDef { id, name: json.get("description").cloned(), max_level: json.get("max_level").and_then(Value::as_i64), source }
}

/// `data/<ns>/enchantment/<path>.json` → `<ns>:<path>`
fn enchantment_id(name: &str) -> Option<String> {
    let rest = name.strip_prefix("data/")?;
    let (ns, rest) = rest.split_once('/')?;
    let path = rest.strip_prefix("enchantment/")?.strip_suffix(".json")?;
    (!ns.is_empty() && !path.is_empty()).then(|| format!("{ns}:{path}"))
}

/// Definitions inside a zip (datapack or mod jar).
fn from_zip(bytes: &[u8], source: &'static str) -> Vec<EnchantmentDef> {
    let Ok(mut zip) = zip::ZipArchive::new(std::io::Cursor::new(bytes)) else { return Vec::new() };
    let names: Vec<String> = zip.file_names().map(str::to_string).collect();
    let mut out = Vec::new();
    for name in names {
        let Some(id) = enchantment_id(&name) else { continue };
        let Ok(f) = zip.by_name(&name) else { continue };
        let mut s = String::new();
        if f.take(1024 * 1024).read_to_string(&mut s).is_ok()
            && let Ok(json) = serde_json::from_str::<Value>(&s)
        {
            out.push(from_definition(id, &json, source));
        }
    }
    out
}

async fn from_datapacks(ctx: &Ctx) -> Vec<EnchantmentDef> {
    let Ok(target) = super::target(ctx, false).await else { return Vec::new() };
    let Some(kt) = target.kinds.iter().find(|k| k.kind == super::Kind::Datapack) else { return Vec::new() };
    // kept per server for every user: the game's registries are no secret
    let shared = ctx.shared_fs();
    let fs: &dyn ServerFs = &shared;
    let mut out = Vec::new();
    for e in fs.list(&kt.folder).await.ok().flatten().unwrap_or_default() {
        if e.name.ends_with(".disabled") {
            continue;
        }
        let path = fs::join(&[&kt.folder, &e.name]);
        if !e.directory && e.name.to_lowercase().ends_with(".zip") {
            if let Ok(Some(bytes)) = ctx.download_shared(&path, 64 * 1024 * 1024).await {
                out.extend(tokio::task::spawn_blocking(move || from_zip(&bytes, "datapack")).await.unwrap_or_default());
            }
        } else if e.directory {
            // data/<ns>/enchantment/*.json
            let data = fs::join(&[&path, "data"]);
            for ns in fs.list(&data).await.ok().flatten().unwrap_or_default().into_iter().filter(|n| n.directory) {
                let dir = fs::join(&[&data, &ns.name, "enchantment"]);
                for f in fs.list(&dir).await.ok().flatten().unwrap_or_default() {
                    let Some(stem) = f.name.strip_suffix(".json") else { continue };
                    if let Some(json) = fs::read_json::<Value>(fs, &fs::join(&[&dir, &f.name])).await {
                        out.push(from_definition(format!("{}:{stem}", ns.name), &json, "datapack"));
                    }
                }
            }
        }
    }
    out
}

/// Mods' definitions, from the jars kept for their assets.
async fn from_mods(ctx: &Ctx) -> Vec<EnchantmentDef> {
    let sources = super::mod_assets::sources(ctx).await;
    tokio::task::spawn_blocking(move || {
        let mut out = Vec::new();
        for src in sources {
            for name in src.names() {
                let Some(id) = enchantment_id(name) else { continue };
                if let Some(bytes) = src.read(name)
                    && let Ok(json) = serde_json::from_slice::<Value>(&bytes)
                {
                    out.push(from_definition(id, &json, "mod"));
                }
            }
        }
        out
    })
    .await
    .unwrap_or_default()
}

pub async fn enchantments(ctx: &Ctx) -> Vec<EnchantmentDef> {
    if let Some((at, list)) = CACHE.lock().get(&ctx.uuid())
        && at.elapsed() < TTL
    {
        return list.clone();
    }
    let mut by_id: BTreeMap<String, EnchantmentDef> = BTreeMap::new();
    for d in from_mods(ctx).await.into_iter().chain(from_datapacks(ctx).await) {
        by_id.insert(d.id.clone(), d);
    }
    // the live registry knows everything that actually loaded; it wins
    if let Ok(v) = ctx.bridge("registry.enchantments", serde_json::json!({})).await {
        for e in v["enchantments"].as_array().cloned().unwrap_or_default() {
            let Some(id) = e["id"].as_str() else { continue };
            let known = by_id.remove(id);
            by_id.insert(
                id.to_string(),
                EnchantmentDef {
                    id: id.to_string(),
                    name: e.get("name").cloned().filter(|n| !n.is_null()).or(known.as_ref().and_then(|k| k.name.clone())),
                    max_level: e["max_level"].as_i64().or(known.and_then(|k| k.max_level)),
                    source: "plugin",
                },
            );
        }
    }
    let list: Vec<EnchantmentDef> = by_id.into_values().collect();
    CACHE.lock().insert(ctx.uuid(), (Instant::now(), list.clone()));
    list
}

#[cfg(test)]
mod tests {
    #[test]
    fn ids() {
        assert_eq!(super::enchantment_id("data/myplugin/enchantment/lifesteal.json").as_deref(), Some("myplugin:lifesteal"));
        assert_eq!(super::enchantment_id("data/x/enchantment/sub/deep.json").as_deref(), Some("x:sub/deep"));
        assert_eq!(super::enchantment_id("data/x/tags/enchantment/a.json"), None);
    }
}
