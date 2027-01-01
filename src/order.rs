//! Works out an assembly order and how far each part moves. No SolidCraft calls here, so it can be tested alone.

/// A placed part. `hw` is for standard hardware: where it seats, and the way its head (or outer face) points.
#[derive(Clone, Debug)]
pub struct Part {
    pub id: u64,
    pub comp: u64,
    pub name: String,
    pub lo: [f64; 3],
    pub hi: [f64; 3],
    pub com: [f64; 3],
    pub vol: f64,
    pub hw: Option<([f64; 3], [f64; 3])>,
    /// The part a joint seats it on, when there is one.
    pub host: Option<u64>,
}

/// A step: parts that move together.
#[derive(Clone, Debug, PartialEq)]
pub struct Step {
    pub parts: Vec<usize>,
}

fn cross_overlap(a: &Part, b: &Part, ax: usize) -> f64 {
    let mut area = 1.0;
    let mut smaller = [1.0, 1.0];
    for i in (0..3).filter(|i| *i != ax) {
        area *= (a.hi[i].min(b.hi[i]) - a.lo[i].max(b.lo[i])).max(0.0);
        smaller[0] *= a.hi[i] - a.lo[i];
        smaller[1] *= b.hi[i] - b.lo[i];
    }
    area / smaller[0].min(smaller[1]).max(1e-9)
}

/// Parts that only brush past each other (gear teeth in mesh) don't block each other.
const BRUSH: f64 = 0.15;

fn vol_box(p: &Part) -> f64 {
    (0..3).map(|i| p.hi[i] - p.lo[i]).product()
}

/// The part `h` goes into, and the way it comes out (+1 or -1 along the axis). Hardware follows the joint
/// that seats it, or the smallest part whose box holds the point under its seat. A small part sunk flush
/// in a face of a bigger one (a heat-set insert) comes out of that face.
fn seat(parts: &[Part], h: usize, ax: usize) -> Option<(usize, f64)> {
    let p = &parts[h];
    if let Some((seat, dir)) = p.hw {
        if dir[ax].abs() <= 0.7 {
            return None;
        }
        let under: Vec<f64> = (0..3).map(|i| seat[i] - 0.2 * dir[i]).collect();
        let on = p.host.and_then(|id| parts.iter().position(|q| q.id == id)).filter(|&i| i != h).or_else(|| {
            (0..parts.len())
                .filter(|&i| parts[i].hw.is_none() && (0..3).all(|k| under[k] >= parts[i].lo[k] - 0.01 && under[k] <= parts[i].hi[k] + 0.01))
                .min_by(|&a, &b| vol_box(&parts[a]).total_cmp(&vol_box(&parts[b])))
        })?;
        return Some((on, dir[ax].signum()));
    }
    (0..parts.len())
        .filter(|&i| i != h && parts[i].hw.is_none() && p.vol < 0.05 * parts[i].vol)
        .filter(|&i| (0..3).all(|k| p.lo[k] >= parts[i].lo[k] - 0.01 && p.hi[k] <= parts[i].hi[k] + 0.01))
        .filter_map(|i| {
            let q = &parts[i];
            if (p.hi[ax] - q.hi[ax]).abs() < 0.05 { Some((i, 1.0)) } else if (p.lo[ax] - q.lo[ax]).abs() < 0.05 { Some((i, -1.0)) } else { None }
        })
        .min_by(|a, b| vol_box(&parts[a.0]).total_cmp(&vol_box(&parts[b.0])))
}

