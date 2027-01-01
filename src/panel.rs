//! The SolidCraft side: reads the parts, keeps the steps in the design, fills the panel and shows the view.
wit_bindgen::generate!({ path: "wit", world: "panel-plugin" });

use crate::order::{self, Part, Step};
use craft::plugin::commands;
use craft::plugin::types::{Datum, FieldFailure, PluginError, Value as Cell};
use craft::plugin::ui::{self, ButtonSpec, Column, Declarations, DockZone, Field, FieldKind, FormSpec, Layout, Node, PanelSpec, SelectionMode, TableSpec, UiEvent, Widget};
use serde_json::{Value, json};

const PANEL: &str = "explode";
const LIVE: &str = "Explode Studio (live)";
pub(crate) type Res<T> = Result<T, PluginError>;
struct Plugin;

pub(crate) fn fail<T>(msg: impl ToString) -> Res<T> {
    Err(PluginError::InvalidInput(FieldFailure { field: "explode".into(), reason: msg.to_string() }))
}
pub(crate) fn run(id: &str, args: Value) -> Res<Value> {
    serde_json::from_str(&commands::run(id, &args.to_string())?).or_else(|e| fail(format!("{id}: {e}")))
}
fn v3(v: &Value) -> Option<[f64; 3]> {
    Some([v.get(0)?.as_f64()?, v.get(1)?.as_f64()?, v.get(2)?.as_f64()?])
}

/// One step: its parts' occurrence ids, what they are, how far they move, and the user's own words for the guide.
#[derive(Clone, Default)]
pub(crate) struct Rec {
    ids: Vec<u64>,
    label: String,
    pub dist: f64,
    pub title: String,
    pub text: String,
}

/// What is kept in the design.
#[derive(Clone)]
pub(crate) struct State {
    pub scope: u64,
    scope_name: String,
    pub axis: usize,
    gap: f64,
    pos: f64,
    one: bool,
    /// First assembled first.
    pub steps: Vec<Rec>,
    /// The guide's heading and opening words, when the user has written them.
    title: String,
    pub intro: String,
    pub big: usize,
}
impl State {
    fn load() -> Res<Option<State>> {
        let d = run("storage.get", json!({}))?;
        let d = &d["document"];
        if !d["steps"].is_array() {
            return Ok(None);
        }
        Ok(Some(State {
            scope: d["scope"].as_u64().unwrap_or(0),
            scope_name: d["scope_name"].as_str().unwrap_or("Whole design").into(),
            axis: (d["axis"].as_u64().unwrap_or(2) as usize).min(2),
            gap: d["gap"].as_f64().unwrap_or(15.0),
            pos: d["pos"].as_f64().unwrap_or(0.0),
            one: d["one"].as_bool().unwrap_or(false),
            steps: d["steps"].as_array().unwrap().iter().map(|s| Rec {
                ids: s["ids"].as_array().map(|a| a.iter().filter_map(Value::as_u64).collect()).unwrap_or_default(),
                label: s["label"].as_str().unwrap_or("").into(),
                dist: s["dist"].as_f64().unwrap_or(0.0),
                title: s["title"].as_str().unwrap_or("").into(),
                text: s["text"].as_str().unwrap_or("").into(),
            }).collect(),
            title: d["title"].as_str().unwrap_or("").into(),
            intro: d["intro"].as_str().unwrap_or("").into(),
            big: d["big"].as_u64().unwrap_or(0) as usize,
        }))
    }
    fn save(&self) -> Res<()> {
        let steps: Vec<Value> = self.steps.iter().map(|s| json!({"ids": s.ids, "label": s.label, "dist": s.dist, "title": s.title, "text": s.text})).collect();
        run("storage.set", json!({"document": {"version": 1, "scope": self.scope, "scope_name": self.scope_name, "axis": self.axis, "gap": self.gap,
            "pos": self.pos, "one": self.one, "steps": steps, "big": self.big, "title": self.title, "intro": self.intro}}))?;
        Ok(())
    }
}

