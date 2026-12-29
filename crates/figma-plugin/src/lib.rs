//! Figma plugin compatibility: runs a Figma plugin's bundled JavaScript (`manifest.json`'s
//! `main`) in an embedded JavaScript engine with a `figma` API shim. The shim records document
//! operations against a snapshot of the current page; BellCraft applies them to the real document
//! in one undo step. See `crates/engine/src/extensions/figma.rs`.

pub mod manifest;

use serde_json::Value;

pub use manifest::{FigmaManifest, MANIFEST_FILE, MAX_SCRIPT_BYTES};

/// Execution limits for a plugin run.
#[derive(Clone, Debug)]
pub struct Limits {
    /// Loop iteration budget (protects the app from endless loops).
    pub loop_iterations: u64,
    /// Nested call budget.
    pub recursion: usize,
}

impl Default for Limits {
    fn default() -> Self {
        Self { loop_iterations: 50_000_000, recursion: 256 }
    }
}

/// What a plugin run produced.
#[derive(Clone, Debug, Default)]
pub struct Outcome {
    /// Document operations, in order, as the shim recorded them.
    pub ops: Vec<Value>,
    /// Messages from `figma.notify` and the shim.
    pub logs: Vec<String>,
    /// The message passed to `figma.closePlugin`, if any.
    pub close_message: Option<String>,
}

#[cfg(not(target_arch = "wasm32"))]
const PRELUDE: &str = include_str!("prelude.js");

/// Run `script` against `snapshot` (the page tree as `node.get` returns it) and `selection`.
#[cfg(not(target_arch = "wasm32"))]
pub fn run(script: &str, ui_html: Option<&str>, snapshot: &Value, selection: &[u64], limits: &Limits) -> Result<Outcome, String> {
    use boa_engine::property::Attribute;
    use boa_engine::{Context, JsValue, Source, js_string};

    if script.len() > MAX_SCRIPT_BYTES {
        return Err(format!("the plugin script is too large ({} bytes; the limit is {MAX_SCRIPT_BYTES})", script.len()));
    }
    let mut context = Context::default();
    context.runtime_limits_mut().set_loop_iteration_limit(limits.loop_iterations);
    context.runtime_limits_mut().set_recursion_limit(limits.recursion);

    let snap = JsValue::from_json(snapshot, &mut context).map_err(|e| format!("snapshot: {e}"))?;
    context.register_global_property(js_string!("__bellcraft_snapshot"), snap, Attribute::all()).map_err(|e| format!("snapshot: {e}"))?;
    let html = ui_html.unwrap_or("");
    context.register_global_property(js_string!("__html__"), js_string!(html), Attribute::all()).map_err(|e| format!("ui: {e}"))?;
    let selection_json = Value::Array(selection.iter().map(|id| Value::from(*id)).collect());
    let sel = JsValue::from_json(&selection_json, &mut context).map_err(|e| format!("selection: {e}"))?;
    context.register_global_property(js_string!("__bellcraft_selection"), sel, Attribute::all()).map_err(|e| format!("selection: {e}"))?;

    context.eval(Source::from_bytes(PRELUDE)).map_err(|e| format!("Figma shim failed to load: {e}"))?;
    context.eval(Source::from_bytes(script)).map_err(|e| format!("plugin error: {e}"))?;
    context.run_jobs().map_err(|e| format!("plugin job error: {e}"))?;

    let ops_json = context
        .eval(Source::from_bytes("JSON.stringify(__bellcraft_ops)"))
        .map_err(|e| format!("plugin result: {e}"))?
        .to_string(&mut context)
        .map_err(|e| format!("plugin result: {e}"))?
        .to_std_string_escaped();
    let logs_json = context
        .eval(Source::from_bytes("JSON.stringify(__bellcraft_logs)"))
        .map_err(|e| format!("plugin logs: {e}"))?
        .to_string(&mut context)
        .map_err(|e| format!("plugin logs: {e}"))?
        .to_std_string_escaped();
    let ops: Vec<Value> = serde_json::from_str(&ops_json).map_err(|e| format!("plugin operations: {e}"))?;
    let logs: Vec<String> = serde_json::from_str(&logs_json).map_err(|e| format!("plugin logs: {e}"))?;
    let mut close_message = None;
    let mut kept = Vec::with_capacity(ops.len());
    for op in ops {
        if op.get("op").and_then(Value::as_str) == Some("closePlugin") {
            close_message = Some(op.get("message").and_then(Value::as_str).unwrap_or_default().to_string());
        } else if !matches!(op.get("op").and_then(Value::as_str), Some("showUI" | "closeUI" | "uiMessage" | "storage" | "export" | "notify")) {
            kept.push(op);
        }
    }
    Ok(Outcome { ops: kept, logs, close_message })
}

