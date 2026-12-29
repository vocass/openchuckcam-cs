//! kapsy: ze souboru značek (zakreslovací aplikace) udělá G-kód kapes pro Makera Z1.
//! Použití: kapsy soubor_znacky.json [vystup.nc]
use brep_cam::planar::machining::{PlanarInput, PlanarRegion};
use brep_cam::planar::{Loop, Region};
use brep_cam::dispatch::{generate_with_context, GenerateContext, GenerateInput};
use brep_cam::*;
use serde::Deserialize;
use std::collections::HashMap;

#[derive(Deserialize)]
struct Job { model: String, items: Vec<Item>, mesh: Option<Mesh> }
#[derive(Deserialize)]
struct Item { kind: String, face: Option<usize>, #[serde(default)] note: String, min: Option<P3>, max: Option<P3>, x0: Option<f64>, x1: Option<f64>, diameter: Option<f64>,
    /// Kapsa bez plochy dna: kruh [x, y, r] v souřadnicích obrábění a směr čela v modelu.
    circle: Option<[f64; 3]>, normal: Option<P3>,
    /// Ručně zadaný začátek a konec v mm pod nulou (nepovinné).
    top: Option<f64>, depth: Option<f64> }
#[derive(Deserialize)]
struct Mesh { positions: Vec<f64>, faces: Vec<usize> }
#[derive(Deserialize, serde::Serialize, Clone)]
#[serde(default)]
struct Params { tool_diameter: f64, flute_length: f64, tool_number: u32, rpm: f64, feed: f64, plunge: f64, step_down: f64, stepover: f64, helix_diameter: f64, ramp_angle: f64, safe_z: f64 }
impl Default for Params {
    fn default() -> Self {
        Self { tool_diameter: 2.0, flute_length: 8.0, tool_number: 3, rpm: 12000.0, feed: 500.0, plunge: 200.0, step_down: 0.15, stepover: 1.0, helix_diameter: 1.2, ramp_angle: 3.0, safe_z: 15.0 }
    }
}

type P3 = [f64; 3];
/// Otočí bod tak, aby směr `d` (jedna z os) byl +Z.
fn turn(p: P3, d: usize) -> P3 {
    let [x, y, z] = p;
    match d { 0 => [y, z, x], 1 => [-y, z, -x], 2 => [x, -z, y], 3 => [x, z, -y], 4 => [x, y, z], _ => [x, -y, -z] }
}
const DIRS: [&str; 6] = ["+X", "-X", "+Y", "-Y", "+Z", "-Z"];
fn normal(t: &[P3; 3]) -> P3 {
    let u = [t[1][0] - t[0][0], t[1][1] - t[0][1], t[1][2] - t[0][2]];
    let v = [t[2][0] - t[0][0], t[2][1] - t[0][1], t[2][2] - t[0][2]];
    let n = [u[1] * v[2] - u[2] * v[1], u[2] * v[0] - u[0] * v[2], u[0] * v[1] - u[1] * v[0]];
    let l = (n[0] * n[0] + n[1] * n[1] + n[2] * n[2]).sqrt().max(1e-300);
    [n[0] / l, n[1] / l, n[2] / l]
}
/// Směr kapsy = normála plochy dna; musí být rovná a rovnoběžná s osou.
fn direction(tris: &[[P3; 3]]) -> Result<usize, String> {
    let mut sum = [0.0; 3];
    for t in tris { let n = normal(t); for i in 0..3 { sum[i] += n[i] } }
    let n = tris.len() as f64;
    for axis in 0..3 {
        if (sum[axis] / n).abs() > 0.9995 { return Ok(axis * 2 + usize::from(sum[axis] < 0.0)); }
    }
    Err("vybraná plocha není rovné dno kolmé na osu X, Y nebo Z (označ jen dno kapsy)".into())
}
fn key(p: P3) -> (i64, i64, i64) { ((p[0] * 2000.0).round() as i64, (p[1] * 2000.0).round() as i64, (p[2] * 2000.0).round() as i64) }

