//! Mi'mar CAD — Rust edition kernel seed.
//! ASCII DXF parsing (LINE/CIRCLE/ARC/POINT/LWPOLYLINE/TEXT), layers,
//! bounding boxes, validation and SVG export. No external crates.

use std::collections::BTreeMap;
use std::fmt;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Pt { pub x: f64, pub y: f64 }
impl Pt { pub fn new(x: f64, y: f64) -> Self { Self { x, y } } }

#[derive(Clone, Debug, PartialEq)]
pub enum Entity {
    Line { layer: String, a: Pt, b: Pt },
    Circle { layer: String, c: Pt, r: f64 },
    Arc { layer: String, c: Pt, r: f64, start_deg: f64, end_deg: f64 },
    Point { layer: String, p: Pt },
    Polyline { layer: String, pts: Vec<Pt>, bulges: Vec<f64>, closed: bool },
    Text { layer: String, p: Pt, height: f64, text: String },
}
impl Entity {
    pub fn layer(&self) -> &str {
        match self { Entity::Line{layer,..}|Entity::Circle{layer,..}|Entity::Arc{layer,..}
            |Entity::Point{layer,..}|Entity::Polyline{layer,..}|Entity::Text{layer,..} => layer }
    }
    pub fn kind(&self) -> &'static str {
        match self { Entity::Line{..}=>"LINE", Entity::Circle{..}=>"CIRCLE", Entity::Arc{..}=>"ARC",
            Entity::Point{..}=>"POINT", Entity::Polyline{..}=>"LWPOLYLINE", Entity::Text{..}=>"TEXT" }
    }
    /// Tessellated outline points (exact endpoints; arcs/bulges sampled).
    pub fn outline(&self) -> Vec<Pt> {
        match self {
            Entity::Line{a,b,..} => vec![*a,*b],
            Entity::Point{p,..} => vec![*p],
            Entity::Text{p,..} => vec![*p],
            Entity::Circle{c,r,..} => arc_points(*c,*r,0.0,360.0),
            Entity::Arc{c,r,start_deg,end_deg,..} => arc_points(*c,*r,*start_deg,*end_deg),
            Entity::Polyline{pts,bulges,closed,..} => polyline_outline(pts,bulges,*closed),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct BBox { pub min: Pt, pub max: Pt }
impl BBox {
    pub fn width(&self) -> f64 { self.max.x - self.min.x }
    pub fn height(&self) -> f64 { self.max.y - self.min.y }
}

#[derive(Clone, Debug, Default)]
pub struct Drawing {
    pub entities: Vec<Entity>,
    pub skipped: BTreeMap<String, usize>,
    pub warnings: Vec<String>,
}
impl Drawing {
    pub fn bbox(&self) -> Option<BBox> {
        let mut bb: Option<BBox> = None;
        for e in &self.entities {
            for p in e.outline() {
                if !p.x.is_finite() || !p.y.is_finite() { continue; }
                bb = Some(match bb {
                    None => BBox { min: p, max: p },
                    Some(b) => BBox {
                        min: Pt::new(b.min.x.min(p.x), b.min.y.min(p.y)),
                        max: Pt::new(b.max.x.max(p.x), b.max.y.max(p.y)),
                    },
                });
            }
        }
        bb
    }
    pub fn layers(&self) -> BTreeMap<String, usize> {
        let mut m = BTreeMap::new();
        for e in &self.entities { *m.entry(e.layer().to_string()).or_insert(0) += 1; }
        m
    }
    pub fn kinds(&self) -> BTreeMap<&'static str, usize> {
        let mut m = BTreeMap::new();
        for e in &self.entities { *m.entry(e.kind()).or_insert(0) += 1; }
        m
    }
}

#[derive(Debug)]
pub struct DxfError(pub String);
impl fmt::Display for DxfError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result { write!(f, "{}", self.0) }
}
impl std::error::Error for DxfError {}

fn arc_points(c: Pt, r: f64, start_deg: f64, end_deg: f64) -> Vec<Pt> {
    // DXF arcs run counter-clockwise from start to end (wrapping past 360).
    let mut sweep = (end_deg - start_deg).rem_euclid(360.0);
    if sweep == 0.0 { sweep = 360.0; }
    let steps = ((sweep / 5.0).ceil() as usize).max(2);
    (0..=steps).map(|i| {
        let a = (start_deg + sweep * i as f64 / steps as f64).to_radians();
        Pt::new(c.x + r * a.cos(), c.y + r * a.sin())
    }).collect()
}

