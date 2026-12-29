//! `image.cutout` (Remove background): the border-connected background of an image fill becomes
//! transparent in a new image, one undo step, the fill keeps its crop and mode.

use base64::Engine as _;
use bellcraft_color::PaintKind;
use bellcraft_doc::NodeId;
use bellcraft_geom::Rect;
use serde_json::{Value, json};

use crate::Session;
use crate::params::id_of;

fn ex(s: &mut Session, cmd: &str, p: Value) -> Value {
    s.execute(cmd, &p).unwrap_or_else(|e| panic!("{cmd}: {e}"))
}

/// A 40 × 40 white picture with a red square in the middle, cut out from a file import.
fn image_layer(s: &mut Session) -> NodeId {
    let image = image::RgbaImage::from_fn(40, 40, |x, y| {
        if (12..28).contains(&x) && (12..28).contains(&y) {
            image::Rgba([230, 20, 20, 255])
        } else {
            image::Rgba([250, 250, 250, 255])
        }
    });
    let mut bytes = std::io::Cursor::new(Vec::new());
    image.write_to(&mut bytes, image::ImageFormat::Png).unwrap();
    let data = base64::engine::general_purpose::STANDARD.encode(bytes.into_inner());
    let id = id_of(&ex(s, "file.import", json!({"data": data, "name": "art.png", "x": 0, "y": 0}))["id"]).unwrap();
    ex(s, "node.set", json!({"ids": [id], "props": {"width": 40, "height": 40}}));
    id
}

fn color_at(s: &Session, ids: &[NodeId], x: f64, y: f64) -> [u8; 4] {
    let pix = bellcraft_render::render_area(s.doc().unwrap(), ids, Rect::new(x, y, x + 1.0, y + 1.0), 1.0).unwrap();
    let d = pix.data();
    [d[0], d[1], d[2], d[3]]
}

#[test]
fn the_border_background_becomes_transparent_and_the_subject_stays() {
    let mut s = Session::new();
    let id = image_layer(&mut s);
    let steps = s.ds().unwrap().history.undo.len();
    let r = ex(&mut s, "image.cutout", json!({"ids": [id]}));
    assert_eq!(r["changed"], 1);
    assert!(r["removed"].as_u64().unwrap() > 0);
    let new_key = r["images"][0]["image"].as_str().unwrap().to_string();
    let doc = s.doc().unwrap();
    let n = doc.node(id).unwrap();
    let PaintKind::Image(img) = &n.fills[0].kind else { panic!("still an image") };
    assert_eq!(img.image, new_key);
    // The corners are clear, the middle red square stays.
    assert_eq!(color_at(&s, &[id], 1.0, 1.0)[3], 0);
    assert_eq!(color_at(&s, &[id], 38.0, 38.0)[3], 0);
    let red = color_at(&s, &[id], 20.0, 20.0);
    assert!(red[0] > 200 && red[1] < 60 && red[3] == 255, "{red:?}");
    assert_eq!(s.ds().unwrap().history.undo.len(), steps + 1, "one undo step");
    ex(&mut s, "edit.undo", json!({}));
    let doc = s.doc().unwrap();
    let PaintKind::Image(img) = &doc.node(id).unwrap().fills[0].kind else { panic!("still an image") };
    assert_ne!(img.image, new_key, "undo restores the original image");
}

#[test]
fn tolerance_zero_removes_an_exact_flat_background() {
    let mut s = Session::new();
    let id = image_layer(&mut s);
    // Tolerance 0 still matches the exact flat border.
    let r = ex(&mut s, "image.cutout", json!({"ids": [id], "tolerance": 0.0}));
    assert_eq!(r["changed"], 1);
}