fn clear_live() -> Res<()> {
    run("explode.show", json!({}))?;
    let views = run("explode.list", json!({}))?;
    for v in views["views"].as_array().into_iter().flatten() {
        if v["name"] == LIVE {
            run("explode.delete", json!({"view": v["id"]}))?;
        }
    }
    Ok(())
}

/// The moves of every part at the state's position, along the axis.
fn moves(st: &State, pos: f64) -> Vec<Value> {
    let off: Vec<f64> = st.steps.iter().map(|s| s.dist).collect();
    order::spread(&off, st.big, pos / 100.0, st.one).iter().zip(&st.steps).filter(|(d, _)| d.abs() > 1e-6).flat_map(|(d, s)| {
        let mut t = [0.0; 3];
        t[st.axis] = *d;
        s.ids.iter().map(move |id| json!({"occurrence": id, "translate": t}))
    }).collect()
}
fn show_at(st: &mut State) -> Res<()> {
    clear_live()?;
    // A part deleted since the steps were worked out: measure again, and it drops out.
    let d = Design::read()?;
    if st.steps.iter().any(|s| s.ids.iter().any(|id| d.owner(*id).is_none())) {
        let parts = measure(&d, st.scope)?;
        stack(st, &parts);
    }
    let m = moves(st, st.pos);
    if !m.is_empty() {
        run("explode.create", json!({"name": LIVE, "moves": m}))?;
        run("explode.show", json!({"view": LIVE}))?;
    }
    Ok(())
}

pub(crate) struct Design {
    comps: Vec<Value>,
}
impl Design {
    fn read() -> Res<Design> {
        let c = run("component.list", json!({"compact": true, "bodies": true}))?;
        Ok(Design { comps: c["components"].as_array().cloned().unwrap_or_default() })
    }
    pub(crate) fn comp(&self, id: u64) -> Option<&Value> {
        self.comps.iter().find(|c| c["id"].as_u64() == Some(id))
    }
    fn owner(&self, occ: u64) -> Option<&Value> {
        self.comps.iter().find(|c| c["occurrences"].as_array().is_some_and(|o| o.iter().any(|o| o["id"].as_u64() == Some(occ))))
    }
    /// (component, its occurrence) placed directly in component `scope`.
    pub(crate) fn children(&self, scope: u64) -> Vec<(&Value, &Value)> {
        self.comps.iter().flat_map(|c| c["occurrences"].as_array().into_iter().flatten().map(move |o| (c, o))).filter(|(_, o)| o["parent"].as_u64() == Some(scope)).collect()
    }
}
fn bodies(c: &Value) -> usize {
    c["bodies"].as_array().map_or(0, Vec::len)
}

/// The component to take apart: the one picked (or the one around a picked single part), else the whole design.
fn scope_of_selection(d: &Design) -> Res<u64> {
    let sel = run("selection.get", json!({"detail": true}))?;
    for it in sel["items"].as_array().into_iter().flatten() {
        let path = it["path"].as_array().or_else(|| it["occurrence_path"].as_array());
        let Some(occ) = path.and_then(|p| p.last()).and_then(Value::as_u64) else { continue };
        let Some(c) = d.owner(occ) else { continue };
        let id = c["id"].as_u64().unwrap_or(0);
        if bodies(c) > 1 || d.children(id).len() > 1 {
            return Ok(id);
        }
        return Ok(c["occurrences"].as_array().and_then(|o| o.iter().find(|o| o["id"].as_u64() == Some(occ))).and_then(|o| o["parent"].as_u64()).unwrap_or(0));
    }
    Ok(0)
}

fn is_hardware(c: &Value) -> Res<bool> {
    let m = run("component.metadata", json!({"component": c["id"]}))?;
    let pn = m["part_number"].as_str().unwrap_or("");
    Ok(["ISO ", "DIN ", "ASME ", "ANSI ", "GOST ", "JIS "].iter().any(|s| pn.starts_with(s)))
}

