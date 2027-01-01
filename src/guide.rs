//! The interactive guide: one HTML page holding the meshes, the steps and the viewer. Nothing is loaded from the web.
use crate::order::{self, Part};
use crate::panel::{Design, M, Res, State, UNIT, cols_of, inverse, mul, run, steps_of};
use serde_json::{Value, json};

const PAGE: &str = include_str!("viewer.html");
const HARDWARE: &str = "#c8503c";
const COLOURS: [&str; 8] = ["#3f8f86", "#d8cfb8", "#5b83b8", "#e0a04a", "#8d79b4", "#7fa35c", "#b9776b", "#6aa9c4"];

fn base64(data: &[u8]) -> String {
    const A: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::with_capacity(data.len().div_ceil(3) * 4);
    for c in data.chunks(3) {
        let n = (c[0] as u32) << 16 | (*c.get(1).unwrap_or(&0) as u32) << 8 | *c.get(2).unwrap_or(&0) as u32;
        for k in 0..4 {
            out.push(if k > c.len() { '=' } else { A[(n >> (18 - 6 * k) & 63) as usize] as char });
        }
    }
    out
}

/// A body's mesh, as fine as the host will hand over: corners as 16-bit steps across its box.
fn mesh(body: &str) -> Option<Value> {
    for tolerance in [0.1, 0.25, 0.6, 1.5, 4.0] {
        let Ok(m) = run("model.mesh", json!({"body": body, "tolerance": tolerance})) else { continue };
        let at: Vec<[f64; 3]> = m["positions"].as_array()?.iter().filter_map(|p| Some([p[0].as_f64()?, p[1].as_f64()?, p[2].as_f64()?])).collect();
        let (mut lo, mut hi) = ([f64::MAX; 3], [f64::MIN; 3]);
        for p in &at {
            for i in 0..3 {
                lo[i] = lo[i].min(p[i]);
                hi[i] = hi[i].max(p[i]);
            }
        }
        let size: [f64; 3] = std::array::from_fn(|i| (hi[i] - lo[i]).max(1e-9));
        let corners: Vec<u8> = at.iter().flat_map(|p| (0..3).flat_map(|i| (((p[i] - lo[i]) / size[i] * 65535.0).round() as u16).to_le_bytes()).collect::<Vec<_>>()).collect();
        let faces: Vec<u8> = m["triangles"].as_array()?.iter().flat_map(|t| (0..3).flat_map(|i| (t[i].as_u64().unwrap_or(0) as u16).to_le_bytes()).collect::<Vec<_>>()).collect();
        return (!faces.is_empty()).then(|| json!({"lo": lo, "size": size, "p": base64(&corners), "t": base64(&faces)}));
    }
    None
}

struct Meshes {
    names: Vec<(String, Option<usize>)>,
    list: Vec<Value>,
}
impl Meshes {
    fn get(&mut self, body: &str) -> Option<usize> {
        if let Some(k) = self.names.iter().find(|n| n.0 == body) {
            return k.1;
        }
        let k = mesh(body).map(|m| {
            self.list.push(m);
            self.list.len() - 1
        });
        self.names.push((body.into(), k));
        k
    }
}

/// Every body of a component and of what it holds, placed in the world. Columns first, as WebGL takes them.
fn bodies(d: &Design, comp: u64, at: &M, meshes: &mut Meshes, out: &mut Vec<Value>, missed: &mut Vec<String>, deep: usize) {
    for b in d.comp(comp).and_then(|c| c["bodies"].as_array()).into_iter().flatten().filter_map(Value::as_str) {
        match meshes.get(b) {
            Some(k) => {
                let m: Vec<f64> = (0..4).flat_map(|c| (0..4).map(move |r| if r < 3 { at[r][c] } else if c == 3 { 1.0 } else { 0.0 })).collect();
                out.push(json!({"mesh": k, "m": m}));
            }
            None if !missed.iter().any(|m| m == b) => missed.push(b.into()),
            None => {}
        }
    }
    if deep < 32 {
        for (c, o) in d.children(comp) {
            bodies(d, c["id"].as_u64().unwrap_or(0), &mul(at, &cols_of(&o["transform"])), meshes, out, missed, deep + 1);
        }
    }
}

/// The page, and the bodies that could not be drawn.
pub fn page(st: &State, d: &Design, parts: &[Part], title: &str) -> Res<(String, Vec<String>)> {
    let (mut meshes, mut missed) = (Meshes { names: vec![], list: vec![] }, Vec::new());
    // Where the scope itself stands in the world, from any one of its parts.
    let parent: M = d.children(st.scope).first().and_then(|(_, o)| {
        let p = run("occurrence.properties", json!({"occurrence": o["id"], "descendants": true})).ok()?;
        let m = &p["placement"]["world"]["matrix"];
        let world: M = crate::panel::rows_of(if m.is_array() { m } else { &p["placement"]["in_parent"]["matrix"] })?;
        Some(mul(&world, &inverse(&cols_of(&o["transform"]))))
    }).unwrap_or(UNIT);
    let steps = steps_of(st, parts);
    let to = order::into(parts, &steps, st.axis);
    let mut kinds: Vec<u64> = Vec::new();
    let mut drawn = Vec::new();
    for p in parts {
        let small = order::fitted(parts, p.id, st.axis);
        if !small && !kinds.contains(&p.comp) { kinds.push(p.comp) }
        let colour = if small { HARDWARE } else { COLOURS[kinds.iter().position(|k| *k == p.comp).unwrap_or(0) % COLOURS.len()] };
        let place = d.children(st.scope).into_iter().find(|(_, o)| o["id"].as_u64() == Some(p.id)).map_or(UNIT, |(_, o)| cols_of(&o["transform"]));
        let mut g = Vec::new();
        bodies(d, p.comp, &mul(&parent, &place), &mut meshes, &mut g, &mut missed, 0);
        drawn.push(json!({"name": p.name, "col": colour, "g": g, "m": []}));
    }
    let list: Vec<Value> = st.steps.iter().enumerate().map(|(k, s)| json!({
        "title": if s.title.is_empty() { order::title(parts, &steps, k, to[k], st.axis) } else { s.title.clone() },
        "text": s.text, "parts": steps[k].parts, "dist": s.dist, "into": to[k],
    })).collect();
    let data = json!({"version": 1, "title": title, "intro": st.intro, "axis": st.axis, "big": st.big, "meshes": meshes.list, "parts": drawn, "steps": list});
    // `</` would end the page's data block early.
    Ok((PAGE.replace("/*DATA*/", &data.to_string().replace("</", "<\\/")), missed))
}
