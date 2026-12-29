use serde::{Deserialize, Serialize};
use serde_json::Value;

pub const MANIFEST_FILE: &str = "manifest.json";
pub const MAX_SCRIPT_BYTES: usize = 4 * 1024 * 1024;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct FigmaManifest {
    pub name: String,
    #[serde(default)]
    pub id: String,
    pub api: String,
    pub main: String,
    #[serde(default, rename = "editorType")]
    pub editor_type: Vec<String>,
    #[serde(default, rename = "networkAccess")]
    pub network_access: Option<Value>,
    #[serde(default, rename = "documentAccess")]
    pub document_access: Option<String>,
}

pub fn parse(text: &str) -> Result<FigmaManifest, String> {
    let v: Value = serde_json::from_str(text).map_err(|e| format!("invalid JSON: {e}"))?;
    if !looks_like(&v) {
        return Err("not a Figma plugin manifest (needs name, api and a .js main)".into());
    }
    serde_json::from_value(v).map_err(|e| format!("invalid Figma manifest: {e}"))
}

pub fn looks_like(v: &Value) -> bool {
    let Some(o) = v.as_object() else { return false };
    let api_ok = o.get("api").and_then(Value::as_str).is_some_and(|s| s.split('.').all(|p| p.parse::<u32>().is_ok()) && s.matches('.').count() >= 1);
    let main_ok = o.get("main").and_then(Value::as_str).is_some_and(|s| s.ends_with(".js"));
    api_ok && main_ok && o.get("name").and_then(Value::as_str).is_some_and(|s| !s.trim().is_empty())
}

pub fn plugin_id(m: &FigmaManifest) -> String {
    let raw = if m.id.trim().is_empty() { &m.name } else { &m.id };
    let mut out = String::from("figma.");
    for c in raw.chars().flat_map(char::to_lowercase) {
        if c.is_ascii_alphanumeric() { out.push(c); } else if !out.ends_with('.') && !out.ends_with('-') { out.push('-'); }
    }
    let out = out.trim_end_matches(['.', '-']).to_string();
    if out == "figma." { format!("figma.{}", &m.name.to_lowercase().replace(' ', "-")) } else { out }
}