fn circle_fit(p: &[Point2]) -> Option<(Point2, f64)> {
    if p.len() < 12 { return None; }
    let (a, b, c) = (p[0], p[p.len() / 3], p[2 * p.len() / 3]);
    let d = 2.0 * (a.x * (b.y - c.y) + b.x * (c.y - a.y) + c.x * (a.y - b.y));
    if d.abs() < 1e-9 { return None; }
    let s = |q: Point2| q.x * q.x + q.y * q.y;
    let ox = (s(a) * (b.y - c.y) + s(b) * (c.y - a.y) + s(c) * (a.y - b.y)) / d;
    let oy = (s(a) * (c.x - b.x) + s(b) * (a.x - c.x) + s(c) * (b.x - a.x)) / d;
    let r = ((a.x - ox).powi(2) + (a.y - oy).powi(2)).sqrt();
    p.iter().all(|q| (((q.x - ox).powi(2) + (q.y - oy).powi(2)).sqrt() - r).abs() < 0.01).then(|| (Point2::new(ox, oy), r))
}

/// Obrys dna. Vnitřní smyčka, od které stěna jde dolů, je díra (frézuje se přes ni), jinak ostrůvek.
fn outline(all: &[[P3; 3]], faces: &[usize], face: usize, floor: f64) -> Result<Region, String> {
    let mut inside: HashMap<((i64, i64, i64), (i64, i64, i64)), (P3, P3)> = HashMap::new();
    let mut outside: HashMap<((i64, i64, i64), (i64, i64, i64)), f64> = HashMap::new();
    for (i, t) in all.iter().enumerate() {
        for j in 0..3 {
            let (a, b, c) = (t[j], t[(j + 1) % 3], t[(j + 2) % 3]);
            if faces[i] == face { inside.insert((key(a), key(b)), (a, b)); } else { outside.insert((key(a), key(b)), c[2]); }
        }
    }
    let mut next: HashMap<(i64, i64, i64), (P3, P3)> = HashMap::new();
    for ((ka, kb), (a, b)) in &inside {
        if ka != kb && !inside.contains_key(&(*kb, *ka)) { next.insert(*ka, (*a, *b)); }
    }
    let mut starts: Vec<_> = next.keys().copied().collect();
    starts.sort();
    let mut loops: Vec<(f64, Vec<Point2>, bool)> = Vec::new();
    for s in starts {
        let mut pts = Vec::new();
        let (mut down, mut up) = (0, 0);
        let mut at = s;
        while let Some((a, b)) = next.remove(&at) {
            pts.push(Point2::new(a[0], a[1]));
            if let Some(z) = outside.get(&(key(b), key(a))) { if *z < floor - 0.01 { down += 1 } else if *z > floor + 0.01 { up += 1 } }
            at = key(b);
        }
        if pts.len() < 3 { continue; }
        let area: f64 = (0..pts.len()).map(|i| { let (a, b) = (pts[i], pts[(i + 1) % pts.len()]); a.x * b.y - b.x * a.y }).sum::<f64>() / 2.0;
        loops.push((area, pts, down > up));
    }
    if loops.is_empty() { return Err("plocha nemá obrys".into()); }
    let loops: Vec<Loop> = loops.into_iter().filter(|(area, _, hole)| *area > 0.0 || !*hole).map(|(area, pts, _)| match circle_fit(&pts) {
        Some((c, r)) => Loop::circle(c, r, area > 0.0),
        None => Loop::polygon(&pts),
    }).collect();
    Region::new(loops, &Tolerance::default()).map_err(|e| format!("obrys kapsy je neplatný: {e:?}"))
}

/// Vzdálenost bodu od průmětu té části trojúhelníka, která je nad výškou z.
fn dist_above(t: &[P3; 3], z: f64, x: f64, y: f64) -> f64 {
    let mut poly: Vec<[f64; 2]> = Vec::with_capacity(4);
    for i in 0..3 {
        let (a, b) = (t[i], t[(i + 1) % 3]);
        if a[2] > z { poly.push([a[0], a[1]]) }
        if (a[2] > z) != (b[2] > z) { let k = (z - a[2]) / (b[2] - a[2]); poly.push([a[0] + k * (b[0] - a[0]), a[1] + k * (b[1] - a[1])]) }
    }
    if poly.is_empty() { return f64::MAX; }
    let (mut best, mut pos, mut neg) = (f64::MAX, false, false);
    for i in 0..poly.len() {
        let (a, b) = (poly[i], poly[(i + 1) % poly.len()]);
        let (dx, dy) = (b[0] - a[0], b[1] - a[1]);
        let l = dx * dx + dy * dy;
        let k = if l > 0.0 { (((x - a[0]) * dx + (y - a[1]) * dy) / l).clamp(0.0, 1.0) } else { 0.0 };
        best = best.min((x - a[0] - k * dx).hypot(y - a[1] - k * dy));
        let cross = dx * (y - a[1]) - dy * (x - a[0]);
        if cross > 1e-9 { pos = true } else if cross < -1e-9 { neg = true }
    }
    if poly.len() > 2 && !(pos && neg) && (pos || neg) { 0.0 } else { best }
}

