//! Remove background (`image.cutout`): flood-fills the border-touching background of an image fill
//! and makes it transparent, writing the result as a new PNG image in the document.

use std::collections::{HashMap, VecDeque};

use bellcraft_color::PaintKind;
use serde_json::{Value, json};

use crate::params::{get, num, req_index, req_targets};
use crate::{Result, Session, bad};

const CMD: &str = "image.cutout";

/// The chosen background tolerance in `p` (0..1, default 0.12).
fn tolerance(p: &Value) -> Result<f64> {
    match get(p, "tolerance") {
        None | Some(Value::Null) => Ok(0.12),
        Some(_) => num(p, "tolerance").filter(|t| (0.0..=1.0).contains(t)).ok_or_else(|| bad(CMD, "tolerance: a number from 0 to 1")),
    }
}

/// Removes the background connected to the border of an encoded image: returns the PNG bytes and
/// how many pixels became transparent.
fn remove_background(bytes: &[u8], tolerance: f64) -> std::result::Result<(Vec<u8>, usize), String> {
    let mut img = image::load_from_memory(bytes).map_err(|e| e.to_string())?.to_rgba8();
    let (w, h) = img.dimensions();
    if w == 0 || h == 0 {
        return Err("the image is empty".into());
    }
    let limit = (tolerance * 255.0).round() as i32;
    let mut seen = vec![false; (w * h) as usize];
    let mut queue: VecDeque<(u32, u32, [u8; 4])> = VecDeque::new();
    let push = |x: u32, y: u32, seen: &mut Vec<bool>, queue: &mut VecDeque<(u32, u32, [u8; 4])>| {
        let i = (y * w + x) as usize;
        if !seen[i] {
            seen[i] = true;
            queue.push_back((x, y, img.get_pixel(x, y).0));
        }
    };
    for x in 0..w {
        push(x, 0, &mut seen, &mut queue);
        push(x, h - 1, &mut seen, &mut queue);
    }
    for y in 1..h.saturating_sub(1) {
        push(0, y, &mut seen, &mut queue);
        push(w - 1, y, &mut seen, &mut queue);
    }
    let mut removed = 0usize;
    while let Some((x, y, seed)) = queue.pop_front() {
        img.get_pixel_mut(x, y).0[3] = 0;
        removed += 1;
        let neighbors = [
            (x.wrapping_sub(1), y, x > 0),
            (x + 1, y, x + 1 < w),
            (x, y.wrapping_sub(1), y > 0),
            (x, y + 1, y + 1 < h),
        ];
        for (nx, ny, ok) in neighbors {
            if !ok {
                continue;
            }
            let i = (ny * w + nx) as usize;
            if seen[i] {
                continue;
            }
            let p = img.get_pixel(nx, ny).0;
            let close = p.iter().zip(seed.iter()).all(|(a, b)| (i32::from(*a) - i32::from(*b)).abs() <= limit);
            if close {
                seen[i] = true;
                queue.push_back((nx, ny, seed));
            }
        }
    }
    if removed == 0 {
        return Err("nothing matched the background at this tolerance".into());
    }
    let mut png = std::io::Cursor::new(Vec::new());
    image::DynamicImage::ImageRgba8(img).write_to(&mut png, image::ImageFormat::Png).map_err(|e| e.to_string())?;
    Ok((png.into_inner(), removed))
}

pub fn cutout(s: &mut Session, p: &Value) -> Result<Value> {
    let ids = req_targets(CMD, s, p)?;
    let tolerance = tolerance(p)?;
    let stroke = super::strokes(CMD, p)?;
    let mut jobs: Vec<(bellcraft_doc::NodeId, usize, String)> = Vec::new();
    {
        let doc = s.doc()?;
        for &id in &ids {
            let n = doc.get(id)?;
            let list = if stroke { &n.strokes } else { &n.fills };
            let index = match get(p, "index") {
                None | Some(Value::Null) => {
                    if stroke {
                        list.iter().rposition(|f| matches!(f.kind, PaintKind::Image(_)))
                    } else {
                        super::top_image_fill(n)
                    }
                    .ok_or_else(|| bad(CMD, format!("“{}” has no image fill to remove the background from", n.name)))?
                }
                Some(_) => req_index(CMD, p, "index")?,
            };
            let fill = list.get(index).ok_or_else(|| bad(CMD, "no paint at that index"))?;
            let PaintKind::Image(img) = &fill.kind else { return Err(bad(CMD, "that fill is not an image")) };
            jobs.push((id, index, img.image.clone()));
        }
    }
    let mut made: HashMap<String, (String, u32, u32)> = HashMap::new();
    let mut removed_any = 0usize;
    for (_, _, key) in &jobs {
        if made.contains_key(key) {
            continue;
        }
        let bytes = {
            let doc = s.doc()?;
            let data = doc.images.get(key).ok_or_else(|| bad(CMD, "the image's data is missing"))?;
            data.bytes().ok_or_else(|| bad(CMD, "the image's bytes are not loaded yet"))?
        };
        let (png, removed) = remove_background(&bytes, tolerance).map_err(|e| bad(CMD, e))?;
        removed_any += removed;
        let doc = s.doc_mut()?;
        let (hash, w, h) = crate::cmd::create::add_readable_image(doc, png).map_err(|e| bad(CMD, e))?;
        made.insert(key.clone(), (hash, w, h));
    }
    let mut changed = 0usize;
    let mut images = Vec::new();
    {
        let doc = s.doc_mut()?;
        for (id, index, key) in &jobs {
            let Some((hash, w, h)) = made.get(key) else { continue };
            let n = put_fill_image(doc, *id, *index, stroke, hash)?;
            changed += n;
            images.push(json!({"id": id.0, "image": hash, "width": w, "height": h}));
        }
    }
    if changed == 0 {
        return Err(bad(CMD, "the layers have no image paints"));
    }
    Ok(json!({"changed": changed, "images": images, "removed": removed_any}))
}

/// Puts `image` in layer `id`'s fill (or stroke) `index`, keeping its fill mode, crop, position and
/// adjustments.
fn put_fill_image(doc: &mut bellcraft_doc::Document, id: bellcraft_doc::NodeId, index: usize, stroke: bool, image: &str) -> Result<usize> {
    let n = doc.get_mut(id)?;
    let list = if stroke { &mut n.strokes } else { &mut n.fills };
    let Some(paint) = list.get_mut(index) else { return Ok(0) };
    if !matches!(paint.kind, PaintKind::Image(_)) {
        return Ok(0);
    }
    super::set_image(paint, image);
    if stroke {
        n.styles.stroke = None;
    } else {
        n.styles.fill = None;
    }
    Ok(1)
}
