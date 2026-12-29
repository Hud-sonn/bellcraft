//! Figma plugin compatibility: import `manifest.json` plugins and replay the operations their
//! JavaScript produces through the engine's own commands, all in one undo step.

use std::collections::HashMap;
use std::path::{Component, Path, PathBuf};

use serde_json::{Map, Value, json};

use crate::{EngineError, Session};
use bellcraft_doc::NodeId;
use bellcraft_figma_plugin::{FigmaManifest, MAX_SCRIPT_BYTES};
use bellcraft_plugin::{Access, Manifest, Permissions, PluginCommand};

use super::plugins::InstalledPlugin;

fn bad(msg: impl Into<String>) -> EngineError {
    EngineError::BadParams { cmd: "plugin.run".into(), msg: msg.into() }
}

/// The BellCraft plugin manifest a Figma plugin is installed as.
pub(crate) fn manifest(m: &FigmaManifest) -> Manifest {
    Manifest {
        id: bellcraft_figma_plugin::manifest::plugin_id(m),
        name: m.name.trim().to_string(),
        version: "1.0.0".into(),
        description: format!("Figma plugin (API {})", m.api),
        author: String::new(),
        main: m.main.clone(),
        api: bellcraft_plugin::API_VERSION,
        permissions: Permissions { access: Access::Write, ..Permissions::default() },
        commands: vec![PluginCommand { id: "run".into(), label: "Run".into(), params: Vec::new() }],
        widget: false,
        codegen: None,
        icon: None,
        color: None,
    }
}

/// The JavaScript file a Figma manifest names, inside the manifest's own folder.
pub(crate) fn script_path(manifest_path: &str, m: &FigmaManifest) -> Result<PathBuf, String> {
    let p = Path::new(&m.main);
    let escaped = p.is_absolute()
        || m.main.contains(':')
        || p.components().any(|c| !matches!(c, Component::Normal(_)))
        || m.main.split(['/', '\\']).any(|part| part.is_empty() || part == ".." || part == ".");
    if escaped {
        return Err(format!("`main` must be a relative path inside the plugin's folder (got `{}`)", m.main));
    }
    let dir = Path::new(manifest_path).parent().unwrap_or_else(|| Path::new("."));
    Ok(dir.join(p))
}

/// The Figma plugin's JavaScript, refusing anything larger than the limit.
pub(crate) fn read_script(manifest_path: &str, m: &FigmaManifest) -> Result<String, String> {
    let path = script_path(manifest_path, m)?;
    let bytes = crate::file_access::read_capped(&path, MAX_SCRIPT_BYTES as u64 + 1).map_err(|e| e.to_string())?;
    if bytes.len() > MAX_SCRIPT_BYTES {
        return Err(format!("the plugin script is too large ({} bytes; the limit is {MAX_SCRIPT_BYTES})", bytes.len()));
    }
    String::from_utf8(bytes).map_err(|_| "the plugin script isn't UTF-8 text".to_string())
}

/// Run an installed Figma plugin against the current page and replay its operations as one undo
/// step. Nothing is applied when the script or any operation fails.
pub(crate) fn run(s: &mut Session, p: &InstalledPlugin) -> Result<Value, EngineError> {
    #[cfg(target_arch = "wasm32")]
    {
        let _ = (s, p);
        Err(bad("Figma plugins need the desktop app: the browser build has no JavaScript engine"))
    }
    #[cfg(not(target_arch = "wasm32"))]
    {
        let manifest_path = p.path.as_deref().ok_or_else(|| bad("the Figma plugin has no manifest file to run from"))?;
        let text = crate::file_access::read_capped(manifest_path, bellcraft_plugin::manifest::MAX_MANIFEST_BYTES as u64)
            .map_err(|e| bad(e.to_string()))?;
        let text = String::from_utf8(text).map_err(|_| bad("the plugin manifest isn't UTF-8 text"))?;
        let fm = bellcraft_figma_plugin::manifest::parse(&text).map_err(bad)?;
        let script = read_script(manifest_path, &fm).map_err(bad)?;
        let page = s.page()?;
        let snapshot = s.execute("node.get", &json!({"id": page, "depth": 64}))?;
        let selection: Vec<u64> = s.selection().into_iter().map(|id| id.0).collect();
        let outcome = bellcraft_figma_plugin::run(&script, None, &snapshot, &selection, &bellcraft_figma_plugin::Limits::default())
            .map_err(|e| bad(format!("{}: {e}", p.manifest.name)))?;
        let label = p.manifest.name.clone();
        let applied = s.grouped(&label, |s| replay(s, page, &outcome.ops))?;
        Ok(json!({
            "plugin": p.manifest.id,
            "command": "run",
            "output": outcome.close_message.unwrap_or_default(),
            "logs": outcome.logs,
            "ops": applied,
            "figma": true,
        }))
    }
}