/// Opak funkce turn: ze souřadnic obrábění zpět do souřadnic aplikace.
fn unturn(p: P3, d: usize) -> P3 {
    let [x, y, z] = p;
    match d { 0 => [z, x, y], 1 => [-z, -x, y], 2 => [x, z, -y], 3 => [x, -z, y], 4 => [x, y, z], _ => [x, -y, -z] }
}
/// Zasahuje nástroj (svislý válec od špičky 20 mm nahoru) do upnutí nebo zakázaného kvádru?
fn hits(items: &[Item], tip: P3, r: f64, dir: usize, zero: P3) -> Option<&'static str> {
    for h in 0..=40 {
        let a = unturn([tip[0] + zero[0], tip[1] + zero[1], tip[2] + zero[2] + h as f64 * 0.5], dir);
        for i in items {
            if let ("clamp", Some(x0), Some(x1), Some(d)) = (i.kind.as_str(), i.x0, i.x1, i.diameter) {
                if a[0] >= x0.min(x1) - r && a[0] <= x0.max(x1) + r && a[1].hypot(a[2]) < d / 2.0 + r - 0.02 { return Some("upnutí"); }
            }
            if let ("forbid", Some(lo), Some(hi)) = (i.kind.as_str(), i.min, i.max) {
                if (0..3).all(|k| a[k] > lo[k] - r + 0.02 && a[k] < hi[k] + r - 0.02) { return Some("zakázané zóny"); }
            }
        }
    }
    None
}