fn joint_end(j: &Value) -> Option<u64> {
    j.as_u64().or_else(|| j["occurrence"].as_u64()).or_else(|| j["path"].as_array().and_then(|p| p.last()).and_then(Value::as_u64))
}

/// A placement: three rows of four, as SolidCraft's `matrix` gives it.
pub(crate) type M = [[f64; 4]; 3];
pub(crate) const UNIT: M = [[1.0, 0.0, 0.0, 0.0], [0.0, 1.0, 0.0, 0.0], [0.0, 0.0, 1.0, 0.0]];
pub(crate) fn rows_of(v: &Value) -> Option<M> {
    let mut m = UNIT;
    for (r, row) in m.iter_mut().enumerate() {
        for (c, x) in row.iter_mut().enumerate() { *x = v[r][c].as_f64()? }
    }
    Some(m)
}
/// component.list gives a placement as four columns, and leaves out one that moves nothing.
pub(crate) fn cols_of(v: &Value) -> M {
    let mut m = UNIT;
    for (r, row) in m.iter_mut().enumerate() {
        for (c, x) in row.iter_mut().enumerate() { *x = v[c][r].as_f64().unwrap_or(*x) }
    }
    m
}
fn apply(m: &M, p: [f64; 3]) -> [f64; 3] {
    std::array::from_fn(|r| m[r][0] * p[0] + m[r][1] * p[1] + m[r][2] * p[2] + m[r][3])
}
pub(crate) fn mul(a: &M, b: &M) -> M {
    std::array::from_fn(|r| std::array::from_fn(|c| (0..3).map(|k| a[r][k] * b[k][c]).sum::<f64>() + if c == 3 { a[r][3] } else { 0.0 }))
}
pub(crate) fn inverse(m: &M) -> M {
    std::array::from_fn(|r| std::array::from_fn(|c| if c < 3 { m[c][r] } else { -(0..3).map(|k| m[k][r] * m[k][3]).sum::<f64>() }))
}

