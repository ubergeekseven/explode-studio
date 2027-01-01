//! The SolidCraft side: reads the parts, keeps the steps in the design, fills the panel and shows the view.
wit_bindgen::generate!({ path: "wit", world: "panel-plugin" });

use crate::order::{self, Part, Step, V3};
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

/// One step: its parts' occurrence ids, what they are, and the user's own words for the guide.
#[derive(Clone, Default)]
pub(crate) struct Rec {
    pub ids: Vec<u64>,
    pub label: String,
    /// What the guide says for this step until the user writes a heading.
    plain: String,
    /// Where the automatic layout puts it, along the state's axis.
    dist: f64,
    /// The way the user moved it, in straight legs, instead of the automatic one.
    pub way: Option<Vec<V3>>,
    still: bool,
    /// Exploded by the plugin: it goes `dist` along the state's axis, worked out again as things change.
    /// A step with neither this nor a way has no move: it stays home.
    auto: bool,
    pub title: String,
    pub text: String,
    /// A group: these parts move as one, and come apart on their own in here.
    pub group: Option<Box<State>>,
}

/// What is kept in the design.
#[derive(Clone, Default)]
pub(crate) struct State {
    pub scope: u64,
    pub scope_name: String,
    /// Inside a group: its parts, and the state around it.
    only: Option<Vec<u64>>,
    outer: Option<Box<State>>,
    pub axis: usize,
    gap: f64,
    pos: f64,
    pub one: bool,
    /// Explode goes the other way along the axis.
    flip: bool,
    /// The parts made ready to be dragged. Only these are ever put back: any other move is a change to the design.
    waiting: Vec<u64>,
    /// The newest id in the design when the plugin last ran: what a drag leaves in the history is newer.
    mark: u64,
    /// How far one press of an arrow moves a part.
    by: f64,
    /// First assembled first.
    pub steps: Vec<Rec>,
    /// Where the design has each part, to tell when one was moved by hand.
    home: Vec<(u64, M)>,
    /// The guide's heading and opening words, when the user has written them.
    title: String,
    pub intro: String,
    /// A video shows it coming apart, not being built.
    pub apart: bool,
    /// How many times the player was fed, so each press plays again.
    plays: u64,
    big: usize,
}
impl State {
    fn read(d: &Value) -> Option<State> {
        d["steps"].as_array()?;
        // Before version 3 every part went where the plugin put it, unless the user had turned that off.
        let planned = d["version"].as_u64().unwrap_or(1) < 3 && !d["manual"].as_bool().unwrap_or(false);
        let ids = |v: &Value| v.as_array().map(|a| a.iter().filter_map(Value::as_u64).collect::<Vec<_>>());
        let text = |v: &Value| v.as_str().unwrap_or("").to_string();
        Some(State {
            scope: d["scope"].as_u64().unwrap_or(0),
            scope_name: d["scope_name"].as_str().unwrap_or("Whole design").into(),
            only: ids(&d["only"]),
            outer: State::read(&d["outer"]).map(Box::new),
            axis: (d["axis"].as_u64().unwrap_or(2) as usize).min(2),
            gap: d["gap"].as_f64().unwrap_or(15.0),
            pos: d["pos"].as_f64().unwrap_or(0.0),
            one: d["one"].as_bool().unwrap_or(false),
            flip: d["flip"].as_bool().unwrap_or(false),
            waiting: ids(&d["waiting"]).unwrap_or_default(),
            mark: d["mark"].as_u64().unwrap_or(u64::MAX),
            apart: d["apart"].as_bool().unwrap_or(false),
            plays: d["plays"].as_u64().unwrap_or(0),
            by: d["by"].as_f64().unwrap_or(50.0),
            steps: d["steps"].as_array()?.iter().map(|s| Rec {
                ids: ids(&s["ids"]).unwrap_or_default(),
                label: text(&s["label"]),
                plain: text(&s["plain"]),
                dist: s["dist"].as_f64().unwrap_or(0.0),
                way: s["way"].as_array().map(|w| w.iter().filter_map(v3).collect()),
                still: s["still"].as_bool().unwrap_or(false),
                auto: s["auto"].as_bool().unwrap_or(planned && !s["way"].is_array() && s["still"] != true),
                title: text(&s["title"]),
                text: text(&s["text"]),
                group: State::read(&s["group"]).map(Box::new),
            }).collect(),
            home: d["home"].as_array().into_iter().flatten().filter_map(|h| Some((h[0].as_u64()?, rows_of(&h[1])?))).collect(),
            title: text(&d["title"]),
            intro: text(&d["intro"]),
            big: d["big"].as_u64().unwrap_or(0) as usize,
        })
    }
    fn write(&self) -> Value {
        let steps: Vec<Value> = self.steps.iter().map(|s| json!({"ids": s.ids, "label": s.label, "plain": s.plain, "dist": s.dist, "way": s.way, "still": s.still, "auto": s.auto,
            "title": s.title, "text": s.text, "group": s.group.as_ref().map(|g| g.write())})).collect();
        json!({"version": 3, "scope": self.scope, "scope_name": self.scope_name, "only": self.only, "outer": self.outer.as_ref().map(|o| o.write()),
            "axis": self.axis, "gap": self.gap, "pos": self.pos, "one": self.one, "flip": self.flip, "waiting": self.waiting, "mark": self.mark, "plays": self.plays, "apart": self.apart, "by": self.by, "steps": steps,
            "home": self.home, "big": self.big, "title": self.title, "intro": self.intro})
    }
    fn load() -> Res<Option<State>> {
        Ok(State::read(&run("storage.get", json!({}))?["document"]))
    }
    fn save(&self) -> Res<()> {
        run("storage.set", json!({"document": self.write()}))?;
        Ok(())
    }