/// Figma plugins need the desktop app's JavaScript engine.
#[cfg(target_arch = "wasm32")]
pub fn run(_: &str, _: Option<&str>, _: &Value, _: &[u64], _: &Limits) -> Result<Outcome, String> {
    Err("Figma plugins need the desktop app: the browser build has no JavaScript engine".into())
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn page() -> Value {
        json!({"id": 1, "type": "PAGE", "name": "Page 1", "children": [{"id": 2, "type": "FRAME", "name": "Existing", "x": 10, "y": 20, "width": 100, "height": 50, "children": []}]})
    }

    #[test]
    fn creates_nodes_and_sets_properties() {
        let script = r#"
            const frame = figma.createFrame();
            frame.name = "Card";
            frame.resize(320, 200);
            frame.x = 40; frame.y = 60;
            frame.fills = [{ type: "SOLID", color: { r: 1, g: 1, b: 1 }, opacity: 1 }];
            frame.cornerRadius = 12;
            const r = figma.createRectangle();
            r.resize(100, 40);
            r.fills = [{ type: "SOLID", color: { r: 1, g: 0, b: 0 } }];
            frame.appendChild(r);
            const t = figma.createText();
            t.characters = "Hello";
            t.fontSize = 24;
            t.fontName = { family: "Inter", style: "Bold" };
            frame.appendChild(t);
            figma.notify("done");
        "#;
        let out = run(script, None, &page(), &[], &Limits::default()).unwrap();
        assert!(out.ops.iter().any(|o| o["op"] == "create" && o["spec"]["type"] == "FRAME"));
        assert!(out.ops.iter().any(|o| o["op"] == "create" && o["spec"]["type"] == "RECTANGLE"));
        assert!(out.ops.iter().any(|o| o["spec"]["type"] == "TEXT" || o["props"]["characters"] == "Hello"), "{:?}", out.ops);
        assert!(out.ops.iter().any(|o| o["op"] == "set" && o["props"]["name"] == "Card"));
        assert!(out.ops.iter().any(|o| o["op"] == "move"));
        assert_eq!(out.logs.last().map(String::as_str), Some("done"));
    }

    #[test]
    fn async_plugin_and_existing_page_nodes_work() {
        let script = r#"
            (async () => {
                await figma.loadFontAsync({ family: "Inter", style: "Regular" });
                const old = figma.currentPage.findOne(n => n.name === "Existing");
                old.fills = [{ type: "SOLID", color: { r: 0, g: 0.5, b: 1 } }];
                old.resize(200, 80);
                figma.currentPage.selection = [old];
            })().catch(e => figma.notify("error: " + e.message));
        "#;
        let out = run(script, Some("<html></html>"), &page(), &[], &Limits::default()).unwrap();
        assert!(out.ops.iter().any(|o| o["op"] == "set" && o["id"] == "2"), "{:?}", out.ops);
        assert!(out.ops.iter().any(|o| o["op"] == "select" && o["ids"] == json!(["2"])), "ops={:?} logs={:?}", out.ops, out.logs);
        assert!(!out.logs.iter().any(|l| l.starts_with("error:")), "{:?}", out.logs);
    }

    #[test]
    fn infinite_loops_are_stopped() {
        let mut limits = Limits::default();
        limits.loop_iterations = 1000;
        let err = run("while (true) {}", None, &page(), &[], &limits).unwrap_err();
        assert!(err.to_lowercase().contains("loop"), "{err}");
    }
}