/// Every part placed in `scope`, in world coordinates. Each component is measured once; its copies are
/// worked out from their placements, which keeps big assemblies inside the host's call limit.
fn measure(d: &Design, scope: u64) -> Res<Vec<Part>> {
    let joints = run("joint.list", json!({}))?;
    // SolidCraft names the joint that seats its own hardware "<part> seat", the part on side b.
    let seats: Vec<u64> = joints["joints"].as_array().into_iter().flatten().filter(|j| j["name"].as_str().is_some_and(|n| n.trim_end_matches(|c: char| c.is_ascii_digit() || c == ' ').ends_with(" seat"))).filter_map(|j| joint_end(&j["b"])).collect();
    let pairs: Vec<(u64, u64)> = joints["joints"].as_array().into_iter().flatten().filter_map(|j| Some((joint_end(&j["a"])?, joint_end(&j["b"])?))).collect();
    let mut out: Vec<Part> = Vec::new();
    for c in &d.comps {
        let placed: Vec<&Value> = c["occurrences"].as_array().into_iter().flatten().filter(|o| o["parent"].as_u64() == Some(scope)).collect();
        let Some(first) = placed.first() else { continue };
        let p = run("occurrence.properties", json!({"occurrence": first["id"], "descendants": true}))?;
        let (mut lo, mut hi, mut com, mut vol) = ([f64::MAX; 3], [f64::MIN; 3], [0.0; 3], 0.0);
        for b in p["bodies"].as_array().into_iter().flatten() {
            let (Some(a), Some(z), Some(c), Some(v)) = (v3(&b["bbox"]["min"]), v3(&b["bbox"]["max"]), v3(&b["center_of_mass"]), b["volume_mm3"].as_f64()) else { continue };
            for i in 0..3 {
                lo[i] = lo[i].min(a[i]);
                hi[i] = hi[i].max(z[i]);
                com[i] += c[i] * v;
            }
            vol += v;
        }
        if vol <= 0.0 {
            continue;
        }
        let com = com.map(|x| x / vol);
        let linked = |id: u64| pairs.iter().find_map(|&(a, b)| if a == id { Some(b) } else if b == id { Some(a) } else { None });
        // Only a part seated by a joint can be standard hardware, so the rest need no lookup.
        let any = |f: &dyn Fn(u64) -> bool| placed.iter().any(|o| o["id"].as_u64().is_some_and(f));
        let hardware = any(&|i| seats.contains(&i)) || (any(&|i| linked(i).is_some()) && is_hardware(c)?);
        let here = rows_of(&p["placement"]["world"]["matrix"]).or_else(|| rows_of(&p["placement"]["in_parent"]["matrix"])).unwrap_or(UNIT);
        let parent = mul(&here, &inverse(&cols_of(&first["transform"])));
        for o in &placed {
            let id = o["id"].as_u64().unwrap_or(0);
            let at = mul(&parent, &cols_of(&o["transform"]));
            let from = mul(&at, &inverse(&here));
            let (mut l, mut h) = ([f64::MAX; 3], [f64::MIN; 3]);
            for k in 0..8usize {
                let q = apply(&from, std::array::from_fn(|i| if k >> i & 1 == 0 { lo[i] } else { hi[i] }));
                for i in 0..3 {
                    l[i] = l[i].min(q[i]);
                    h[i] = h[i].max(q[i]);
                }
            }
            let col = |k: usize| [at[0][k], at[1][k], at[2][k]];
            out.push(Part {
                id, comp: c["id"].as_u64().unwrap_or(0), name: c["name"].as_str().unwrap_or("Part").into(), lo: l, hi: h, com: apply(&from, com), vol,
                hw: hardware.then(|| (col(3), col(2))), host: if hardware { linked(id) } else { None },
            });
        }
    }
    Ok(out)
}

/// Distances again for the state's steps, from the parts as they are now. Parts gone from the design drop out.
fn stack(st: &mut State, parts: &[Part]) {
    let keep = |s: &Rec| Step { parts: s.ids.iter().filter_map(|id| parts.iter().position(|p| p.id == *id)).collect() };
    st.steps.retain(|s| !keep(s).parts.is_empty());
    let steps: Vec<Step> = st.steps.iter().map(keep).collect();
    let off = order::distances(parts, &steps, st.axis, st.gap);
    st.big = order::largest(parts, &steps);
    for ((rec, s), d) in st.steps.iter_mut().zip(&steps).zip(off) {
        rec.ids = s.parts.iter().map(|&i| parts[i].id).collect();
        rec.label = order::label(parts, s);
        rec.dist = d;
    }
}

