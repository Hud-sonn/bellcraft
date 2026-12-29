//! Figma plugin compatibility: importing a `manifest.json` folder and replaying its JavaScript's
//! operations against the real document as one undo step.

use serde_json::json;

use crate::Session;
use crate::components::tests::ex;
use crate::plugins_tests::{TempDir, layer_count, undo_len};

fn dir(tag: &str) -> TempDir {
    TempDir(std::env::temp_dir().join(format!("bellcraft-figma-{tag}-{}", std::process::id())))
}

fn write_plugin(dir: &TempDir, main: &str, script: &str) {
    std::fs::create_dir_all(&dir.0).unwrap();
    std::fs::write(
        dir.0.join("manifest.json"),
        json!({"name": "Card Maker", "id": "card-maker", "api": "1.0.0", "main": main, "editorType": ["figma"]}).to_string(),
    )
    .unwrap();
    let path = dir.0.join(main);
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent).unwrap();
    }
    std::fs::write(path, script).unwrap();
}

#[test]
fn figma_plugin_runs_as_one_undo_step_and_reports_output() {
    let d = dir("run");
    write_plugin(
        &d,
        "dist/code.js",
        r#"
            const frame = figma.createFrame();
            frame.name = "Card";
            frame.resize(320, 200);
            frame.x = 40; frame.y = 60;
            frame.fills = [{ type: "SOLID", color: { r: 1, g: 0, b: 0 } }];
            frame.cornerRadius = 12;
            const r = figma.createRectangle();
            r.resize(100, 40);
            frame.appendChild(r);
            const t = figma.createText();
            t.characters = "Hello";
            t.fontSize = 24;
            frame.appendChild(t);
            figma.currentPage.selection = [frame];
            figma.notify("built " + frame.children.length);
            figma.closePlugin("done");
        "#,
    );
    let mut s = Session::new();
    let imported = ex(&mut s, "plugin.import", json!({"path": d.0.to_string_lossy()}));
    assert_eq!(imported["id"], "figma.card-maker");
    assert_eq!(imported["figma"], true);
    assert_eq!(imported["loaded"], true);
    let before_layers = layer_count(&s);
    let before_undo = undo_len(&s);
    let out = ex(&mut s, "plugin.run", json!({"id": "figma.card-maker"}));
    assert_eq!(out["output"], "done");
    assert_eq!(out["figma"], true);
    assert!(out["ops"].as_u64().unwrap() >= 8, "{out}");
    assert!(out["logs"].as_array().unwrap().iter().any(|l| l == "built 2"), "{out}");
    assert_eq!(layer_count(&s), before_layers + 1);
    assert_eq!(undo_len(&s), before_undo + 1);
    let frame_id = s.selection()[0];
    let frame = ex(&mut s, "node.get", json!({"id": frame_id, "depth": 2}));
    assert_eq!(frame["name"], "Card");
    assert_eq!(frame["width"], 320.0);
    assert_eq!(frame["height"], 200.0);
    assert_eq!(frame["cornerRadius"], 12.0);
    assert_eq!(frame["fills"][0]["color"].as_str().unwrap().to_ascii_lowercase(), "#ff0000");
    let children = frame["children"].as_array().unwrap();
    assert_eq!(children.len(), 2);
    assert_eq!(children[0]["type"], "RECTANGLE");
    assert_eq!(children[1]["type"], "TEXT");
    assert_eq!(children[1]["characters"], "Hello");
    // Undo removes the whole plugin run in one step.
    ex(&mut s, "edit.undo", json!({}));
    assert_eq!(layer_count(&s), before_layers);
    assert_eq!(undo_len(&s), before_undo);
    // The manifest file is enough to import it again.
    let again = ex(&mut s, "plugin.import", json!({"path": d.0.join("manifest.json").to_string_lossy()}));
    assert_eq!(again["replaced"], true);
}

#[test]
fn figma_plugin_can_edit_existing_nodes_and_selection() {
    let d = dir("edit");
    write_plugin(
        &d,
        "code.js",
        r#"
            (async () => {
                await figma.loadFontAsync({ family: "Inter", style: "Regular" });
                const old = figma.currentPage.findOne(n => n.name === "Existing");
                old.fills = [{ type: "SOLID", color: { r: 0, g: 0.5, b: 1 } }];
                old.resize(200, 80);
                figma.currentPage.selection = [old];
            })().catch(e => figma.notify("error: " + e.message));
        "#,
    );
    let mut s = Session::new();
    let rect = ex(&mut s, "shape.rectangle", json!({"x": 0, "y": 0, "width": 10, "height": 10}))["id"].clone();
    ex(&mut s, "object.rename", json!({"id": rect, "name": "Existing"}));
    ex(&mut s, "plugin.import", json!({"path": d.0.to_string_lossy()}));
    let out = ex(&mut s, "plugin.run", json!({"id": "figma.card-maker"}));
    assert!(!out["logs"].as_array().unwrap().iter().any(|l| l.as_str().is_some_and(|s| s.starts_with("error:"))), "{out}");
    assert_eq!(s.selection()[0].0, rect.as_u64().unwrap());
    let got = ex(&mut s, "node.get", json!({"id": rect}));
    assert_eq!(got["width"], 200.0);
    assert_eq!(got["height"], 80.0);
    assert_eq!(got["fills"][0]["color"].as_str().unwrap().to_ascii_lowercase(), "#0080ff");
}

#[test]
fn figma_plugin_errors_change_nothing_and_bad_manifests_are_refused() {
    let d = dir("rollback");
    write_plugin(&d, "code.js", "figma.createFrame(); throw new Error('boom');");
    let mut s = Session::new();
    let before = layer_count(&s);
    ex(&mut s, "plugin.import", json!({"path": d.0.to_string_lossy()}));
    let err = s.execute("plugin.run", &json!({"id": "figma.card-maker"})).unwrap_err().to_string();
    assert!(err.contains("boom"), "{err}");
    assert_eq!(layer_count(&s), before);
    // A rejected operation leaves the document as it was, including earlier creates.
    std::fs::write(d.0.join("code.js"), "const f = figma.createFrame(); f.x = 'oops';").unwrap();
    let err = s.execute("plugin.run", &json!({"id": "figma.card-maker"})).unwrap_err().to_string();
    assert!(err.contains("must be a number"), "{err}");
    assert_eq!(s.plugins.last.as_ref().map(|l| l.0.as_str()), Some("figma.card-maker"));
    assert_eq!(layer_count(&s), before);
    // `main` may not leave the plugin's folder.
    let escaped = dir("escaped");
    write_plugin(&escaped, "../outside.js", "");
    let err = s.execute("plugin.import", &json!({"path": escaped.0.to_string_lossy()})).unwrap_err().to_string();
    assert!(err.contains("relative path"), "{err}");
}