    /// The whole way step `k` goes.
    pub fn way(&self, k: usize) -> Vec<V3> {
        let s = &self.steps[k];
        if let (Some(w), false) = (&s.way, s.still) { return w.clone() }
        if !s.auto || s.still || s.dist.abs() < 1e-6 { return vec![] }
        let mut l = [0.0; 3];
        l[self.axis] = s.dist;
        vec![l]
    }
    /// How far each step has gone, as legs, at `pos` percent.
    fn at(&self, pos: f64) -> Vec<Vec<V3>> {
        let ways: Vec<Vec<V3>> = (0..self.steps.len()).map(|k| self.way(k)).collect();
        let moving: Vec<bool> = ways.iter().map(|w| !w.is_empty()).collect();
        ways.iter().zip(order::turns(&moving, pos / 100.0, self.one)).map(|(w, f)| order::travelled(w, f)).collect()
    }
    pub fn all_at_once(&self) -> State { State { one: false, ..self.clone() } }
    /// One press of ◀ or ▶, in percent.
    fn notch(&self) -> f64 {
        if self.one { 100.0 / (0..self.steps.len()).filter(|&k| !self.way(k).is_empty()).count().max(1) as f64 } else { 10.0 }
    }
    /// Shows step `k` all the way out.
    fn reveal(&mut self, k: usize) {
        let after = (k + 1..self.steps.len()).filter(|&j| !self.way(j).is_empty()).count() as f64;
        self.pos = if self.one { ((after + 1.0) * self.notch()).min(100.0) } else { 100.0 };
    }
    /// Parts come out in the order the user first moved them: a part's first move puts its step just
    /// before those that move already. Gives the step's new place.
    fn take_turn(&mut self, k: usize) -> usize {
        if self.steps[k].way.is_some() || self.steps[k].auto { return k }
        let s = self.steps.remove(k);
        let to = self.steps.iter().position(|s| s.way.is_some() || s.auto).unwrap_or(self.steps.len());
        self.steps.insert(to, s);
        to
    }
    /// Every part's offset as shown, the group's place in the whole design included.
    fn offsets(&self, pos: f64) -> Vec<(u64, V3)> {
        let mut out: Vec<(u64, V3)> = self.at(pos).iter().zip(&self.steps).flat_map(|(w, s)| { let t = order::total(w); s.ids.iter().map(move |id| (*id, t)) }).collect();
        for (id, t) in self.outer.iter().flat_map(|o| o.offsets(o.pos)) {
            match out.iter_mut().find(|o| o.0 == id) {
                Some(o) => o.1 = std::array::from_fn(|i| o.1[i] + t[i]),
                None => out.push((id, t)),
            }
        }
        out
    }
    /// Leaves the group, keeping what was done in it.
    fn close(mut self) -> State {
        let Some(mut out) = self.outer.take() else { return self };
        let mine = self.only.clone().unwrap_or_default();
        if let Some(k) = out.steps.iter().position(|s| s.group.is_some() && s.ids.iter().any(|i| mine.contains(i))) {
            self.home.clear();
            out.steps[k].group = Some(Box::new(self));
        }
        *out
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

/// The moves of every part at a position, as explode.create takes them.
fn moves(st: &State, pos: f64) -> Vec<Value> {
    st.offsets(pos).iter().filter(|(_, t)| t.iter().any(|x| x.abs() > 1e-6)).map(|(id, t)| json!({"occurrence": id, "translate": t})).collect()
}
fn show_at(st: &mut State) -> Res<()> {
    clear_live()?;
    // A part deleted since the steps were worked out: measure again, and it drops out.
    let d = Design::read()?;
    if st.steps.iter().any(|s| s.ids.iter().any(|id| d.owner(*id).is_none())) {
        let parts = measure(&d, st)?;
        stack(st, &parts);
    }
    settle(st, &d);
    let known: Vec<Value> = moves(st, st.pos).into_iter().filter(|m| m["occurrence"].as_u64().is_some_and(|id| d.owner(id).is_some())).collect();
    let none = known.is_empty();
    let first = st.steps.first().and_then(|s| s.ids.first()).copied();
    let moves = if none { first.map(|id| vec![json!({"occurrence": id, "translate": [0.0, 0.0, 0.0]})]).unwrap_or_default() } else { known };
    if !moves.is_empty() {
        let v = run("explode.create", json!({"name": LIVE, "moves": moves}))?;
        st.mark = v["view"].as_u64().unwrap_or(u64::MAX);
        if none { run("explode.delete", json!({"view": v["view"]}))?; } else { run("explode.show", json!({"view": LIVE}))?; }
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
    /// The placements leading to a component, outermost first.
    fn path(&self, scope: u64) -> Vec<u64> {
        let (mut out, mut at) = (vec![], scope);
        while at != 0 && out.len() < 32 {
            let Some(o) = self.comp(at).and_then(|c| c["occurrences"].as_array()?.first()) else { break };
            out.insert(0, o["id"].as_u64().unwrap_or(0));
            at = o["parent"].as_u64().unwrap_or(0);
        }
        out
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

/// Every part the state is about, in world coordinates. Each component is measured once; its copies are
/// worked out from their placements, which keeps big assemblies inside the host's call limit.
fn measure(d: &Design, st: &State) -> Res<Vec<Part>> {
    let wanted = |o: &Value| o["parent"].as_u64() == Some(st.scope) && st.only.as_ref().is_none_or(|l| o["id"].as_u64().is_some_and(|i| l.contains(&i)));
    let joints = run("joint.list", json!({}))?;
    // SolidCraft names the joint that seats its own hardware "<part> seat", the part on side b.
    let seats: Vec<u64> = joints["joints"].as_array().into_iter().flatten().filter(|j| j["name"].as_str().is_some_and(|n| n.trim_end_matches(|c: char| c.is_ascii_digit() || c == ' ').ends_with(" seat"))).filter_map(|j| joint_end(&j["b"])).collect();
    let pairs: Vec<(u64, u64)> = joints["joints"].as_array().into_iter().flatten().filter_map(|j| Some((joint_end(&j["a"])?, joint_end(&j["b"])?))).collect();
    let mut out: Vec<Part> = Vec::new();
    for c in &d.comps {
        let placed: Vec<&Value> = c["occurrences"].as_array().into_iter().flatten().filter(|o| wanted(o)).collect();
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

/// Distances again for the state's steps, from the parts as they are now. Parts gone from the
/// design drop out, and new ones go on last.
fn stack(st: &mut State, parts: &[Part]) {
    let keep = |s: &Rec| Step { parts: s.ids.iter().filter_map(|id| parts.iter().position(|p| p.id == *id)).collect() };
    st.steps.retain(|s| !keep(s).parts.is_empty());
    for p in parts {
        if !st.steps.iter().any(|s| s.ids.contains(&p.id)) { st.steps.push(Rec { ids: vec![p.id], ..Rec::default() }) }
    }
    let steps: Vec<Step> = st.steps.iter().map(keep).collect();
    for (rec, s) in st.steps.iter_mut().zip(&steps) {
        rec.ids = s.parts.iter().map(|&i| parts[i].id).collect();
        rec.label = match &rec.group { Some(g) => g.scope_name.clone(), None => order::label(parts, s) };
    }
    st.big = order::largest(parts, &steps);
    // What the user moved is out of the way of the rest. With everything on the move, the largest stays.
    let auto: Vec<bool> = st.steps.iter().map(|s| s.auto && s.way.is_none() && !s.still).collect();
    let mut home: Vec<bool> = st.steps.iter().zip(&auto).map(|(s, a)| !a && (s.way.is_none() || s.still)).collect();
    if !home.contains(&true) && auto.get(st.big) == Some(&true) { home[st.big] = true }
    for (s, d) in st.steps.iter_mut().zip(order::lay_out(parts, &steps, &auto, &home, st.axis, st.gap, st.flip)) { s.dist = d }
    for (k, t) in plain_titles(st, parts).into_iter().enumerate() { st.steps[k].plain = t }
}

/// Where the design has the state's parts now, for those not yet known.
fn settle(st: &mut State, d: &Design) {
    let now: Vec<(u64, M)> = d.children(st.scope).iter().filter_map(|(_, o)| Some((o["id"].as_u64()?, cols_of(&o["transform"])))).collect();
    st.home.retain(|h| now.iter().any(|n| n.0 == h.0));
    for n in now { if !st.home.iter().any(|h| h.0 == n.0) { st.home.push(n) } }
}

/// Parts the user has dragged since: works out the way they went, puts the design's own parts back
/// and keeps the way as their move. Says how many steps were moved.
fn take_hand_moves(st: &mut State) -> Res<usize> {
    let d = Design::read()?;
    let ids = st.waiting.clone();
    let mut gone: Vec<(u64, V3)> = vec![];
    let mut back: Vec<(u64, M)> = vec![];
    let mut waiting: Vec<u64> = vec![];
    for (_, o) in d.children(st.scope) {
        let Some(id) = o["id"].as_u64().filter(|i| ids.contains(i)) else { continue };
        let Some(home) = st.home.iter().find(|h| h.0 == id).map(|h| h.1) else { continue };
        let kept = cols_of(&o["transform"]);
        let mut now = kept;
        // A move not captured yet shows only in the part's own properties.
        let p = run("occurrence.properties", json!({"occurrence": id}))?;
        if let Some(m) = rows_of(&p["placement"]["in_parent"]["matrix"]) { now = m }
        let differ = |a: &M, b: &M| (0..3).any(|r| (0..4).any(|c| (a[r][c] - b[r][c]).abs() > 1e-5));
        if !differ(&now, &home) { continue }
        if differ(&now, &kept) { waiting.push(id) }
        if differ(&kept, &home) { back.push((id, home)) }
        gone.push((id, std::array::from_fn(|i| now[i][3] - home[i][3])));
    }
    if gone.is_empty() { return Ok(0) }
    let shown = st.at(st.pos);
    if !waiting.is_empty() { run("component.revert_position", json!({"occurrences": waiting}))?; }
    if !back.is_empty() {
        // The drag's own history entries go, which takes the parts home.
        let found = run("browser.find", json!({"text": "CapturePosition", "kinds": ["feature"]}))?;
        let new: Vec<u64> = found["found"].as_array().into_iter().flatten().filter_map(|f| f["item"]["id"].as_u64()).filter(|id| *id > st.mark).collect();
        if !new.is_empty() { run("timeline.delete", json!({"features": new}))?; }
        let d = Design::read()?;
        let now: Vec<(u64, M)> = d.children(st.scope).iter().filter_map(|(_, o)| Some((o["id"].as_u64()?, cols_of(&o["transform"])))).collect();
        back.retain(|(id, home)| now.iter().any(|n| n.0 == *id && (0..3).any(|r| (0..4).any(|c| (n.1[r][c] - home[r][c]).abs() > 1e-5))));
    }
    for (id, m) in &back {
        let flat: Vec<f64> = m.iter().flatten().copied().collect();
        run("occurrence.move", json!({"occurrence": id, "to_matrix": flat, "move_grounded": true}))?;
    }
    clear_live()?;
    let d = Design::read()?;
    let parts = measure(&d, st)?;
    // The plugin's moves are in world directions; a placement is in its parent's.
    let turn = frame(&d, st.scope);
    // Out of the way already: shown away from home, or dragged just now.
    let free: Vec<u64> = st.steps.iter().zip(&shown).filter(|(_, w)| !w.is_empty()).flat_map(|(s, _)| s.ids.clone()).chain(gone.iter().map(|g| g.0)).collect();
    // Steps change places as they are moved, so they are gone through by their first part.
    let order: Vec<(u64, Vec<V3>)> = st.steps.iter().zip(shown).map(|(s, w)| (s.ids[0], w)).collect();
    let mut last = None;
    for (key, from) in order {
        let Some(k) = st.steps.iter().position(|s| s.ids.contains(&key)) else { continue };
        let mine: Vec<(u64, V3)> = gone.iter().filter(|g| st.steps[k].ids.contains(&g.0)).copied().collect();
        let Some(&(_, by)) = mine.first() else { continue };
        let mut at = k;
        if mine.len() < st.steps[k].ids.len() && st.steps[k].group.is_none() {
            // Only some of the step's parts were dragged: they become a step of their own, next.
            let out: Vec<u64> = mine.iter().map(|m| m.0).collect();
            st.steps[k].ids.retain(|i| !out.contains(i));
            st.steps.insert(k + 1, Rec { ids: out, ..Rec::default() });
            at = k + 1;
        }
        let by: V3 = std::array::from_fn(|r| (0..3).map(|c| turn[r][c] * by[c]).sum());
        let moved: Vec<usize> = st.steps[at].ids.iter().filter_map(|id| parts.iter().position(|p| p.id == *id)).collect();
        let start = order::total(&from);
        // From home, SolidCraft can say on the exact shapes which directions run into something.
        let walls = if start == [0.0; 3] { blocked(&d, st, &free, at, by) } else { [0.0; 3] };
        let mut way = from;
        for leg in order::way(&parts, &moved, start, by, walls) { order::add_leg(&mut way, leg) }
        let at = st.take_turn(at);
        (st.steps[at].way, st.steps[at].still, st.steps[at].auto) = (Some(way), false, false);
        last = Some(st.steps[at].ids[0]);
    }
    stack(st, &parts);
    if let Some(k) = last.and_then(|id| st.steps.iter().position(|s| s.ids.contains(&id))) { st.reveal(k) }
    Ok(gone.len())
}
/// How much of the way along each axis a step at home can't go before it runs into a part that is
/// at home too. Tried on the part itself, which goes straight back.
fn blocked(d: &Design, st: &State, free: &[u64], k: usize, by: V3) -> V3 {
    let mut out = [0.0; 3];
    if by.iter().filter(|x| x.abs() > 1e-6).count() < 2 || st.steps[k].ids.len() > 1 { return out }
    let id = st.steps[k].ids[0];
    let near: Vec<&str> = d.children(st.scope).iter().filter(|(_, o)| o["id"].as_u64().is_some_and(|i| i != id && !free.contains(&i))).filter_map(|(_, o)| o["name"].as_str()).take(24).collect();
    if near.is_empty() { return out }
    let Some(home) = st.home.iter().find(|h| h.0 == id).map(|h| h.1) else { return out };
    for i in (0..3).filter(|&i| by[i].abs() > 1e-6) {
        let mut leg = [0.0; 3];
        leg[i] = by[i];
        let tried = run("occurrence.move", json!({"occurrence": id, "translate": leg, "space": "world", "move_grounded": true, "until_contact": {"against": near}}));
        if let Ok(r) = &tried {
            let m = cols_of(&r["transform"]);
            let went = (0..3).map(|r| (m[r][3] - home[r][3]).powi(2)).sum::<f64>().sqrt();
            out[i] = (1.0 - went / by[i].abs()).clamp(0.0, 1.0);
        }
        let flat: Vec<f64> = home.iter().flatten().copied().collect();
        if run("occurrence.move", json!({"occurrence": id, "to_matrix": flat, "move_grounded": true})).is_err() { break }
    }
    out
}
/// The component's own placement in the world, from any one of its parts.
pub(crate) fn frame(d: &Design, scope: u64) -> M {
    if scope == 0 { return UNIT }
    d.children(scope).first().and_then(|(_, o)| {
        let p = run("occurrence.properties", json!({"occurrence": o["id"], "descendants": true})).ok()?;
        let m = &p["placement"]["world"]["matrix"];
        let world = rows_of(if m.is_array() { m } else { &p["placement"]["in_parent"]["matrix"] })?;
        Some(mul(&world, &inverse(&cols_of(&o["transform"]))))
    }).unwrap_or(UNIT)
}

/// The steps worked out afresh. Words, groups and the user's own moves stay with the same parts;
/// with `fresh` only the words do.
fn analyse(scope: u64, old: Option<State>, fresh: bool) -> Res<State> {
    clear_live()?;
    let d = Design::read()?;
    let same = old.as_ref().filter(|o| o.scope == scope);
    let only = same.and_then(|o| o.only.clone());
    let c = d.comp(scope);
    let name = match same {
        Some(o) if o.only.is_some() => o.scope_name.clone(),
        _ if scope == 0 => "Whole design".to_string(),
        _ => c.and_then(|c| c["name"].as_str()).unwrap_or("Component").to_string(),
    };
    let mut st = State { scope, scope_name: name.clone(), only, gap: 15.0, by: 50.0, pos: 100.0, one: true, outer: same.and_then(|o| o.outer.clone()),
        title: same.map(|o| o.title.clone()).unwrap_or_default(), intro: same.map(|o| o.intro.clone()).unwrap_or_default(),
        home: same.map(|o| o.home.clone()).unwrap_or_default(), plays: old.as_ref().map_or(0, |o| o.plays), apart: same.is_some_and(|o| o.apart), ..State::default() };
    let parts = measure(&d, &st)?;
    if parts.len() < 2 {
        let n = c.map_or(0, bodies);
        return fail(if n > 1 {
            format!("{name} is one part made of {n} bodies. An exploded view moves parts, so press Bodies to parts on the More tab first (Undo puts them back).")
        } else {
            format!("{name} has nothing to take apart: pick an assembly with two or more parts.")
        });
    }
    st.axis = order::best_axis(&parts);
    if let Some(o) = old.as_ref().filter(|_| !fresh) {
        (st.gap, st.by, st.one, st.flip) = (o.gap, o.by, o.one, o.flip && same.is_some());
        if same.is_some() { st.axis = o.axis }
    }
    settle(&mut st, &d);
    // A group is one step: its parts are sorted as if they were one.
    let groups: Vec<Rec> = same.filter(|_| !fresh).map(|o| o.steps.iter().filter(|s| s.group.is_some()).cloned().collect()).unwrap_or_default();
    st.steps = order::steps(&parts, st.axis).iter().map(|s| Rec { ids: s.parts.iter().map(|&i| parts[i].id).collect(), ..Rec::default() }).collect();
    for g in groups {
        let at = st.steps.iter().rposition(|s| s.ids.iter().any(|i| g.ids.contains(i))).unwrap_or(st.steps.len());
        st.steps.insert(at, g.clone());
        for (k, s) in st.steps.iter_mut().enumerate() { if k != at { s.ids.retain(|i| !g.ids.contains(i)) } }
        st.steps.retain(|s| !s.ids.is_empty());
    }
    for s in st.steps.iter_mut().filter(|s| s.group.is_none()) {
        let set = |ids: &[u64]| { let mut i = ids.to_vec(); i.sort_unstable(); i };
        if let Some(o) = same.and_then(|o| o.steps.iter().find(|o| set(&o.ids) == set(&s.ids))) {
            (s.title, s.text) = (o.title.clone(), o.text.clone());
            if !fresh { (s.way, s.still, s.auto) = (o.way.clone(), o.still, o.auto) }
        }
    }
    stack(&mut st, &parts);
    Ok(st)
}
fn restack(st: &mut State) -> Res<()> {
    clear_live()?;
    let d = Design::read()?;
    let parts = measure(&d, st)?;
    settle(st, &d);
    stack(st, &parts);
    Ok(())
}

/// Characters in a line of the Help tab.
const HELP_WIDTH: usize = 32;
fn fill(st: &State) -> Res<()> { fill_with(st, &[]) }
fn fill_with(st: &State, say: &[&str]) -> Res<()> {
    let mut d = vec![
        Datum { path: "/ctl/axis".into(), value: Cell::Text(format!("{}{}", if st.flip { "-" } else { "" }, ["X", "Y", "Z"][st.axis])) },
        Datum { path: "/ctl/gap".into(), value: Cell::Number(st.gap) },
        Datum { path: "/ctl/pos".into(), value: Cell::Number(st.pos.round()) },
        Datum { path: "/ctl/one".into(), value: Cell::Flag(st.one) },
    ];
    d.push(Datum { path: "/ctl/by".into(), value: Cell::Number(st.by) });
    d.push(Datum { path: "/ctl/hand".into(), value: Cell::Flag(!st.waiting.is_empty()) });
    let moving: Vec<bool> = (0..st.steps.len()).map(|k| !st.way(k).is_empty()).collect();
    let notes: &[&str] = if !st.waiting.is_empty() {
        &["DRAG IT NOW", "> Press Move/Copy (Model tab).", "> Drag the arrows, press Done.", "> Turn Place by hand off."]
    } else if !say.is_empty() {
        say
    } else if !moving.contains(&true) {
        &["Nothing moves yet.", "> Pick parts below or in the model.", "> Then press Explode, or use Move."]
    } else { &[] };
    for (k, t) in notes.iter().enumerate() {
        d.push(Datum { path: format!("/steps/{k}/id"), value: Cell::Text(format!("x{k}")) });
        d.push(Datum { path: format!("/steps/{k}/part"), value: Cell::Text(t.to_string()) });
    }
    // The list is the timeline: what comes off first is at the top, and a mark shows how far it has got.
    let turns = order::turns(&moving, st.pos / 100.0, st.one);
    let next = (0..st.steps.len()).rev().find(|&k| moving[k] && turns[k] < 1.0 - 1e-6);
    let n = st.steps.len();
    for (row, k) in (0..n).rev().enumerate() {
        let (s, at) = (&st.steps[k], row + notes.len());
        let way = st.way(k).iter().flat_map(|l| (0..3).filter(|&i| l[i].abs() > 1e-6).map(|i| format!("{}{:+}", ["X", "Y", "Z"][i], l[i].round())).collect::<Vec<_>>()).collect::<Vec<_>>().join(", ");
        let mark = if !moving[k] { "     " } else if turns[k] >= 1.0 - 1e-6 { "● " } else if Some(k) == next || !st.one { "▶ " } else { "○ " };
        let own = if s.title.is_empty() && s.text.is_empty() { "" } else { "*" };
        let what = if s.group.is_some() { format!("Group: {}", s.label) } else { s.label.clone() };
        let end = if s.still { "  (still)".into() } else if way.is_empty() { String::new() } else { format!("  {way}") };
        // The path matters more than the end of a long name.
        let room = 32usize.saturating_sub(end.chars().count() + own.len() + 3).max(10);
        let what = if !end.is_empty() && what.chars().count() > room { format!("{}…", what.chars().take(room - 1).collect::<String>().trim_end()) } else { what };
        // Named after a part, not a place in the list, so a picked row stays with its step.
        d.push(Datum { path: format!("/steps/{at}/id"), value: Cell::Text(format!("p{}", s.ids.first().copied().unwrap_or(0))) });
        d.push(Datum { path: format!("/steps/{at}/part"), value: Cell::Text(format!("{mark}{}. {own}{what}{end}", row + 1)) });
    }
    d.push(Datum { path: "/play".into(), value: Cell::Number(if moving.contains(&true) { st.pos / 100.0 } else { 0.0 }) });
    d.extend(help());
    ui::clear_data(PANEL)?;
    ui::set_data(PANEL, &d)?;
    ui::show_panel(PANEL, true)
}

/// The panel with a few lines in place of the steps, when there is nothing to take apart yet.
fn say(lines: &[String]) -> Res<()> {
    let mut d = help();
    for (k, l) in lines.iter().enumerate() {
        d.push(Datum { path: format!("/steps/{k}/id"), value: Cell::Text(format!("x{k}")) });
        d.push(Datum { path: format!("/steps/{k}/part"), value: Cell::Text(l.clone()) });
    }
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

/// The plain instruction for each step.
pub(crate) fn plain_titles(st: &State, parts: &[Part]) -> Vec<String> {
    let steps = steps_of(st, parts);
    let to = order::into(parts, &steps, st.axis);
    (0..steps.len()).map(|k| match &st.steps[k].group {
        Some(g) if k == 0 => format!("Start with the {}", g.scope_name),
        Some(g) => format!("Add the {}", g.scope_name),
        None => order::title(parts, &steps, k, to[k], st.axis),
    }).collect()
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
/// The ids of the state's parts highlighted in the model.
fn highlighted(st: &State) -> Res<Vec<u64>> {
    let sel = run("selection.get", json!({"detail": true}))?;
    let known = |id: &u64| st.steps.iter().any(|s| s.ids.contains(id));
    Ok(sel["items"].as_array().into_iter().flatten().filter_map(|it| {
        it["path"].as_array().or_else(|| it["occurrence_path"].as_array())?.iter().filter_map(Value::as_u64).find(known)
    }).collect())
}
/// Highlights parts in the model, as parts: a click there picks a body, which Move/Copy would move
/// inside its part.
fn light(st: &State, ids: &[u64]) -> Res<()> {
    let around = Design::read()?.path(st.scope);
    let items: Vec<Value> = ids.iter().map(|i| { let mut path = around.clone(); path.push(*i); json!({"type": "occurrence", "path": path}) }).collect();
    run("select.set", json!({"items": items}))?;
    Ok(())
}
/// The steps an agent names: each by its name in the list, a part's name, or a part's id. A name
/// that fits nothing is refused with the names that there are, so nothing else moves in its place.
fn named(st: &State, asked: &[Value]) -> Res<Vec<usize>> {
    let d = Design::read()?;
    let part = |id: u64| d.owner(id).and_then(|c| c["name"].as_str()).unwrap_or("").to_lowercase();
    let mut out: Vec<usize> = vec![];
    for a in asked {
        let t = a.as_str().map_or_else(|| a.to_string(), str::to_string).trim().to_lowercase();
        let id = t.parse::<u64>().ok();
        let find = |f: &dyn Fn(&Rec) -> bool| -> Vec<usize> { (0..st.steps.len()).filter(|&k| f(&st.steps[k])).collect() };
        let mut hit = find(&|s| id.is_some_and(|i| s.ids.contains(&i)) || s.label.to_lowercase() == t);
        if hit.is_empty() { hit = find(&|s| s.ids.iter().any(|i| part(*i) == t)) }
        if hit.is_empty() && t.len() > 2 { hit = find(&|s| s.label.to_lowercase().contains(&t) || s.ids.iter().any(|i| part(*i).contains(&t))) }
        if hit.is_empty() { return fail(format!("No part is called {t:?}. There are: {}.", st.steps.iter().rev().map(|s| s.label.as_str()).collect::<Vec<_>>().join("; "))) }
        out.extend(hit);
    }
    out.sort_unstable();
    out.dedup();
    Ok(out)
}
/// What an agent needs to know to work with the steps.
fn describe_steps(st: &State) -> Res<Value> {
    let d = Design::read()?;
    let n = st.steps.len();
    let steps: Vec<Value> = (0..n).rev().map(|k| {
        let s = &st.steps[k];
        let parts: Vec<Value> = s.ids.iter().map(|i| json!({"id": i, "name": d.owner(*i).and_then(|c| c["name"].as_str())})).collect();
        json!({"step": n - k, "name": s.label, "parts": parts, "group": s.group.is_some(), "still": s.still,
            "move": if s.still || st.way(k).is_empty() { "none" } else if s.way.is_some() { "by hand" } else { "exploded" }, "path_mm": st.way(k),
            "heading": if s.title.is_empty() { &s.plain } else { &s.title }, "heading_is_automatic": s.title.is_empty(), "instructions": s.text})
    }).collect();
    Ok(json!({"working_on": st.scope_name, "inside_a_group": st.outer.is_some(), "direction": format!("{}{}", if st.flip { "-" } else { "" }, ["X", "Y", "Z"][st.axis]),
        "spacing_mm": st.gap, "arrow_mm": st.by, "one_at_a_time": st.one, "percent_apart": st.pos, "title": st.title, "introduction": st.intro,
        "video_shows": if st.apart { "taken apart" } else { "built" }, "steps_first_off_first": steps,
        "how_to": "Steps are numbered in the order they come off; building goes the other way. Name parts with `parts` in explode, reset, still, group, join, split, undo-move, earlier, later and the move commands; without it they act on what is picked, or on everything for explode and reset. Write each step's heading and instructions with set-words: the heading is the caption in a video, the instructions are what is said. Then make-guide, or video."}))
}
/// The steps picked: those highlighted in the model, else those in the list.
fn any_picked(st: &State, p: &Value) -> Res<Vec<usize>> {
    if let Some(a) = p["ids"].as_array() {
        let ids: Vec<u64> = a.iter().filter_map(Value::as_u64).collect();
        return Ok((0..st.steps.len()).filter(|&k| st.steps[k].ids.iter().any(|i| ids.contains(i))).collect());
    }
    if let Some(a) = p["parts"].as_array().filter(|a| !a.is_empty()) { return named(st, a) }
    let ids = highlighted(st)?;
    if !ids.is_empty() { return Ok((0..st.steps.len()).filter(|&k| st.steps[k].ids.iter().any(|i| ids.contains(i))).collect()) }
    // A row that is gone, its step joined to another, is not picked any more.
    let rows: Vec<u64> = p["row"].as_str().unwrap_or("").split(',').filter_map(|s| s.trim().strip_prefix('p')?.parse().ok()).collect();
    Ok((0..st.steps.len()).filter(|&k| st.steps[k].ids.first().is_some_and(|i| rows.contains(i))).collect())
}
fn picked(st: &State, p: &Value) -> Res<Vec<usize>> {
    let r = any_picked(st, p)?;
    if r.is_empty() { fail("Pick a part first, in the model or in the list.") } else { Ok(r) }
}
fn need(st: Option<State>) -> Res<State> {
    match st {
        Some(s) => Ok(s),
        None => analyse(0, None, true),
    }
}

impl exports::craft::plugin::entry::Guest for Plugin {
    fn execute(entry: String, params: String) -> Result<String, PluginError> {
        let p: Value = serde_json::from_str(&params).or_else(|e| fail(e))?;
        let mut old = State::load()?;
        if entry == "describe" {
            return match &old {
                Some(o) => Ok(describe_steps(o)?.to_string()),
                None => Ok(json!({"started": false, "how_to": "Call explode-studio.open first: it sorts the design's parts into steps and moves nothing. If it says loose_bodies, call bodies-to-parts."}).to_string()),
            };
        }
        let mut took = false;
        // A part made ready with Place by hand was dragged for the view, not for the design.
        if let Some(o) = &mut old && entry != "pick" {
            if !o.waiting.is_empty() {
                let n = take_hand_moves(o)?;
                took = n > 0;
                if n > 0 { o.save()? }
            } else {
                // Whatever moved since was a change to the design itself: it stays.
                o.home.clear();
            }
        }
        let placed: Vec<u64> = old.as_ref().filter(|_| took).map(|o| o.waiting.clone()).unwrap_or_default();
        if let Some(o) = &mut old && entry != "pick" { o.waiting.clear() }
        let mut restacked = false;
        let fresh = |scope: u64, old: Option<State>| analyse(scope, old, true);
        let mut st = match entry.as_str() {
            "open" if old.is_none() => {
                let d = Design::read()?;
                let n = d.comp(0).map_or(0, bodies);
                if d.children(0).len() < 2 && n > 1 {
                    say(&[format!("This design is {n} loose bodies."), "Only parts can move, so first:".into(), "1. Open the More tab above.".into(), "2. Press Bodies to parts.".into(), "Undo puts the bodies back.".into()])?;
                    return Ok(json!({"loose_bodies": n, "how_to": "Only parts can move. Call bodies-to-parts, which makes each body a part, then describe."}).to_string());
                }
                need(None)?
            }
            "use-selection" => { let d = Design::read()?; analyse(scope_of_selection(&d)?, old.map(State::close), false)? }
            "auto-order" => { let scope = old.as_ref().map_or(0, |o| o.scope); analyse(scope, old, false)? }
            "bodies-to-parts" => {
                clear_live()?;
                let d = Design::read()?;
                let scope = scope_of_selection(&d)?;
                let Some(c) = d.comp(scope).filter(|c| bodies(c) > 1) else { return fail("There are no loose bodies here: every part can move already. For a part that holds several bodies, pick it first.") };
                run("component.activate", json!({"component": scope}))?;
                run("component.from_bodies", json!({"bodies": c["bodies"]}))?;
                run("component.activate", json!({"component": 0}))?;
                fresh(scope, old.map(State::close))?
            }
            _ => need(old)?,
        };
        match entry.as_str() {
            "open" | "use-selection" | "auto-order" | "bodies-to-parts" => {}
            // What is picked, or everything: gone are its moves, and it is home again.
            "reset" => {
                let r = any_picked(&st, &p)?;
                for (k, s) in st.steps.iter_mut().enumerate() {
                    if r.is_empty() || r.contains(&k) { (s.way, s.auto, s.still) = (None, false, false) }
                }
                restacked = true;
                if st.pos > 0.0 { st.pos = 100.0 }
            }
            // What is picked, or everything the user hasn't moved or grounded, goes where the plugin works out.
            "explode" => {
                let r = any_picked(&st, &p)?;
                for (k, s) in st.steps.iter_mut().enumerate() {
                    if r.contains(&k) || (r.is_empty() && s.way.is_none() && !s.still) { (s.way, s.auto, s.still) = (None, true, false) }
                }
                restack(&mut st)?;
                match r.first() { Some(&k) => st.reveal(k), None => st.pos = 100.0 }
            }
            // A row was clicked: the same parts light up in the model, or go out again.
            "pick" => {
                let Some(id) = p["row"].as_str().and_then(|r| r.strip_prefix('p')?.parse::<u64>().ok()) else { return Ok("{}".into()) };
                let Some(s) = st.steps.iter().find(|s| s.ids.contains(&id)) else { return Ok("{}".into()) };
                let mut ids = highlighted(&st)?;
                if s.ids.iter().all(|i| ids.contains(i)) { ids.retain(|i| !s.ids.contains(i)) } else { ids.extend(s.ids.iter().filter(|i| !ids.contains(i)).copied().collect::<Vec<_>>()) }
                light(&st, &ids)?;
                return Ok("{}".into());
            }
            "x-minus" | "x-plus" | "y-minus" | "y-plus" | "z-minus" | "z-plus" => {
                let axis = (entry.as_bytes()[0] - b'x') as usize;
                let mut leg = [0.0; 3];
                let by = p["by"].as_f64().unwrap_or(st.by).abs();
                leg[axis] = if entry.ends_with("plus") { by } else { -by };
                let r = picked(&st, &p)?;
                let ids: Vec<u64> = r.iter().map(|&k| st.steps[k].ids[0]).collect();
                let mut low = usize::MAX;
                for id in ids {
                    let k = st.steps.iter().position(|s| s.ids[0] == id).unwrap_or(0);
                    let mut way = st.way(k);
                    order::add_leg(&mut way, leg);
                    let k = st.take_turn(k);
                    (st.steps[k].way, st.steps[k].still, st.steps[k].auto) = (Some(way), false, false);
                    low = low.min(k);
                }
                st.reveal(low);
                restacked = true;
            }
            "undo-move" => {
                for k in picked(&st, &p)? {
                    st.steps[k].auto = false;
                    if let Some(w) = &mut st.steps[k].way { w.pop(); if w.is_empty() { st.steps[k].way = None } }
                }
                restacked = true;
            }
            "still" => {
                let r = picked(&st, &p)?;
                let on = !r.iter().all(|&k| st.steps[k].still);
                for k in r { (st.steps[k].still, st.steps[k].way, st.steps[k].auto) = (on, None, false) }
                restacked = true;
            }
            "group" => {
                if st.outer.is_some() { return fail("You are inside a group. Press Open / Back first: a group can't hold another group.") }
                let r = picked(&st, &p)?;
                if r.iter().any(|&k| st.steps[k].group.is_some()) { return fail("One of these is a group already. Ungroup it first.") }
                let ids: Vec<u64> = r.iter().flat_map(|&k| st.steps[k].ids.clone()).collect();
                if ids.len() < 2 { return fail("Pick two or more parts to group. In the model, hold Ctrl to pick several.") }
                let n = st.steps.iter().filter(|s| s.group.is_some()).count() + 1;
                let parts = measure(&Design::read()?, &st)?;
                let mut inner = State { scope: st.scope, scope_name: format!("Group {n}"), only: Some(ids.clone()), axis: st.axis, gap: st.gap, by: st.by, pos: 100.0, one: st.one,
                    steps: r.iter().map(|&k| Rec { way: None, still: false, auto: false, ..st.steps[k].clone() }).collect(), ..State::default() };
                let own: Vec<Part> = parts.into_iter().filter(|q| ids.contains(&q.id)).collect();
                stack(&mut inner, &own);
                // It goes where the last of its steps was: everything it sits on is there by then.
                let at = r[r.len() - 1] + 1 - r.len();
                let way = r.iter().find_map(|&k| st.steps[k].way.clone());
                let auto = way.is_none() && r.iter().any(|&k| st.steps[k].auto);
                for &k in r.iter().rev() { st.steps.remove(k); }
                st.steps.insert(at, Rec { ids, way, auto, group: Some(Box::new(inner)), ..Rec::default() });
                restack(&mut st)?;
                show_at(&mut st)?;
                st.save()?;
                fill(&st)?;
                // A script has no dialogs; its group keeps the plain name until it gives one.
                if p["panel"].is_string() { craft::plugin::forms::open("set-words", &json!({"step": st.steps.len() - at, "title": st.steps[at].plain, "text": "", "name": format!("Group {n}")}).to_string())? }
                return Ok(json!({"group": n, "step": st.steps.len() - at}).to_string());
            }
            "open-group" => {
                if st.outer.is_some() {
                    st = st.close();
                } else {
                    let r = picked(&st, &p)?;
                    let Some(&k) = r.iter().find(|&&k| st.steps[k].group.is_some()) else { return fail("Pick a group first.") };
                    let mut inner = *st.steps[k].group.clone().unwrap();
                    st.reveal(k);
                    (inner.home, inner.pos, inner.outer) = (st.home.clone(), 100.0, Some(Box::new(st)));
                    st = inner;
                }
                restacked = true;
            }
            "together" => st.pos = 0.0,
            "apart" => st.pos = 100.0,
            "less" | "more" => {
                // One by one goes a step at a time; all at once in tenths.
                let by = st.notch();
                let k = st.pos / by;
                st.pos = ((if entry == "more" { (k + 1e-6).floor() + 1.0 } else { (k - 1e-6).ceil() - 1.0 }) * by).clamp(0.0, 100.0);
            }
            // Every setting in the panel's forms. The panel says which by its path; a script names it.
            "set" => {
                let from = p["path"].as_str().and_then(|q| q.strip_prefix("/ctl/")).map(String::from);
                let named = || ["pos", "one", "gap", "axis", "by", "hand"].iter().find(|k| !p[**k].is_null()).map(|k| k.to_string());
                let Some(key) = from.or_else(named) else { return fail("Say what to set: pos, one, gap, axis, by or hand.") };
                let v = value(&p, &key).unwrap_or(Value::Null);
                match key.as_str() {
                    "pos" => st.pos = v.as_f64().unwrap_or(st.pos).clamp(0.0, 100.0),
                    "one" => st.one = v.as_bool().unwrap_or(!st.one),
                    "gap" => { st.gap = v.as_f64().unwrap_or(st.gap).clamp(0.0, 1000.0); restacked = true }
                    "by" => st.by = v.as_f64().unwrap_or(st.by).abs().clamp(0.1, 10000.0),
                    // On: gets the picked part ready to be dragged. Off: done above, before anything else.
                    "hand" => if v.as_bool() == Some(true) {
                        let ids: Vec<u64> = any_picked(&st, &p)?.iter().flat_map(|&k| st.steps[k].ids.clone()).collect();
                        if ids.is_empty() { return fail("Pick the part to drag first, in the model or in the list. Then turn Place by hand on.") }
                        st.waiting = ids.clone();
                        show_at(&mut st)?;
                        light(&st, &ids)?;
                        st.save()?;
                        fill(&st)?;
                        return Ok(json!({"ready": ids}).to_string());
                    },
                    _ => {
                        let t = v.as_str().unwrap_or("Z");
                        let axis = if t.ends_with('X') { 0 } else if t.ends_with('Y') { 1 } else { 2 };
                        st.flip = t.starts_with('-');
                        // The build order depends on the axis, until the user has moved parts in an order of their own.
                        if axis != st.axis && st.steps.iter().all(|s| s.way.is_none()) {
                            st.axis = axis;
                            st = analyse(st.scope, Some(st), false)?;
                        }
                        (st.axis, restacked, st.pos) = (axis, true, 100.0);
                    }
                }
            }
            "earlier" | "later" => {
                let mut r = picked(&st, &p)?;
                if entry == "earlier" { r.reverse() }
                for k in r {
                    // The list shows what comes off first at the top, which is what is put on last.
                    let to = if entry == "later" { k.checked_sub(1) } else { Some(k + 1).filter(|t| *t < st.steps.len()) };
                    if let Some(t) = to { st.steps.swap(k, t) }
                }
                restacked = true;
            }
            "join" => {
                let r = picked(&st, &p)?;
                if r.len() < 2 { return fail("Click two or more steps to pick them, then press Join.") }
                if r.iter().any(|&k| st.steps[k].group.is_some()) { return fail("A group can't be joined. Ungroup it first.") }
                for &k in r[1..].iter().rev() { let s = st.steps.remove(k); st.steps[r[0]].ids.extend(s.ids); }
                restacked = true;
            }
            "split" => {
                let k = picked(&st, &p)?[0];
if let Some(g) = st.steps[k].group.take() {
                    // A group's steps come apart where it stood, going its way when it had one.
                    let was = st.steps.remove(k);
                    let (way, auto) = (was.way, was.auto);
                    st.steps.splice(k..k, g.steps.into_iter().map(|s| Rec { way: way.clone(), auto, still: false, ..s }));
                    restack(&mut st)?;
                    show_at(&mut st)?;
                    st.save()?;
                    fill(&st)?;
                    return Ok("{}".into());
                }
                let parts = measure(&Design::read()?, &st)?;
                let (way, auto) = (st.steps[k].way.clone(), st.steps[k].auto);
                let mut by: Vec<(u64, Vec<u64>)> = Vec::new();
                for id in std::mem::take(&mut st.steps[k].ids) {
                    let c = parts.iter().find(|q| q.id == id).map_or(0, |q| q.comp);
                    match by.iter_mut().find(|b| b.0 == c) { Some(b) => b.1.push(id), None => by.push((c, vec![id])) }
                }
                if by.len() < 2 { by = by.into_iter().flat_map(|(c, v)| v.into_iter().map(move |i| (c, vec![i]))).collect() }
                st.steps.splice(k..=k, by.into_iter().map(|b| Rec { ids: b.1, way: way.clone(), auto, ..Rec::default() }));
                restacked = true;
            }
            "save-view" => {
                let list = run("explode.list", json!({}))?;
                let used: Vec<&str> = list["views"].as_array().into_iter().flatten().filter_map(|v| v["name"].as_str()).collect();
                let base = format!("{} exploded", st.scope_name);
                let name = (1..).map(|n| if n == 1 { base.clone() } else { format!("{base} {n}") }).find(|n| !used.contains(&n.as_str())).unwrap();
                let all = st.all_at_once();
                let m = moves(&all, 100.0);
                if m.is_empty() { return fail("Nothing is moved yet, so there is no exploded view to save.") }
                run("explode.create", json!({"name": name, "moves": m}))?;
            }
            // Pressed in the panel: the dialog, filled in.
            "set-words" if p["panel"].is_string() => {
                let k = picked(&st, &p)?[0];
                let s = &st.steps[k];
                craft::plugin::forms::open("set-words", &json!({"step": st.steps.len() - k, "title": if s.title.is_empty() { &s.plain } else { &s.title }, "text": s.text,
                    "name": s.group.as_ref().map_or("", |g| g.scope_name.as_str())}).to_string())?;
                return Ok("{}".into());
            }
            "set-words" => {
                let k = match p["step"].as_u64() { Some(k) => k as usize, None => st.steps.len() - picked(&st, &p)?[0] };
                let Some(at) = st.steps.len().checked_sub(k).filter(|at| *at < st.steps.len()) else { return fail(format!("There is no step {k}.")) };
                let auto = st.steps[at].plain.clone();
                if let (Some(g), Some(n)) = (&mut st.steps[at].group, p["name"].as_str().map(str::trim).filter(|n| !n.is_empty())) { g.scope_name = n.into(); restacked = true }
                // What isn't given stays as it was.
                if let Some(t) = p["title"].as_str().map(str::trim) { st.steps[at].title = if t == auto { String::new() } else { t.into() } }
                if let Some(t) = p["text"].as_str() { st.steps[at].text = t.trim().into() }
            }
            "make-guide" | "video" if p["panel"].is_string() => {
                let top = st.clone().close();
                let mut f = json!({"title": if top.title.is_empty() { file_title(&top)? } else { top.title.clone() }, "intro": top.intro});
                if entry == "video" { f["shows"] = json!(if top.apart { "taken apart" } else { "built" }) }
                craft::plugin::forms::open(&entry, &f.to_string())?;
                return Ok("{}".into());
            }
            // The moves as they are, in a page that is already open beside SolidCraft, or will be.
            "play" => {
                let mut top = st.clone().close();
                if !(0..top.steps.len()).any(|k| !top.way(k).is_empty()) { return fail("Nothing moves yet, so there is nothing to play. Use Explode or Move first.") }
                clear_live()?;
                let d = Design::read()?;
                let parts = measure(&d, &top)?;
                stack(&mut top, &parts);
                // A different number each time, in any design.
                let stamp = (st.plays + 1) * 1000 + (st.mark ^ parts.len() as u64) % 1000;
                let heading = file_title(&top)?;
                let (page, steps, _) = crate::guide::page(&top, &d, &parts, &heading, Some(stamp), None)?;
                craft::plugin::files::write_file("guides", "Explode Studio player.html", page.as_bytes())?;
                craft::plugin::files::write_file("guides", "Explode Studio player.js", format!("explodePlayer({stamp})").as_bytes())?;
                let first = st.plays == 0;
                st.plays += 1;
                show_at(&mut st)?;
                st.save()?;
                fill_with(&st, if first { &["PLAYING IN YOUR BROWSER", "> First time: open the file", "   Explode Studio player.html", "   in your guides folder.", "> Leave it open. It plays again", "   each time you press this."] } else { &[] })?;
                return Ok(json!({"file": "Explode Studio player.html", "steps": steps}).to_string());
            }
            "make-guide" | "video" => {
                // The guide is always of the whole design, its groups included.
                let mut top = st.clone().close();
                if let Some(t) = p["title"].as_str() { top.title = t.trim().into() }
                if let Some(t) = p["intro"].as_str() { top.intro = t.trim().into() }
                if let Some(t) = p["shows"].as_str() { top.apart = t.contains("apart") }
                if entry == "video" && top.apart && !(0..top.steps.len()).any(|k| !top.way(k).is_empty()) { return fail("Nothing comes apart yet: use Explode or Move first, or make a video of it being built.") }
                let heading = if top.title.is_empty() { file_title(&top)? } else { top.title.clone() };
                clear_live()?;
                let d = Design::read()?;
                let parts = measure(&d, &top)?;
                stack(&mut top, &parts);
                let (page, steps, missed) = crate::guide::page(&top, &d, &parts, &heading, None, (entry == "video").then_some(if top.apart { "apart" } else { "build" }))?;
                let name: String = heading.chars().map(|c| if c.is_alphanumeric() || " ._-".contains(c) { c } else { ' ' }).collect::<String>().split_whitespace().collect::<Vec<_>>().join(" ");
                let file = format!("{} {}.html", if name.is_empty() { "Assembly" } else { &name }, if entry == "video" { "video" } else { "guide" });
                // Without an approved folder the host stops the run here and says so itself.
                craft::plugin::files::write_file("guides", &file, page.as_bytes())?;
                if let Some(o) = &mut st.outer { (o.title, o.intro, o.apart) = (top.title, top.intro, top.apart) } else { st = top }
                show_at(&mut st)?;
                st.save()?;
                let video = ["READY FOR HELP VIDEO STUDIO", "> Open Help Video Studio and press", "   From a 3D guide…", "> Choose the file ending in", "   video.html, in your guides folder."];
                fill_with(&st, if entry == "video" { &video } else { &[] })?;
                return Ok(json!({"file": file, "bytes": page.len(), "steps": steps, "parts": parts.len(), "left_out": missed}).to_string());
            }
            e => return fail(format!("no entry `{e}`")),
        }
        if restacked { restack(&mut st)? }
        show_at(&mut st)?;
        // Move/Copy lets go of the part: pick it again, so Undo move and the arrows carry on with it.
        if !placed.is_empty() { light(&st, &placed)?; }
        st.save()?;
        fill(&st)?;
        let axis = ["X", "Y", "Z"][st.axis];
        Ok(json!({"scope": st.scope_name, "axis": axis, "percent": st.pos, "in_group": st.outer.is_some(), "shown": moves(&st, st.pos), "steps": st.steps.iter().enumerate().map(|(k, s)| json!({"part": s.label, "ids": s.ids, "way": st.way(k), "auto": s.auto, "still": s.still, "group": s.group.is_some()})).collect::<Vec<_>>()}).to_string())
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
                "progress" => Widget::Progress(t(w)),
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