fn analyse(scope: u64, old: Option<State>) -> Res<State> {
    clear_live()?;
    let d = Design::read()?;
    let c = d.comp(scope);
    let name = if scope == 0 { "Whole design".to_string() } else { c.and_then(|c| c["name"].as_str()).unwrap_or("Component").to_string() };
    let parts = measure(&d, scope)?;
    if parts.len() < 2 {
        let n = c.map_or(0, bodies);
        return fail(if n > 1 {
            format!("{name} is one part made of {n} bodies. An exploded view moves parts, so press Bodies to parts first (Undo puts them back).")
        } else {
            format!("{name} has nothing to take apart: pick an assembly with two or more parts.")
        });
    }
    let same = old.as_ref().filter(|o| o.scope == scope);
    let axis = same.map_or_else(|| order::best_axis(&parts), |o| o.axis);
    let mut st = State { scope, scope_name: name, axis, gap: old.as_ref().map_or(15.0, |o| o.gap), pos: 100.0, one: old.as_ref().is_some_and(|o| o.one), steps: vec![], big: 0,
        title: same.map(|o| o.title.clone()).unwrap_or_default(), intro: same.map(|o| o.intro.clone()).unwrap_or_default() };
    st.steps = order::steps(&parts, axis).iter().map(|s| Rec { ids: s.parts.iter().map(|&i| parts[i].id).collect(), ..Rec::default() }).collect();
    // Words the user wrote stay with the same parts.
    for s in &mut st.steps {
        let mut mine = s.ids.clone();
        mine.sort_unstable();
        if let Some(o) = same.and_then(|o| o.steps.iter().find(|o| { let mut i = o.ids.clone(); i.sort_unstable(); i == mine })) {
            (s.title, s.text) = (o.title.clone(), o.text.clone());
        }
    }
    stack(&mut st, &parts);
    Ok(st)
}
fn restack(st: &mut State) -> Res<()> {
    clear_live()?;
    let parts = measure(&Design::read()?, st.scope)?;
    stack(st, &parts);
    Ok(())
}

/// Characters in a line of the Help tab.
const HELP_WIDTH: usize = 32;
fn fill(st: &State) -> Res<()> {
    let mut d = vec![
        Datum { path: "/ctl/axis".into(), value: Cell::Text(["X", "Y", "Z"][st.axis].into()) },
        Datum { path: "/ctl/gap".into(), value: Cell::Number(st.gap) },
        Datum { path: "/ctl/pos".into(), value: Cell::Number(st.pos.round()) },
        Datum { path: "/ctl/one".into(), value: Cell::Flag(st.one) },
    ];
    for (k, s) in st.steps.iter().enumerate() {
        let mut put = |key: &str, value: Cell| d.push(Datum { path: format!("/steps/{k}/{key}"), value });
        put("id", Cell::Text(format!("s{k}")));
        let own = if s.title.is_empty() && s.text.is_empty() { "" } else { "* " };
        put("part", Cell::Text(format!("{own}{}. {}", k + 1, s.label)));
    }
    d.extend(help());
    ui::clear_data(PANEL)?;
    ui::set_data(PANEL, &d)?;
    ui::show_panel(PANEL, true)
}

/// The Help tab, one table row per line. SolidCraft scrolls tables but not text, and a row is a
/// single line, so the text is wrapped here to fit a panel at its usual width.
fn help() -> Vec<Datum> {
    let mut d = vec![];
    for (tab, rows) in crate::order::help_rows(include_str!("../help.txt"), HELP_WIDTH).into_iter().enumerate() {
        for (k, (indent, text)) in rows.into_iter().enumerate() {
            d.push(Datum { path: format!("/help{tab}/{k}/id"), value: Cell::Text(format!("h{k}")) });
            d.push(Datum { path: format!("/help{tab}/{k}/t"), value: Cell::Text(text) });
            d.push(Datum { path: format!("/help{tab}/{k}/indent"), value: Cell::Integer(indent) });
        }
    }
    d
}

/// The plain instruction for each step, for the ones the user hasn't put into words.
fn titles(st: &State) -> Res<Vec<String>> {
    clear_live()?;
    let parts = measure(&Design::read()?, st.scope)?;
    let steps = steps_of(st, &parts);
    let to = order::into(&parts, &steps, st.axis);
    Ok((0..steps.len()).map(|k| order::title(&parts, &steps, k, to[k], st.axis)).collect())
}
pub(crate) fn steps_of(st: &State, parts: &[Part]) -> Vec<Step> {
    st.steps.iter().map(|s| Step { parts: s.ids.iter().filter_map(|id| parts.iter().position(|p| p.id == *id)).collect() }).collect()
}
/// What to call the guide until the user says: the component's name, or the design's.
fn file_title(st: &State) -> Res<String> {
    if st.scope != 0 {
        return Ok(st.scope_name.clone());
    }
    let d = Design::read()?;
    Ok(d.comp(0).and_then(|c| c["name"].as_str()).filter(|n| !n.is_empty()).unwrap_or("Assembly").into())
}