/// Steps from the low end of the axis to the high end.
pub fn steps(parts: &[Part], ax: usize) -> Vec<Step> {
    let seats: Vec<Option<(usize, f64)>> = (0..parts.len()).map(|i| seat(parts, i, ax)).collect();
    // A chain (a nut on a bolt on a plate) ends at the part that isn't seated on anything.
    let root = |i: usize| {
        let mut at = i;
        for _ in 0..parts.len() {
            match seats[at] { Some((h, _)) => at = h, None => return Some(at) }
        }
        None
    };
    let along = |i: usize| seats[i].filter(|_| root(i).is_some());
    let level = |i: usize| parts[i].hw.map_or(if seats[i].is_some_and(|s| s.1 > 0.0) { parts[i].hi[ax] } else { parts[i].lo[ax] }, |h| h.0[ax]);
    let mut main: Vec<usize> = (0..parts.len()).filter(|&i| along(i).is_none()).collect();
    main.sort_by(|&a, &b| parts[a].com[ax].total_cmp(&parts[b].com[ax]));
    // Copies of one component at the same height are one step; so are parts in mesh side by side.
    let mut hosts: Vec<Vec<usize>> = Vec::new();
    for i in main {
        let p = &parts[i];
        let same = hosts.iter().position(|g| {
            g.iter().any(|&j| {
                let q = &parts[j];
                let o = cross_overlap(p, q, ax);
                let shared = p.hi[ax].min(q.hi[ax]) - p.lo[ax].max(q.lo[ax]);
                let short = (p.hi[ax] - p.lo[ax]).min(q.hi[ax] - q.lo[ax]);
                (p.comp == q.comp && (p.com[ax] - q.com[ax]).abs() < 0.5) || (o > 0.0 && o < BRUSH && shared > 0.5 * short)
            })
        });
        match same {
            Some(k) => hosts[k].push(i),
            None => hosts.push(vec![i]),
        }
    }
    let mut out = Vec::new();
    for g in &hosts {
        let mut mine: Vec<usize> = (0..parts.len()).filter(|&i| along(i).is_some() && root(i).is_some_and(|h| g.contains(&h))).collect();
        mine.sort_by(|&a, &b| level(a).total_cmp(&level(b)));
        let group = |up: bool| {
            let mut r: Vec<Step> = Vec::new();
            for &i in mine.iter().filter(|&&i| seats[i].is_some_and(|s| s.1 > 0.0) == up) {
                match r.iter_mut().find(|s| parts[s.parts[0]].comp == parts[i].comp) {
                    Some(s) => s.parts.push(i),
                    None => r.push(Step { parts: vec![i] }),
                }
            }
            r
        };
        out.extend(group(false));
        out.push(Step { parts: g.clone() });
        out.extend(group(true));
    }
    out
}

/// How far each step moves along the axis so that nothing in line with it is overlapped, `gap` apart.
pub fn distances(parts: &[Part], steps: &[Step], ax: usize, gap: f64) -> Vec<f64> {
    let mut off: Vec<f64> = Vec::new();
    for (k, s) in steps.iter().enumerate() {
        let mut d = off.last().copied().unwrap_or(0.0);
        for (j, before) in steps[..k].iter().enumerate() {
            for &a in &before.parts {
                for &b in &s.parts {
                    if cross_overlap(&parts[a], &parts[b], ax) >= BRUSH {
                        d = d.max(parts[a].hi[ax] + off[j] + gap - parts[b].lo[ax]);
                    }
                }
            }
        }
        off.push(d);
    }
    off
}

/// The step that holds the largest part: it stays still when everything moves at once.
pub fn largest(parts: &[Part], steps: &[Step]) -> usize {
    let v = |k: usize| steps[k].parts.iter().map(|&i| parts[i].vol).fold(0.0, f64::max);
    (0..steps.len()).max_by(|&a, &b| v(a).total_cmp(&v(b))).unwrap_or(0)
}

/// Where each step is at `amount` (0 together … 1 apart). All at once keeps step `big` still;
/// one by one keeps the first step still and takes the last step off first.
pub fn spread(off: &[f64], big: usize, amount: f64, one_by_one: bool) -> Vec<f64> {
    let n = off.len();
    if n == 0 {
        return vec![];
    }
    if one_by_one {
        let moving = (n - 1).max(1) as f64;
        return (0..n).map(|k| (off[k] - off[0]) * (amount * moving - (n - 1 - k) as f64).clamp(0.0, 1.0)).collect();
    }
    off.iter().map(|o| (o - off[big.min(n - 1)]) * amount).collect()
}

/// The axis most hardware points along, else the one the parts' centres spread along most.
pub fn best_axis(parts: &[Part]) -> usize {
    let mut score = [0.0f64; 3];
    for p in parts {
        if let Some((_, d)) = p.hw {
            (0..3).for_each(|i| score[i] += if d[i].abs() > 0.7 { 1.0 } else { 0.0 });
        }
    }
    if score.iter().all(|s| *s == 0.0) {
        for (i, s) in score.iter_mut().enumerate() {
            let c = parts.iter().map(|p| p.com[i]);
            *s = c.clone().fold(f64::MIN, f64::max) - c.fold(f64::MAX, f64::min);
        }
    }
    (0..3).max_by(|&a, &b| score[a].total_cmp(&score[b])).unwrap_or(2)
}