#[derive(Clone)]
struct Move { code: &'static str, to: Point3, center: Option<Point3>, feed: Option<f64> }

/// Body po cca 0,1 mm podél pohybu z bodu `s` (bez bodu `s`).
fn samples(s: Point3, m: &Move) -> Vec<Point3> {
    let to = m.to;
    if let Some(c) = m.center {
        let r = (s.x - c.x).hypot(s.y - c.y);
        let a0 = (s.y - c.y).atan2(s.x - c.x);
        let mut da = (to.y - c.y).atan2(to.x - c.x) - a0;
        let tau = std::f64::consts::TAU;
        if m.code == "G3" { while da <= 1e-6 { da += tau } } else { while da >= -1e-6 { da -= tau } }
        let k = ((da.abs() * r / 0.1).ceil() as usize).max(1);
        (1..=k).map(|i| { let a = a0 + da * i as f64 / k as f64; Point3::new(c.x + r * a.cos(), c.y + r * a.sin(), to.z) }).collect()
    } else {
        let k = ((s.distance(to) / 0.1).ceil() as usize).max(1);
        (1..=k).map(|i| { let u = i as f64 / k as f64; Point3::new(s.x + (to.x - s.x) * u, s.y + (to.y - s.y) * u, s.z + (to.z - s.z) * u) }).collect()
    }
}

/// Žádné zápichy: kolmý sjezd do materiálu nahradí šikmým, tam a zpět po dráze, která po něm následuje.
fn no_plunge(moves: Vec<Move>, step: f64, top: f64, angle: f64) -> Result<Vec<Move>, String> {
    let mut out: Vec<Move> = Vec::new();
    let mut i = 0;
    while i < moves.len() {
        let m = &moves[i];
        let down = out.last().is_some_and(|a| m.code == "G1" && (a.to.x - m.to.x).abs() < 1e-6 && (a.to.y - m.to.y).abs() < 1e-6 && a.to.z > m.to.z + 1e-6 && m.to.z < top - 1e-6);
        if !down { out.push(m.clone()); i += 1; continue; }
        let start = out.last().unwrap().to;
        let z = m.to.z;
        // dráha ve stejné hloubce hned po sjezdu
        let mut path = vec![m.to];
        for n in &moves[i + 1..] {
            if n.code == "G0" || (n.to.z - z).abs() > 1e-6 { break; }
            let more = samples(*path.last().unwrap(), n);
            path.extend(more);
            if path.len() > 200 { break; }
        }
        let dist: Vec<f64> = path.windows(2).map(|w| w[0].distance(w[1])).collect();
        if dist.iter().sum::<f64>() < 0.2 { return Err(format!("v hloubce {:.2} mm není místo na šikmý nájezd – použij menší frézu", -z)); }
        let from = (z + step + 0.05).min(top + 0.05).min(start.z);
        let need = (from - z) / angle.to_radians().tan();
        out.push(Move { code: "G1", to: Point3::new(start.x, start.y, from), center: None, feed: m.feed });
        // polovina délky vpřed, stejnou cestou zpět; opakovat, dokud není v hloubce
        let (mut n, mut len) = (0, 0.0);
        while n < dist.len() && len < need / 2.0 { len += dist[n]; n += 1; }
        let turns = (need / (2.0 * len)).ceil().max(1.0) as usize;
        let total = 2.0 * len * turns as f64;
        let mut run = 0.0;
        for _ in 0..turns {
            for (a, b) in (0..n).map(|k| (k, k + 1)).chain((0..n).rev().map(|k| (k + 1, k))) {
                run += dist[a.min(b)];
                out.push(Move { code: "G1", to: Point3::new(path[b].x, path[b].y, from - (from - z) * (run / total).min(1.0)), center: None, feed: m.feed });
            }
        }
        i += 1;
    }
    Ok(out)
}

/// Vypustí otáčky šroubovice, které jedou vzduchem nad už vyfrézovanou vrstvou, a nahradí je přímým sjezdem.
fn no_air(moves: Vec<Move>, step: f64) -> Vec<Move> {
    let full = |a: &Move, b: &Move| b.center.is_some() && (a.to.x - b.to.x).abs() < 1e-6 && (a.to.y - b.to.y).abs() < 1e-6 && b.to.z < a.to.z - 1e-6;
    let mut out: Vec<Move> = Vec::new();
    let mut i = 0;
    while i < moves.len() {
        if !out.last().is_some_and(|a| full(a, &moves[i])) { out.push(moves[i].clone()); i += 1; continue; }
        let mut end = i + 1;
        while end < moves.len() && full(&moves[end - 1], &moves[end]) { end += 1; }
        // poslední otáčka šroubovice nemusí být celá: hloubka vrstvy je i z následujícího oblouku
        let level = moves[end..].first().filter(|m| m.center.is_some()).map_or(moves[end - 1].to.z, |m| m.to.z.min(moves[end - 1].to.z));
        let mut k = i;
        while k < end && moves[k].to.z >= level + step + 0.1 { k += 1; }
        if k > i {
            let a = out.last().unwrap().to;
            out.push(Move { code: "G1", to: Point3::new(a.x, a.y, moves[k - 1].to.z), center: None, feed: moves[i].feed.map(|f| f * 2.0) });
        }
        out.extend_from_slice(&moves[k..end]);
        i = end;
    }
    out
}

struct Gen { blocked: Option<&'static str>, size: [f64; 3], lines: Vec<String>, seconds: f64, gouge: f64, deepest: f64 }

fn run(job: &Job, p: &Params) -> Result<(Gen, Vec<String>), String> {
    let mesh = job.mesh.as_ref().ok_or("v souboru chybí model: ulož značky znovu v nové verzi aplikace")?;
    let pockets: Vec<&Item> = job.items.iter().filter(|i| i.kind == "pocket" && (i.face.is_some() || i.circle.is_some())).collect();
    if pockets.is_empty() { return Err("v souboru není žádná plocha označená „Kapsa“".into()); }
    let tris: Vec<[P3; 3]> = mesh.positions.chunks_exact(9).map(|c| [[c[0], c[1], c[2]], [c[3], c[4], c[5]], [c[6], c[7], c[8]]]).collect();
    let mut log = Vec::new();
    let mut dir = None;
    for item in &pockets {
        let d = match (item.face, item.normal) {
            (Some(f), _) => {
                let own: Vec<[P3; 3]> = tris.iter().zip(&mesh.faces).filter(|(_, x)| **x == f).map(|(t, _)| *t).collect();
                if own.is_empty() { return Err(format!("plocha {f} v modelu není")); }
                direction(&own)?
            }
            (None, Some(n)) => (0..6).find(|&d| turn(n, d) == [0.0, 0.0, 1.0]).ok_or("normal musí být jeden ze směrů os")?,
            _ => return Err("kruhová kapsa potřebuje položku normal".into()),
        };
        if dir.is_some_and(|x| x != d) { return Err("kapsy míří různými směry – pro každé upnutí ulož značky zvlášť".into()); }
        dir = Some(d);
    }
    let dir = dir.unwrap();
    let mut t: Vec<[P3; 3]> = tris.iter().map(|t| [turn(t[0], dir), turn(t[1], dir), turn(t[2], dir)]).collect();
    let mut lo = [f64::MAX; 3];
    let mut hi = [f64::MIN; 3];
    for v in t.iter().flatten() { for i in 0..3 { lo[i] = lo[i].min(v[i]); hi[i] = hi[i].max(v[i]) } }
    let zero = [(lo[0] + hi[0]) / 2.0, (lo[1] + hi[1]) / 2.0, hi[2]];
    for v in t.iter_mut().flatten() { for i in 0..3 { v[i] -= zero[i] } }
    log.push(format!("Nástroj jde proti směru {} modelu (tahle strana je nahoře).", DIRS[dir]));
    let axes = |v: P3| { let a = unturn(v, dir); let i = (0..3).find(|&i| a[i] != 0.0).unwrap(); format!("{}{}", if a[i] > 0.0 { "+" } else { "-" }, ["X", "Y", "Z"][i]) };
    log.push(format!("Ustavení na stroji: osa X stroje = směr {} modelu, osa Y stroje = směr {} modelu.", axes([1.0, 0.0, 0.0]), axes([0.0, 1.0, 0.0])));
    log.push(format!("Nula: X0 Y0 = střed dílu, Z0 = nejvyšší bod dílu. Díl: {:.2} x {:.2} x {:.2} mm", hi[0] - lo[0], hi[1] - lo[1], hi[2] - lo[2]));

    let tol = Tolerance::default();
    let mut b = MeshSnapshot::builder(tol);
    let max_face = mesh.faces.iter().copied().max().unwrap_or(0);
    let ids: Vec<u32> = (0..=max_face).map(|i| b.add_face(FaceSource { solid: "dil".into(), face: format!("f{i}"), protected_only: false })).collect();
    for (tri, f) in t.iter().zip(&mesh.faces) {
        let q = |v: P3| Point3::new(v[0], v[1], v[2]);
        let _ = b.add_triangle(ids[*f], q(tri[0]), q(tri[1]), q(tri[2]));
    }
    let snapshot = b.finish();

    let tool = {
        let mut g = ToolGeometry::default();
        g.diameter = p.tool_diameter;
        g.cutting_length = p.flute_length;
        Tool::new("t", p.tool_number, ToolKind::Flat, g)
    };
    let mut setup = Setup::new("s", "druhe upnuti");
    setup.stock = Stock::BoundsOffset { x: 0.0, y: 0.0, top: 0.0, bottom: 0.0 };
    setup.heights = Heights { clearance: p.safe_z, retract: 1.0, feed: 0.5, top: None, bottom: None };

    let mut all = Vec::new();
    let mut gen = Gen { blocked: None, size: [hi[0] - lo[0], hi[1] - lo[1], hi[2] - lo[2]], lines: Vec::new(), seconds: 0.0, gouge: 0.0, deepest: 0.0 };
    for (n, item) in pockets.iter().enumerate() {
        let face_z = item.face.map(|f| t.iter().zip(&mesh.faces).find(|(_, x)| **x == f).unwrap().0[0][2]);
        let floor = item.depth.map(|d| -d).or(face_z).ok_or(format!("kapsa {}: chybí hloubka (depth)", n + 1))?;
        if face_z.is_some_and(|z| floor < z - 0.01) { return Err(format!("kapsa {}: zadaná hloubka je pod dnem plochy", n + 1)); }
        let depth = -floor;
        let top = -item.top.unwrap_or(0.0);
        if depth <= -top + 0.01 { return Err(format!("kapsa {}: top musí být menší než hloubka", n + 1)); }
        if depth > p.flute_length + 1e-6 {
            return Err(format!("kapsa {} je hluboká {depth:.2} mm, ale břit frézy má jen {:.1} mm", n + 1, p.flute_length));
        }
        let region = match (item.face, item.circle) {
            (Some(f), _) => outline(&t, &mesh.faces, f, face_z.unwrap())?,
            (None, Some([x, y, r])) => Region::new(vec![Loop::circle(Point2::new(x, y), r, true)], &tol).map_err(|e| format!("kruh kapsy je neplatný: {e:?}"))?,
            _ => unreachable!(),
        };
        let input = PlanarInput { regions: vec![PlanarRegion { region, z: floor, upward: true }], chains: vec![], circles: vec![], stock_top: Some(top) };
        let mut params = brep_cam::Pocket2dParams::default();
        params.depths = Depths { top: Some(top), bottom: Some(floor), step_down: p.step_down, depth_first: true, ..Default::default() };
        params.stepover = Stepover { distance: p.stepover, ..Default::default() };
        params.wall_finish = true;
        params.keep_islands = true;
        let mut op = Operation::new(format!("k{n}"), "kapsa", "s", "t", Strategy::Pocket2D(params));
        op.targets.drive_faces = vec![];
        op.targets.target_solids = vec!["dil".into()];
        op.feeds = Some(FeedsSpeeds { spindle_rpm: p.rpm, cutting_feed: p.feed, plunge_feed: p.plunge, ramp_feed: Some(p.plunge.max(p.feed / 2.0)), ..Default::default() });
        op.linking.ramp = Ramp { kind: RampKind::Helix, angle_deg: p.ramp_angle, helix_diameter: p.helix_diameter, clearance: 0.3 };
        let tools = [tool.clone()];
        let gi = GenerateInput { operation: &op, setup: &setup, tools: &tools, mesh: &snapshot, index: None, tolerance: tol, holes: &[] };
        let ctx = GenerateContext { resolved_planar: Some((&op.id, &input)), ..Default::default() };
        let mut sink = NullSink;
        let mut runner = Runner::detached(&mut sink);
        let path = generate_with_context(&gi, &ctx, &mut runner).map_err(|e| format!("kapsa {}: {e}", n + 1))?;
        let mut seen: Vec<(&str, usize)> = Vec::new();
        for d in path.report.errors.iter().chain(&path.report.warnings) {
            let text = if d.code.starts_with("ramp") { "místy není místo na šroubovici, fréza tam sjíždí šikmo tam a zpět po dráze" } else { d.message.as_str() };
            match seen.iter_mut().find(|x| x.0 == text) { Some(x) => x.1 += 1, None => seen.push((text, 1)) }
        }
        for (text, k) in seen { log.push(format!("kapsa {}: {text} [{k}x]", n + 1)); }
        log.push(format!("kapsa {}: od {:.2} do hloubky {depth:.2} mm, {} pohybů", n + 1, -top + 0.0, path.motions.len()));
        all.push((n, top, path));
    }

    let f3 = |v: f64| format!("{:.3}", if v.abs() < 5e-4 { 0.0 } else { v });
    for (n, top, path) in all {
        gen.lines.push(format!(";@MKR|TOOLPATH_START|toolpath_number={}", n + 1));
        if n == 0 { gen.lines.extend([format!("M5"), String::new(), format!("; T{}-Freza {}mm", p.tool_number, p.tool_diameter), String::new(), format!("T{} M6", p.tool_number)]); }
        gen.lines.push("M7".into());
        gen.lines.push(format!("G0 Z{}", f3(p.safe_z)));
        if n == 0 { gen.lines.push(format!("S{} M3", p.rpm)); }
        let mut moves = Vec::new();
        for m in &path.motions {
            let feed = match m.feed { Feed::Rate(v) => Some(v), _ => None };
            let (code, to, center) = match &m.kind {
                MotionKind::Rapid { to } => ("G0", to.clone(), None),
                MotionKind::Retract { to } if feed.is_none() => ("G0", to.clone(), None),
                MotionKind::Plunge { to } | MotionKind::Cut { to } | MotionKind::Retract { to } | MotionKind::LeadIn { to } | MotionKind::LeadOut { to } | MotionKind::Link { to } => ("G1", to.clone(), None),
                MotionKind::ArcCw { to, center, plane, .. } if matches!(plane, ArcPlane::Xy) => ("G2", to.clone(), Some(center.clone())),
                MotionKind::ArcCcw { to, center, plane, .. } if matches!(plane, ArcPlane::Xy) => ("G3", to.clone(), Some(center.clone())),
                MotionKind::SpindleOn { .. } | MotionKind::SpindleOff | MotionKind::ToolChange { .. } => continue,
                other => return Err(format!("neznámý pohyb: {other:?}")),
            };
            moves.push(Move { code, to, center, feed });
        }
        let moves = no_air(no_plunge(moves, p.step_down, top, p.ramp_angle).map_err(|e| format!("kapsa {}: {e}", n + 1))?, p.step_down);
        let mut at: Option<Point3> = None;
        for Move { code, to, center, feed } in moves {
            // první pohyb: nejdřív nad místo v bezpečné výšce
            if at.is_none() { gen.lines.push(format!("G0 X{} Y{}", f3(to.x), f3(to.y))); }
            let mut l = format!("{code} X{} Y{} Z{}", f3(to.x), f3(to.y), f3(to.z));
            if let (Some(c), Some(s)) = (center, at) { l += &format!(" I{} J{}", f3(c.x - s.x), f3(c.y - s.y)); }
            else if center.is_some() { return Err("oblouk bez počátku".into()); }
            if code != "G0" { let v = feed.unwrap_or(p.feed).min(p.feed.max(p.plunge)); l += &format!(" F{v:.0}"); }
            gen.lines.push(l);
            // kontrola zaříznutí a čas
            let s = at.unwrap_or(to);
            let mut pts = Vec::new();
            let len = if let Some(c) = center {
                let r = (s.x - c.x).hypot(s.y - c.y);
                let a0 = (s.y - c.y).atan2(s.x - c.x);
                let mut da = (to.y - c.y).atan2(to.x - c.x) - a0;
                let tau = std::f64::consts::TAU;
                if code == "G3" { while da <= 1e-6 { da += tau } } else { while da >= -1e-6 { da -= tau } }
                let k = ((da.abs() * r / 0.25).ceil() as usize).max(1);
                for i in 0..=k { let u = i as f64 / k as f64; pts.push([c.x + r * (a0 + da * u).cos(), c.y + r * (a0 + da * u).sin(), s.z + (to.z - s.z) * u]) }
                da.abs() * r
            } else {
                let len = s.distance(to);
                let k = ((len / 0.25).ceil() as usize).max(1);
                for i in 0..=k { let u = i as f64 / k as f64; pts.push([s.x + (to.x - s.x) * u, s.y + (to.y - s.y) * u, s.z + (to.z - s.z) * u]) }
                len
            };
            gen.seconds += len / feed.map_or(1500.0, |v| v.min(p.feed.max(p.plunge))) * 60.0;
            if at.is_some() {
                let r = p.tool_diameter / 2.0;
                for q in pts {
                    if gen.blocked.is_none() { gen.blocked = hits(&job.items, q, r, dir, zero); }
                    if q[2] > 0.02 { continue; }
                    gen.deepest = gen.deepest.min(q[2]);
                    for tri in &t {
                        if tri.iter().all(|v| v[2] <= q[2] + 0.02) || tri.iter().all(|v| v[0] < q[0] - r) || tri.iter().all(|v| v[0] > q[0] + r) || tri.iter().all(|v| v[1] < q[1] - r) || tri.iter().all(|v| v[1] > q[1] + r) { continue; }
                        gen.gouge = gen.gouge.max(r - dist_above(tri, q[2] + 0.02, q[0], q[1]));
                    }
                }
            }
            at = Some(to);
        }
        gen.lines.push(format!("G0 Z{}", f3(p.safe_z)));
        gen.lines.push("M9".into());
    }
    Ok((gen, log))
}

fn gcode(job: &Job, p: &Params, g: &Gen) -> String {
    let mut h = vec![
        ";@MKR|BEGIN".to_string(), ";@MKR|SCHEMA v=1.0.0".into(), ";@MKR|MACHINE id=Z1|name=Makera Z1".into(), ";@MKR|MATERIAL name=Aluminium 6061".into(),
        format!(";@MKR|STOCK id=cuboid|length={0:.3}|width={1:.3}|height={2:.3}|diameter=0", g.size[0], g.size[1], g.size[2]), format!(";@MKR|ORIGIN id=0|type_name=topCenter|x=0|y=0|z={:.3}", g.size[2] / 2.0), ";@MKR|CAM name=kapsy".into(), ";@MKR|UNIT value=mm".into(), ";@MKR|MAXFEEDRATE value=1200".into(),
        format!(";@MKR|TOOL number={n}|id={n}|name=Freza {d}mm|type=flat|handlediameter=3.175|sticklength={s}|shoulderlength={l}|flutelength={l}|diameter={d}|tipdiameter={d}|cornerradius=0|angle=0|halfAngle=0", n = p.tool_number, d = p.tool_diameter, l = p.flute_length, s = p.flute_length.max(20.0)),
        format!(";@MKR|TIME seconds={}", g.seconds as u64),
    ];
    for (i, _) in job.items.iter().filter(|i| i.kind == "pocket").enumerate() { h.push(format!(";@MKR|TOOLPATH number={}|tool_number={}|name=[T{}]kapsa", i + 1, p.tool_number, p.tool_number)); }
    h.extend([";@MKR|END".to_string(), "; X0 Y0 = stred dilu, Z0 = nejvyssi bod dilu".into(), "G90 G21".into()]);
    h.extend(g.lines.iter().cloned());
    h.extend(["M9".to_string(), "M05".into(), "G28".into(), "M02".into()]);
    h.join("\n") + "\n"
}

fn work(args: &[String]) -> Result<String, String> {
    let input = match args.first() { Some(a) => a.clone(), None => newest_marks()? };
    let input = &input;
    let job: Job = serde_json::from_str(&std::fs::read_to_string(input).map_err(|e| format!("{input}: {e}"))?).map_err(|e| format!("soubor značek nejde přečíst: {e}"))?;
    let base = input.trim_end_matches(".json").trim_end_matches("_znacky").to_string();
    // nastavení nástroje vedle souboru značek; když chybí, vytvoří se s výchozími hodnotami
    let pf = format!("{base}_nastroj.json");
    let p: Params = match std::fs::read_to_string(&pf) {
        Ok(s) => serde_json::from_str(&s).map_err(|e| format!("{pf}: {e}"))?,
        Err(_) => { let p = Params::default(); std::fs::write(&pf, serde_json::to_string_pretty(&p).unwrap()).map_err(|e| e.to_string())?; p }
    };
    let (g, mut log) = run(&job, &p)?;
    log.insert(0, format!("Soubor značek: {input}"));
    for i in job.items.iter().filter(|i| !i.note.is_empty()) { log.push(format!("Poznámka ({}) zatím jen pro Claude: {}", i.kind, i.note)); }
    log.push(format!("Kontrola proti modelu {}: největší zaříznutí {:.3} mm, nejhlubší Z {:.2} mm", job.model, g.gouge.max(0.0), g.deepest));
    if job.items.iter().any(|i| i.kind == "forbid" && i.min.is_none()) { log.push("Pozor: zakázané PLOCHY se nekontrolují, jen zakázané kvádry a upnutí.".into()); }
    if let Some(what) = g.blocked { return Err(format!("{}\nNÁSTROJ BY ZASÁHL DO {} – G-kód jsem neuložil.", log.join("\n"), what.to_uppercase())); }
    if g.gouge > 0.03 { return Err(format!("{}\nDRÁHA ZAŘEZÁVÁ DO DÍLU o {:.3} mm – G-kód jsem neuložil.", log.join("\n"), g.gouge)); }
    let out = args.get(1).cloned().unwrap_or(format!("{base}_kapsy.nc"));
    std::fs::write(&out, gcode(&job, &p, &g)).map_err(|e| e.to_string())?;
    log.push(format!("Čas asi {:.0} min. Uloženo: {out}\nNástroj a řezné podmínky: {pf}", (g.seconds / 60.0).ceil()));
    Ok(log.join("\n"))
}

/// Bez parametru: nejnovější soubor značek ve složce Stažené soubory.
fn newest_marks() -> Result<String, String> {
    let home = std::env::var_os("USERPROFILE").or_else(|| std::env::var_os("HOME")).ok_or("nenašel jsem domovskou složku")?;
    let dir = std::path::PathBuf::from(home).join("Downloads");
    std::fs::read_dir(&dir).map_err(|e| format!("{}: {e}", dir.display()))?
        .filter_map(Result::ok)
        .filter(|e| { let n = e.file_name().to_string_lossy().into_owned(); n.contains("_znacky") && n.ends_with(".json") })
        .max_by_key(|e| e.metadata().and_then(|m| m.modified()).ok())
        .map(|e| e.path().to_string_lossy().into_owned())
        .ok_or(format!("Ve složce {} není žádný soubor značek (…_znacky.json). Ulož ho v zakreslovací stránce, nebo ho přetáhni na kapsy.exe.", dir.display()))
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let (code, text) = match work(&args) { Ok(t) => (0, t), Err(e) => (1, format!("CHYBA: {e}")) };
    println!("{text}");
    if let Some(input) = args.first().cloned().or_else(|| newest_marks().ok()) { let _ = std::fs::write(format!("{input}.log.txt"), &text); }
    std::process::exit(code);
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn otoceni_tam_a_zpet() {
        for d in 0..6 {
            let p = [1.0, 2.0, 3.0];
            assert_eq!(unturn(turn(p, d), d), p, "smer {d}");
        }
        // směr kapsy musí po otočení mířit do +Z
        for (d, v) in [[1.0, 0.0, 0.0], [-1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, -1.0, 0.0], [0.0, 0.0, 1.0], [0.0, 0.0, -1.0]].into_iter().enumerate() {
            assert_eq!(turn(v, d), [0.0, 0.0, 1.0], "smer {d}");
        }
    }
}