/// The panel event's typed value, or the same key given directly by a script.
fn value(p: &Value, key: &str) -> Option<Value> {
    let v = &p["value"];
    v.as_object().and_then(|o| o.values().next().cloned()).or_else(|| p.get(key).filter(|v| !v.is_null()).cloned())
}
fn rows(p: &Value, n: usize) -> Res<Vec<usize>> {
    let mut r: Vec<usize> = p["row"].as_str().unwrap_or("").split(',').filter_map(|s| s.trim().strip_prefix('s')?.parse().ok()).filter(|k| *k < n).collect();
    r.sort_unstable();
    r.dedup();
    if r.is_empty() { fail("Pick a step in the table first.") } else { Ok(r) }
}
fn need(st: Option<State>) -> Res<State> {
    match st {
        Some(s) => Ok(s),
        None => analyse(0, None),
    }
}

impl exports::craft::plugin::entry::Guest for Plugin {
    fn execute(entry: String, params: String) -> Result<String, PluginError> {
        let p: Value = serde_json::from_str(&params).or_else(|e| fail(e))?;
        let old = State::load()?;
        let mut restacked = false;
        let mut st = match entry.as_str() {
            "open" => need(old)?,
            "use-selection" => { let d = Design::read()?; analyse(scope_of_selection(&d)?, old)? }
            "auto-order" => { let scope = old.as_ref().map_or(0, |o| o.scope); analyse(scope, old)? }
            "bodies-to-parts" => {
                clear_live()?;
                let d = Design::read()?;
                let scope = scope_of_selection(&d)?;
                let Some(c) = d.comp(scope).filter(|c| bodies(c) > 1) else { return fail("Pick a component that holds two or more bodies.") };
                run("component.activate", json!({"component": scope}))?;
                run("component.from_bodies", json!({"bodies": c["bodies"]}))?;
                run("component.activate", json!({"component": 0}))?;
                analyse(scope, old)?
            }
            _ => need(old)?,
        };
        match entry.as_str() {
            "open" | "use-selection" | "auto-order" | "bodies-to-parts" => {}
            "set-pos" => st.pos = value(&p, "amount").and_then(|v| v.as_f64()).unwrap_or(st.pos).clamp(0.0, 100.0),
            "together" => st.pos = 0.0,
            "apart" => st.pos = 100.0,
            "less" | "more" => {
                // One by one goes a step at a time; all at once in tenths.
                let by = if st.one { 100.0 / (st.steps.len().max(2) - 1) as f64 } else { 10.0 };
                let k = st.pos / by;
                st.pos = ((if entry == "more" { (k + 1e-6).floor() + 1.0 } else { (k - 1e-6).ceil() - 1.0 }) * by).clamp(0.0, 100.0);
            }
            "set-one" => st.one = value(&p, "one").and_then(|v| v.as_bool()).unwrap_or(!st.one),
            "set-gap" => { st.gap = value(&p, "gap").and_then(|v| v.as_f64()).unwrap_or(st.gap).clamp(0.0, 1000.0); restacked = true }
            "set-axis" => {
                st.axis = match value(&p, "axis").as_ref().and_then(Value::as_str) { Some("X") => 0, Some("Y") => 1, _ => 2 };
                let pos = st.pos;
                st = analyse(st.scope, Some(st))?;
                st.pos = pos;
            }
            "earlier" | "later" => {
                let mut r = rows(&p, st.steps.len())?;
                if entry == "later" { r.reverse() }
                for k in r {
                    let to = if entry == "earlier" { k.checked_sub(1) } else { Some(k + 1).filter(|t| *t < st.steps.len()) };
                    if let Some(t) = to { st.steps.swap(k, t) }
                }
                restacked = true;
            }
            "join" => {
                let r = rows(&p, st.steps.len())?;
                if r.len() < 2 { return fail("Click two or more steps to pick them, then press Join.") }
                for &k in r[1..].iter().rev() { let s = st.steps.remove(k); st.steps[r[0]].ids.extend(s.ids); }
                restacked = true;
            }
            "split" => {
                let k = rows(&p, st.steps.len())?[0];
                let parts = measure(&Design::read()?, st.scope)?;
                let mut by: Vec<(u64, Vec<u64>)> = Vec::new();
                for id in std::mem::take(&mut st.steps[k].ids) {
                    let c = parts.iter().find(|q| q.id == id).map_or(0, |q| q.comp);
                    match by.iter_mut().find(|b| b.0 == c) { Some(b) => b.1.push(id), None => by.push((c, vec![id])) }
                }
                if by.len() < 2 { by = by.into_iter().flat_map(|(c, v)| v.into_iter().map(move |i| (c, vec![i]))).collect() }
                st.steps.splice(k..=k, by.into_iter().map(|b| Rec { ids: b.1, ..Rec::default() }));
                restacked = true;
            }
            "save-view" => {
                let list = run("explode.list", json!({}))?;
                let used: Vec<&str> = list["views"].as_array().into_iter().flatten().filter_map(|v| v["name"].as_str()).collect();
                let base = format!("{} exploded", st.scope_name);
                let name = (1..).map(|n| if n == 1 { base.clone() } else { format!("{base} {n}") }).find(|n| !used.contains(&n.as_str())).unwrap();
                let all = State { one: false, ..st.clone() };
                run("explode.create", json!({"name": name, "moves": moves(&all, 100.0)}))?;
            }
            "words" => {
                let k = rows(&p, st.steps.len())?[0];
                let s = &st.steps[k];
                let (own, text) = (s.title.clone(), s.text.clone());
                let title = if own.is_empty() {
                    let auto = titles(&st)?.swap_remove(k);
                    // Measuring put the design together: take it apart again behind the dialog.
                    show_at(&mut st)?;
                    st.save()?;
                    auto
                } else { own };
                craft::plugin::forms::open("set-words", &json!({"step": k + 1, "title": title, "text": text}).to_string())?;
                return Ok("{}".into());
            }
            "set-words" => {
                let k = p["step"].as_u64().unwrap_or(0) as usize;
                let Some(at) = k.checked_sub(1).filter(|k| *k < st.steps.len()) else { return fail(format!("There is no step {k}.")) };
                let auto = titles(&st)?.swap_remove(at);
                let t = p["title"].as_str().unwrap_or("").trim();
                st.steps[at].title = if t == auto { String::new() } else { t.into() };
                st.steps[at].text = p["text"].as_str().unwrap_or("").trim().into();
            }
            "guide" => {
                craft::plugin::forms::open("make-guide", &json!({"title": if st.title.is_empty() { file_title(&st)? } else { st.title.clone() }, "intro": st.intro}).to_string())?;
                return Ok("{}".into());
            }
            "make-guide" => {
                if let Some(t) = p["title"].as_str() { st.title = t.trim().into() }
                if let Some(t) = p["intro"].as_str() { st.intro = t.trim().into() }
                let heading = if st.title.is_empty() { file_title(&st)? } else { st.title.clone() };
                clear_live()?;
                let d = Design::read()?;
                let parts = measure(&d, st.scope)?;
                stack(&mut st, &parts);
                let (page, missed) = crate::guide::page(&st, &d, &parts, &heading)?;
                let name: String = heading.chars().map(|c| if c.is_alphanumeric() || " ._-".contains(c) { c } else { ' ' }).collect::<String>().split_whitespace().collect::<Vec<_>>().join(" ");
                let file = format!("{} guide.html", if name.is_empty() { "Assembly" } else { &name });
                // Without an approved folder the host stops the run here and says so itself.
                craft::plugin::files::write_file("guides", &file, page.as_bytes())?;
                show_at(&mut st)?;
                st.save()?;
                fill(&st)?;
                return Ok(json!({"file": file, "bytes": page.len(), "steps": st.steps.len(), "parts": parts.len(), "left_out": missed}).to_string());
            }
            e => return fail(format!("no entry `{e}`")),
        }
        if restacked { restack(&mut st)? }
        show_at(&mut st)?;
        st.save()?;
        fill(&st)?;
        let axis = ["X", "Y", "Z"][st.axis];
        Ok(json!({"scope": st.scope_name, "axis": axis, "percent": st.pos, "steps": st.steps.iter().map(|s| json!({"part": s.label, "distance_mm": s.dist})).collect::<Vec<_>>()}).to_string())
    }
}