/// Hardware, or a small part sunk into another: what a guide colours as fittings.
pub fn fitted(parts: &[Part], id: u64, ax: usize) -> bool {
    parts.iter().position(|p| p.id == id).is_some_and(|i| parts[i].hw.is_some() || seat(parts, i, ax).is_some())
}

/// For a guide: the step a step is fitted into from behind, when that one goes on later (a nut pressed into
/// the back of a plate, a bearing into the inside of a cover). On the bench these are done first, apart.
pub fn into(parts: &[Part], steps: &[Step], ax: usize) -> Vec<Option<usize>> {
    let of = |i: usize| steps.iter().position(|s| s.parts.contains(&i));
    steps.iter().enumerate().map(|(k, s)| {
        let mut all = s.parts.iter().map(|&i| seat(parts, i, ax).filter(|h| h.1 < 0.0).and_then(|h| of(h.0)).filter(|h| *h > k));
        let first = all.next()??;
        all.all(|x| x == Some(first)).then_some(first)
    }).collect()
}

pub fn label(parts: &[Part], s: &Step) -> String {
    let mut n: Vec<(u64, &str, usize)> = Vec::new();
    for &i in &s.parts {
        match n.iter_mut().find(|x| x.0 == parts[i].comp) {
            Some(x) => x.2 += 1,
            None => n.push((parts[i].comp, &parts[i].name, 1)),
        }
    }
    n.iter().map(|(_, n, k)| if *k > 1 { format!("{k} × {n}") } else { n.to_string() }).collect::<Vec<_>>().join(" + ")
}

/// A plain instruction for step `k`, used until the user writes one.
pub fn title(parts: &[Part], steps: &[Step], k: usize, into: Option<usize>, ax: usize) -> String {
    let s = &steps[k];
    let name = label(parts, s);
    let the = if s.parts.len() == 1 { "the " } else { "" };
    let on = s.parts.first().and_then(|&i| seat(parts, i, ax)).map(|h| parts[h.0].name.as_str());
    match (into, on) {
        (Some(_), Some(h)) => format!("Fit {the}{name} into the {h}, from behind"),
        _ if k == 0 => format!("Start with {the}{name}"),
        (None, Some(h)) => format!("Fit {the}{name} into the {h}"),
        _ => format!("Add {the}{name}"),
    }
}