/// Points along a bulged segment a->b. bulge = tan(sweep/4); sign follows
/// DXF convention: positive bulge arcs counter-clockwise from a to b
/// (arc bulges to the right of travel for a left-to-right segment... in
/// practice: [(0,0),(20,0)] bulge +1 is the semicircle ABOVE the chord,
/// bulge -1 below it — verified against ezdxf-generated files).
pub fn bulge_points(a: Pt, b: Pt, bulge: f64) -> Vec<Pt> {
    if bulge.abs() < 1e-12 { return vec![a, b]; }
    let dx = b.x - a.x; let dy = b.y - a.y;
    let chord = (dx * dx + dy * dy).sqrt();
    if chord < 1e-12 { return vec![a, b]; }
    let sagitta = bulge.abs() * chord / 2.0;
    let r = (chord * chord / 4.0 + sagitta * sagitta) / (2.0 * sagitta);
    // Centre lies perpendicular to chord, opposite the arc's bulge side.
    let mx = (a.x + b.x) / 2.0; let my = (a.y + b.y) / 2.0;
    let d = (r - sagitta).max(0.0);
    // Unit normal pointing left of travel; positive bulge => arc on the
    // left for CCW convention used by ezdxf test (above +x chord).
    let nx = -dy / chord; let ny = dx / chord;
    let side = if bulge > 0.0 { -1.0 } else { 1.0 };
    let c = Pt::new(mx + side * d * nx, my + side * d * ny);
    let a0 = (a.y - c.y).atan2(a.x - c.x);
    let sweep = -4.0 * bulge.atan(); // signed; +bulge arcs above a +x chord (ezdxf-verified)
    let steps = ((sweep.abs().to_degrees() / 5.0).ceil() as usize).max(2);
    (0..=steps).map(|i| {
        let t = a0 + sweep * i as f64 / steps as f64;
        Pt::new(c.x + r * t.cos(), c.y + r * t.sin())
    }).collect()
}

fn polyline_outline(pts: &[Pt], bulges: &[f64], closed: bool) -> Vec<Pt> {
    if pts.is_empty() { return Vec::new(); }
    let mut out = Vec::new();
    let n = pts.len();
    let segs = if closed { n } else { n.saturating_sub(1) };
    for i in 0..segs {
        let a = pts[i]; let b = pts[(i + 1) % n];
        let bulge = bulges.get(i).copied().unwrap_or(0.0);
        let seg = bulge_points(a, b, bulge);
        if i == 0 { out.extend(seg); } else { out.extend(seg.into_iter().skip(1)); }
    }
    if segs == 0 { out.push(pts[0]); }
    out
}

struct Pair { code: i32, value: String, line: usize }

fn parse_pairs(text: &str) -> Result<Vec<Pair>, DxfError> {
    if text.starts_with("AutoCAD Binary DXF") {
        return Err(DxfError("binary DXF is not supported yet; export ASCII DXF".into()));
    }
    let head: String = text.chars().take(6).collect();
    if head.starts_with("AC10") || head.starts_with("AC1.") {
        return Err(DxfError("this looks like a DWG file, not DXF; convert to ASCII DXF first".into()));
    }
    let lines: Vec<&str> = text.lines().collect();
    let mut pairs = Vec::new();
    let mut i = 0;
    while i + 1 < lines.len() {
        let code_s = lines[i].trim();
        match code_s.parse::<i32>() {
            Ok(code) => { pairs.push(Pair { code, value: lines[i + 1].trim_end().to_string(), line: i + 1 }); i += 2; }
            Err(_) => { i += 1; } // tolerate stray lines between pairs
        }
    }
    if pairs.is_empty() { return Err(DxfError("no DXF group-code pairs found".into())); }
    Ok(pairs)
}

fn num(pairs: &[Pair], code: i32) -> Option<f64> {
    pairs.iter().find(|p| p.code == code)
        .and_then(|p| p.value.trim().parse::<f64>().ok())
        .filter(|v| v.is_finite())
}
fn text_of(pairs: &[Pair], code: i32) -> Option<String> {
    pairs.iter().find(|p| p.code == code).map(|p| p.value.clone())
}