impl exports::craft::plugin::ui_provider::Guest for Plugin {
    /// The panel in plugin.json: the host refuses a component that describes another one.
    fn describe() -> Declarations {
        let m: Value = serde_json::from_str(include_str!("../plugin.json")).unwrap_or_default();
        let t = |v: &Value| v.as_str().unwrap_or("").to_string();
        let o = |v: &Value| v.as_str().map(String::from);
        let list = |v: &Value| v.as_array().cloned().unwrap_or_default();
        let n = |v: &Value| v.as_u64().unwrap_or(0) as u32;
        let button = |b: &Value| ButtonSpec { label: t(&b["label"]), icon: o(&b["icon"]), entry: t(&b["entry"]) };
        let node = |v: &Value| {
            let (kind, w) = v["widget"].as_object().and_then(|w| w.iter().next()).map(|(k, w)| (k.as_str(), w)).unwrap_or(("text", &Value::Null));
            Node { widget: match kind {
                "group" => Widget::Group(list(w).iter().map(n).collect()),
                "tabs" => Widget::Tabs(list(w).iter().map(|x| ui::Tab { label: t(&x["label"]), child: n(&x["child"]) }).collect()),
                "toolbar" => Widget::Toolbar(list(w).iter().map(button).collect()),
                "button" => Widget::Button(button(w)),
                "form" => Widget::Form(FormSpec { bind: t(&w["bind"]), fields: list(&w["fields"]).iter().map(|f| Field {
                    key: t(&f["key"]), label: t(&f["label"]), choices: list(&f["choices"]).iter().map(t).collect(), on_change: o(&f["on_change"]),
                    kind: match f["kind"].as_str() { Some("length") => FieldKind::Length, Some("toggle") => FieldKind::Toggle, Some("choice") => FieldKind::Choice, _ => FieldKind::Number },
                }).collect() }),
                "table" => Widget::Table(TableSpec { bind: t(&w["bind"]), row_id: t(&w["row_id"]), select: if w["select"] == "none" { SelectionMode::None } else { SelectionMode::Multi }, on_select: o(&w["on_select"]), on_edit: o(&w["on_edit"]),
                    columns: list(&w["columns"]).iter().map(|c| Column { key: t(&c["key"]), label: t(&c["label"]), unit: o(&c["unit"]) }).collect() }),
                _ => Widget::Text(t(w)),
            } }
        };
        let p = &m["runtime"]["ui"]["panels"][0];
        let layout = Layout { root: n(&p["layout"]["root"]), nodes: list(&p["layout"]["nodes"]).iter().map(node).collect() };
        Declarations { ui_version: 1, panels: vec![PanelSpec { id: PANEL.into(), title: t(&p["title"]), zones: vec![DockZone::Right, DockZone::Left], layout }], workspaces: vec![] }
    }
    fn on_event(_: UiEvent) -> Result<(), PluginError> { Ok(()) }
    fn on_enter(_: String) -> Result<(), PluginError> { Ok(()) }
    fn on_exit(_: String) -> Result<(), PluginError> { Ok(()) }
}
export!(Plugin);