/// The help text as the lines of each tab, each with its indent. A tab starts with `## `. Its
/// topics are a name, then sentences, with an empty line between topics. Sentences wrap at `width`.
pub fn help_rows(source: &str, width: usize) -> Vec<Vec<(i64, String)>> {
    let mut tabs: Vec<Vec<(i64, String)>> = vec![];
    let mut name = true;
    for line in source.lines().map(str::trim) {
        if line.starts_with("## ") {
            tabs.push(vec![]);
            name = true;
            continue;
        }
        let Some(rows) = tabs.last_mut() else { continue };
        if line.is_empty() {
            name = true;
            continue;
        }
        if std::mem::take(&mut name) {
            rows.push((0, line.to_string()));
            continue;
        }
        let mut row = String::new();
        for word in line.split_whitespace() {
            if !row.is_empty() && row.chars().count() + 1 + word.chars().count() > width {
                rows.push((1, std::mem::take(&mut row)));
            }
            if !row.is_empty() { row.push(' '); }
            row.push_str(word);
        }
        rows.push((1, row));
    }
    tabs
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::Value;

    fn pump() -> Vec<Part> {
        let v: Value = serde_json::from_str(include_str!("../tests/pump.json")).unwrap();
        let t = |x: &Value| [x[0].as_f64().unwrap(), x[1].as_f64().unwrap(), x[2].as_f64().unwrap()];
        v.as_array().unwrap().iter().map(|p| Part {
            id: p["id"].as_u64().unwrap(), comp: p["comp"].as_u64().unwrap(), name: p["name"].as_str().unwrap().into(),
            lo: t(&p["lo"]), hi: t(&p["hi"]), com: t(&p["com"]), vol: p["vol"].as_f64().unwrap(),
            host: p["host"].as_u64(), hw: p["hw"].is_array().then(|| (t(&p["hw"][0]), t(&p["hw"][1]))),
        }).collect()
    }
    fn names(p: &[Part], s: &[Step]) -> Vec<String> {
        s.iter().map(|s| { let mut n: Vec<&str> = s.parts.iter().map(|&i| p[i].name.as_str()).collect(); n.dedup(); format!("{} x{}", n.join(" + "), s.parts.len()) }).collect()
    }

    #[test]
    fn help_fits_the_panel_and_loses_no_words() {
        let source = include_str!("../help.txt");
        let tabs = super::help_rows(source, 32);
        assert_eq!(tabs.len(), 4);
        assert!(tabs.iter().flatten().all(|(_, t)| t.chars().count() <= 32), "a line is too long");
        let words = |t: &str| t.split_whitespace().map(String::from).collect::<Vec<_>>();
        let text: String = source.lines().filter(|l| !l.starts_with("## ")).map(|l| format!("{l}\n")).collect();
        assert_eq!(tabs.iter().flatten().flat_map(|(_, t)| words(t)).collect::<Vec<_>>(), words(&text));
    }
    #[test]
    fn pump_order() {
        let p = pump();
        assert_eq!(best_axis(&p), 2);
        let s = steps(&p, 2);
        let off = distances(&p, &s, 2, 15.0);
        for (n, o) in names(&p, &s).iter().zip(&off) { println!("{o:8.1}  {n}"); }
        assert_eq!(s.iter().map(|s| s.parts.len()).sum::<usize>(), p.len());
        let pos = |n: &str| names(&p, &s).iter().position(|x| x.starts_with(n)).unwrap_or_else(|| panic!("{n}"));
        let order = ["Motor shell", "M3 heat-set inserts, motor", "NEMA", "Rear plate", "M5x70", "Gearbox body", "M3x40", "Pump housing", "M3x10", "M3 nut, rotor", "Rotor base", "Roller", "608 bearing, roller", "Rotor cap", "M3x18", "608 bearing, front", "Pump cover", "M3x8 socket screw, cover", "M5 locknut"];
        assert!(names(&p, &s).iter().any(|n| n.starts_with("Pinion + Drive gear") || n.starts_with("Drive gear + Pinion")), "the gears move together");
        for w in order.windows(2) { assert!(pos(w[0]) < pos(w[1]), "{} before {}", w[0], w[1]); }
    }

    /// Fully apart, nothing in line overlaps.
    #[test]
    fn nothing_overlaps_apart() {
        let p = pump();
        let s = steps(&p, 2);
        let o = spread(&distances(&p, &s, 2, 10.0), largest(&p, &s), 1.0, false);
        for a in 0..s.len() { for b in 0..a { for &i in &s[a].parts { for &j in &s[b].parts {
            if cross_overlap(&p[i], &p[j], 2) >= BRUSH { assert!(p[i].lo[2] + o[a] >= p[j].hi[2] + o[b] + 9.99, "{} / {}", p[i].name, p[j].name); }
        }}}}
    }

    #[test]
    fn together_is_zero_and_one_by_one_takes_the_last_off_first() {
        let p = pump();
        let s = steps(&p, 2);
        let d = distances(&p, &s, 2, 10.0);
        for m in [false, true] { assert!(spread(&d, largest(&p, &s), 0.0, m).iter().all(|x| x.abs() < 1e-9)); }
        let n = s.len();
        let o = spread(&d, 0, 1.0 / (n - 1) as f64, true);
        assert!(o[n - 1] > 1.0 && o[..n - 1].iter().all(|x| x.abs() < 1e-9));
    }

    #[test]
    fn guide_steps() {
        let p = pump();
        let s = steps(&p, 2);
        let to = into(&p, &s, 2);
        let t: Vec<String> = (0..s.len()).map(|k| title(&p, &s, k, to[k], 2)).collect();
        assert!(t.iter().any(|t| t == "Fit the 608 bearing, front into the Pump cover, from behind"), "{t:#?}");
        assert!(t.iter().any(|t| t == "Fit 4 × M3x10 socket screw into the Pump housing"), "{t:#?}");
        assert_eq!(t[0], "Start with the Motor shell");
        if let Ok(f) = std::env::var("STEPS_OUT") {
            let d = distances(&p, &s, 2, 15.0);
            let j: Vec<Value> = (0..s.len()).map(|k| serde_json::json!({"title": t[k], "ids": s[k].parts.iter().map(|&i| p[i].id).collect::<Vec<_>>(), "dist": d[k], "into": to[k]})).collect();
            std::fs::write(f, serde_json::json!({"big": largest(&p, &s), "steps": j}).to_string()).unwrap();
        }
    }
}