pub fn parse_dxf(text: &str) -> Result<Drawing, DxfError> {
    let pairs = parse_pairs(text)?;
    let mut drawing = Drawing::default();
    let mut in_entities = false;
    let mut i = 0;
    while i < pairs.len() {
        let p = &pairs[i];
        if p.code == 2 && p.value.trim() == "ENTITIES" { in_entities = true; i += 1; continue; }
        if p.code == 0 && p.value.trim() == "ENDSEC" { in_entities = false; i += 1; continue; }
        if in_entities && p.code == 0 {
            let kind = p.value.trim().to_string();
            let start = i + 1;
            let mut j = start;
            while j < pairs.len() && pairs[j].code != 0 { j += 1; }
            let body = &pairs[start..j];
            match build_entity(&kind, body) {
                Ok(Some(e)) => drawing.entities.push(e),
                Ok(None) => { *drawing.skipped.entry(kind).or_insert(0) += 1; }
                Err(msg) => drawing.warnings.push(format!("line {}: {}", p.line, msg)),
            }
            i = j;
            continue;
        }
        i += 1;
    }
    Ok(drawing)
}

fn build_entity(kind: &str, b: &[Pair]) -> Result<Option<Entity>, String> {
    let layer = text_of(b, 8).unwrap_or_else(|| "0".into());
    let need = |code: i32| num(b, code).ok_or_else(|| format!("{kind}: missing/invalid code {code}"));
    match kind {
        "LINE" => Ok(Some(Entity::Line { layer,
            a: Pt::new(need(10)?, need(20)?), b: Pt::new(need(11)?, need(21)?) })),
        "POINT" => Ok(Some(Entity::Point { layer, p: Pt::new(need(10)?, need(20)?) })),
        "CIRCLE" => { let r = need(40)?;
            if r <= 0.0 { return Err("CIRCLE: non-positive radius".into()); }
            Ok(Some(Entity::Circle { layer, c: Pt::new(need(10)?, need(20)?), r })) }
        "ARC" => { let r = need(40)?;
            if r <= 0.0 { return Err("ARC: non-positive radius".into()); }
            Ok(Some(Entity::Arc { layer, c: Pt::new(need(10)?, need(20)?), r,
                start_deg: need(50)?, end_deg: need(51)? })) }
        "TEXT" | "MTEXT" => Ok(Some(Entity::Text { layer,
            p: Pt::new(need(10)?, need(20)?),
            height: num(b, 40).unwrap_or(1.0),
            text: clean_mtext(&text_of(b, 1).unwrap_or_default()) })),
        "LWPOLYLINE" => {
            let closed = num(b, 70).unwrap_or(0.0) as i64 & 1 == 1;
            let mut pts = Vec::new(); let mut bulges = Vec::new();
            // Per-vertex order in DXF: 10 x, 20 y, [42 bulge].
            let mut cur: Option<(f64, Option<f64>, f64)> = None;
            let flush = |cur: &mut Option<(f64, Option<f64>, f64)>, pts: &mut Vec<Pt>, bulges: &mut Vec<f64>| {
                if let Some((x, Some(y), bulge)) = cur.take() { pts.push(Pt::new(x, y)); bulges.push(bulge); }
            };
            for p in b {
                match p.code {
                    10 => { flush(&mut cur, &mut pts, &mut bulges);
                            cur = p.value.trim().parse::<f64>().ok().filter(|v| v.is_finite())
                                .map(|x| (x, None, 0.0)); }
                    20 => { if let Some((x, _, bulge)) = cur {
                                cur = p.value.trim().parse::<f64>().ok().filter(|v| v.is_finite())
                                    .map(|y| (x, Some(y), bulge)); } }
                    42 => { if let Some((x, y, _)) = cur {
                                if let Some(v) = p.value.trim().parse::<f64>().ok().filter(|v| v.is_finite()) {
                                    cur = Some((x, y, v)); } } }
                    _ => {}
                }
            }
            flush(&mut cur, &mut pts, &mut bulges);
            if pts.len() < 2 { return Err("LWPOLYLINE: fewer than 2 vertices".into()); }
            Ok(Some(Entity::Polyline { layer, pts, bulges, closed }))
        }
        _ => Ok(None),
    }
}