fn kind_for(t: &str) -> Result<&'static str, String> {
    match t.to_ascii_uppercase().as_str() {
        "FRAME" | "GROUP" | "COMPONENT_SET" => Ok("frame"),
        "RECTANGLE" => Ok("rectangle"),
        "ELLIPSE" => Ok("ellipse"),
        "POLYGON" => Ok("polygon"),
        "STAR" => Ok("star"),
        "LINE" => Ok("line"),
        "ARROW" => Ok("arrow"),
        "VECTOR" => Ok("vector"),
        "TEXT" => Ok("text"),
        "SECTION" => Ok("section"),
        "COMPONENT" | "INSTANCE" => Ok("component"),
        "SLICE" => Ok("slice"),
        other => Err(format!("Figma node type `{other}` isn't supported")),
    }
}

fn resolve(ids: &HashMap<String, NodeId>, v: &Value) -> Result<NodeId, String> {
    match v {
        Value::String(s) => ids.get(s).copied().or_else(|| s.parse::<u64>().ok().map(NodeId)).ok_or_else(|| format!("unknown node id `{s}`")),
        Value::Number(n) => n.as_u64().map(NodeId).ok_or_else(|| "invalid node id".to_string()),
        _ => Err("missing node id".to_string()),
    }
}

fn replay(s: &mut Session, page: NodeId, ops: &[Value]) -> Result<usize, EngineError> {
    let mut ids: HashMap<String, NodeId> = HashMap::new();
    let mut applied = 0usize;
    for (i, op) in ops.iter().enumerate() {
        let name = op.get("op").and_then(Value::as_str).ok_or_else(|| bad(format!("operation {i} has no `op`")))?;
        let fail = |msg: String| bad(format!("operation {i} ({name}): {msg}"));
        match name {
            "create" => {
                let spec = op.get("spec").and_then(Value::as_object).ok_or_else(|| fail("missing `spec`".into()))?;
                let figma_type = spec.get("type").and_then(Value::as_str).ok_or_else(|| fail("missing `type`".into()))?;
                let layer_type = kind_for(figma_type).map_err(fail)?;
                let mut p = Map::new();
                p.insert("type".into(), json!(layer_type));
                p.insert("select".into(), json!(false));
                for key in ["x", "y", "width", "height", "name", "text", "characters", "path", "points", "closed"] {
                    if let Some(v) = spec.get(key) {
                        p.insert(key.into(), v.clone());
                    }
                }
                if spec.get("type").and_then(Value::as_str).is_some_and(|t| t.eq_ignore_ascii_case("TEXT"))
                    && !p.contains_key("text")
                    && let Some(chars) = spec.get("characters")
                {
                    p.insert("text".into(), chars.clone());
                }
                if let Some(props) = spec.get("props").and_then(Value::as_object) {
                    p.insert("props".into(), Value::Object(props.clone()));
                }
                if let Some(parent) = spec.get("parent").and_then(Value::as_str)
                    && parent != page.0.to_string()
                    && let Ok(parent_id) = resolve(&ids, &json!(parent))
                {
                    p.insert("parent".into(), json!(parent_id.0));
                }
                let created = s.execute("node.create", &Value::Object(p))?;
                let id = created
                    .get("id")
                    .and_then(Value::as_u64)
                    .ok_or_else(|| fail("node.create returned no id".into()))?;
                if let Some(tmp) = spec.get("temp").or_else(|| spec.get("id")).and_then(Value::as_str) {
                    ids.insert(tmp.to_string(), NodeId(id));
                }
            }
            "set" => {
                let id = resolve(&ids, op.get("id").ok_or_else(|| fail("missing `id`".into()))?).map_err(fail)?;
                let props = op.get("props").cloned().unwrap_or_else(|| json!({}));
                s.execute("node.set", &json!({"id": id.0, "props": props}))?;
            }
            "move" => {
                let id = resolve(&ids, op.get("id").ok_or_else(|| fail("missing `id`".into()))?).map_err(fail)?;
                let parent_v = op.get("parent").ok_or_else(|| fail("missing `parent`".into()))?;
                let parent = resolve(&ids, parent_v).map_err(fail)?;
                let mut params = json!({"ids": [id.0], "parent": parent.0});
                if let Some(index) = op.get("index") {
                    params["index"] = index.clone();
                }
                s.execute("node.reparent", &params)?;
            }
            "remove" => {
                let id = resolve(&ids, op.get("id").ok_or_else(|| fail("missing `id`".into()))?).map_err(fail)?;
                s.execute("edit.delete", &json!({"ids": [id.0]}))?;
            }
            "select" => {
                let list = op.get("ids").and_then(Value::as_array).map(Vec::as_slice).unwrap_or(&[]);
                let mut out = Vec::new();
                for v in list {
                    let id = resolve(&ids, v).map_err(fail)?;
                    out.push(id.0);
                }
                s.execute("select.set", &json!({"ids": out}))?;
            }
            other => return Err(fail(format!("unsupported operation `{other}`"))),
        }
        applied += 1;
    }
    Ok(applied)
}