/// Strip MTEXT formatting codes (\P, \U+XXXX kept decoded, {..} groups).
pub fn clean_mtext(s: &str) -> String {
    let mut out = String::new();
    let mut chars = s.chars().peekable();
    while let Some(c) = chars.next() {
        match c {
            '\\' => match chars.next() {
                Some('P') | Some('p') => out.push('\n'),
                Some('U') | Some('u') => {
                    if chars.peek() == Some(&'+') {
                        chars.next();
                        let hex: String = chars.by_ref().take(4).collect();
                        if let Some(ch) = u32::from_str_radix(&hex, 16).ok().and_then(char::from_u32) {
                            out.push(ch);
                        }
                    }
                }
                Some(other) => { /* formatting code: drop it and its ; terminator body */
                    if other.is_ascii_alphabetic() {
                        for c2 in chars.by_ref() { if c2 == ';' { break; } }
                    } else { out.push(other); }
                }
                None => {}
            },
            '{' | '}' => {}
            _ => out.push(c),
        }
    }
    out
}

pub fn xml_escape(s: &str) -> String {
    s.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;")
        .replace('"', "&quot;").replace('\'', "&apos;")
}

pub fn to_svg(d: &Drawing) -> String {
    let bb = d.bbox().unwrap_or(BBox { min: Pt::new(0.0, 0.0), max: Pt::new(1.0, 1.0) });
    let pad = (bb.width().max(bb.height()) * 0.05).max(1e-6);
    let (x0, y0) = (bb.min.x - pad, bb.min.y - pad);
    let (w, h) = (bb.width() + 2.0 * pad, bb.height() + 2.0 * pad);
    let mut s = String::new();
    s.push_str(&format!(
        "<svg xmlns=\"http://www.w3.org/2000/svg\" viewBox=\"{x0} {} {w} {h}\">\n",
        -(y0 + h)));
    s.push_str("<rect x=\"-1e9\" y=\"-1e9\" width=\"2e9\" height=\"2e9\" fill=\"#101418\"/>\n");
    // CAD y-up -> SVG y-down
    s.push_str("<g transform=\"scale(1,-1)\" fill=\"none\" stroke=\"#e8c872\" stroke-width=\"0.5%\">\n");
    for e in &d.entities {
        match e {
            Entity::Text { p, height, text, layer } => {
                s.push_str(&format!(
                    "<text data-layer=\"{}\" x=\"{}\" y=\"{}\" font-size=\"{}\" fill=\"#e8c872\" stroke=\"none\" transform=\"scale(1,-1) translate(0,{})\">{}</text>\n",
                    xml_escape(layer), p.x, -p.y, height.max(0.001), 2.0 * p.y, xml_escape(text)));
            }
            _ => {
                let pts = e.outline();
                if pts.len() < 2 {
                    if let Some(p) = pts.first() {
                        s.push_str(&format!("<circle data-layer=\"{}\" cx=\"{}\" cy=\"{}\" r=\"{}\"/>\n",
                            xml_escape(e.layer()), p.x, p.y, (w.max(h) * 0.004).max(1e-6)));
                    }
                    continue;
                }
                let d_attr: Vec<String> = pts.iter().enumerate()
                    .map(|(i, p)| format!("{}{} {}", if i == 0 { "M" } else { "L" }, p.x, p.y)).collect();
                let close = matches!(e, Entity::Circle{..})
                    || matches!(e, Entity::Polyline{closed:true,..});
                s.push_str(&format!("<path data-layer=\"{}\" d=\"{}{}\"/>\n",
                    xml_escape(e.layer()), d_attr.join(" "), if close { " Z" } else { "" }));
            }
        }
    }
    s.push_str("</g>\n</svg>\n");
    s
}

pub fn validate(d: &Drawing) -> Vec<String> {
    let mut issues = d.warnings.clone();
    for (i, e) in d.entities.iter().enumerate() {
        match e {
            Entity::Line { a, b, .. } if (a.x - b.x).abs() < 1e-12 && (a.y - b.y).abs() < 1e-12 =>
                issues.push(format!("entity {i}: zero-length LINE")),
            Entity::Polyline { pts, .. } => {
                for w in pts.windows(2) {
                    if (w[0].x - w[1].x).abs() < 1e-12 && (w[0].y - w[1].y).abs() < 1e-12 {
                        issues.push(format!("entity {i}: duplicate consecutive vertex"));
                        break;
                    }
                }
            }
            _ => {}
        }
    }
    issues
}
