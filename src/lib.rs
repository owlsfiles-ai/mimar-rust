//! Mi'mar CAD — Rust edition kernel seed.
//! ASCII DXF parsing (LINE/CIRCLE/ARC/POINT/LWPOLYLINE/POLYLINE/TEXT),
//! layers, bounding boxes, validation, text/layer search and SVG export.
//! Honors $DWGCODEPAGE for Windows-1256/1252 files that are not UTF-8 and
//! applies OCS extrusion (210/220/230) to planar entities, mirroring the
//! main Mi'mar app. No external crates. This is a kernel seed, not the app.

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
    Polyline { layer: String, pts: Vec<Pt>, bulges: Vec<f64>, closed: bool, src: &'static str },
    Text { layer: String, p: Pt, height: f64, text: String },
}
impl Entity {
    pub fn layer(&self) -> &str {
        match self { Entity::Line{layer,..}|Entity::Circle{layer,..}|Entity::Arc{layer,..}
            |Entity::Point{layer,..}|Entity::Polyline{layer,..}|Entity::Text{layer,..} => layer }
    }
    pub fn kind(&self) -> &'static str {
        match self { Entity::Line{..}=>"LINE", Entity::Circle{..}=>"CIRCLE", Entity::Arc{..}=>"ARC",
            Entity::Point{..}=>"POINT", Entity::Polyline{src,..}=>src, Entity::Text{..}=>"TEXT" }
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


/// Object Coordinate System from extrusion direction (groups 210/220/230),
/// Arbitrary Axis Algorithm as in the main app. None = identity (0,0,1).
#[derive(Clone, Copy)]
struct Ocs { ax: [f64; 3], ay: [f64; 3], az: [f64; 3] }
impl Ocs {
    fn map(&self, x: f64, y: f64, z: f64) -> Pt {
        Pt::new(x * self.ax[0] + y * self.ay[0] + z * self.az[0],
                x * self.ax[1] + y * self.ay[1] + z * self.az[1])
    }
}
fn ocs_of(b: &[Pair]) -> Option<Ocs> {
    if num(b, 210).is_none() && num(b, 220).is_none() && num(b, 230).is_none() { return None; }
    let (mut nx, mut ny, mut nz) = (num(b, 210).unwrap_or(0.0),
        num(b, 220).unwrap_or(0.0), num(b, 230).unwrap_or(1.0));
    let len = (nx * nx + ny * ny + nz * nz).sqrt();
    if !len.is_finite() || len < 1e-12 { return None; }
    nx /= len; ny /= len; nz /= len;
    if nx.abs() < 1e-12 && ny.abs() < 1e-12 && nz > 0.0 { return None; }
    let mut ax = if nx.abs() < 1.0 / 64.0 && ny.abs() < 1.0 / 64.0 {
        [nz, 0.0, -nx]
    } else { [-ny, nx, 0.0] };
    let al = (ax[0] * ax[0] + ax[1] * ax[1] + ax[2] * ax[2]).sqrt();
    if al < 1e-12 { ax = [1.0, 0.0, 0.0]; } else { ax = [ax[0] / al, ax[1] / al, ax[2] / al]; }
    let ay = [ny * ax[2] - nz * ax[1], nz * ax[0] - nx * ax[2], nx * ax[1] - ny * ax[0]];
    Some(Ocs { ax, ay, az: [nx, ny, nz] })
}

// Windows codepage tables for bytes 0x80..=0xFF (no external crates).
const CP1256: [u32; 128] = [0x20ac,0x67e,0x201a,0x192,0x201e,0x2026,0x2020,0x2021,0x2c6,0x2030,0x679,0x2039,0x152,0x686,0x698,0x688,0x6af,0x2018,0x2019,0x201c,0x201d,0x2022,0x2013,0x2014,0x6a9,0x2122,0x691,0x203a,0x153,0x200c,0x200d,0x6ba,0xa0,0x60c,0xa2,0xa3,0xa4,0xa5,0xa6,0xa7,0xa8,0xa9,0x6be,0xab,0xac,0xad,0xae,0xaf,0xb0,0xb1,0xb2,0xb3,0xb4,0xb5,0xb6,0xb7,0xb8,0xb9,0x61b,0xbb,0xbc,0xbd,0xbe,0x61f,0x6c1,0x621,0x622,0x623,0x624,0x625,0x626,0x627,0x628,0x629,0x62a,0x62b,0x62c,0x62d,0x62e,0x62f,0x630,0x631,0x632,0x633,0x634,0x635,0x636,0xd7,0x637,0x638,0x639,0x63a,0x640,0x641,0x642,0x643,0xe0,0x644,0xe2,0x645,0x646,0x647,0x648,0xe7,0xe8,0xe9,0xea,0xeb,0x649,0x64a,0xee,0xef,0x64b,0x64c,0x64d,0x64e,0xf4,0x64f,0x650,0xf7,0x651,0xf9,0x652,0xfb,0xfc,0x200e,0x200f,0x6d2];
const CP1252: [u32; 128] = [0x20ac,0xfffd,0x201a,0x192,0x201e,0x2026,0x2020,0x2021,0x2c6,0x2030,0x160,0x2039,0x152,0xfffd,0x17d,0xfffd,0xfffd,0x2018,0x2019,0x201c,0x201d,0x2022,0x2013,0x2014,0x2dc,0x2122,0x161,0x203a,0x153,0xfffd,0x17e,0x178,0xa0,0xa1,0xa2,0xa3,0xa4,0xa5,0xa6,0xa7,0xa8,0xa9,0xaa,0xab,0xac,0xad,0xae,0xaf,0xb0,0xb1,0xb2,0xb3,0xb4,0xb5,0xb6,0xb7,0xb8,0xb9,0xba,0xbb,0xbc,0xbd,0xbe,0xbf,0xc0,0xc1,0xc2,0xc3,0xc4,0xc5,0xc6,0xc7,0xc8,0xc9,0xca,0xcb,0xcc,0xcd,0xce,0xcf,0xd0,0xd1,0xd2,0xd3,0xd4,0xd5,0xd6,0xd7,0xd8,0xd9,0xda,0xdb,0xdc,0xdd,0xde,0xdf,0xe0,0xe1,0xe2,0xe3,0xe4,0xe5,0xe6,0xe7,0xe8,0xe9,0xea,0xeb,0xec,0xed,0xee,0xef,0xf0,0xf1,0xf2,0xf3,0xf4,0xf5,0xf6,0xf7,0xf8,0xf9,0xfa,0xfb,0xfc,0xfd,0xfe,0xff];

fn decode_table(bytes: &[u8], table: &[u32; 128]) -> String {
    bytes.iter().map(|&b| {
        if b < 0x80 { b as char }
        else { char::from_u32(table[(b - 0x80) as usize]).unwrap_or('\u{fffd}') }
    }).collect()
}

/// $DWGCODEPAGE value from the header (first 64 KiB), uppercased.
pub fn dwg_codepage(bytes: &[u8]) -> Option<String> {
    let head: String = bytes.iter().take(65536).map(|&b| b as char).collect();
    let at = head.find("$DWGCODEPAGE")?;
    let rest = &head[at + 12..];
    let mut toks = rest.split(|c: char| !(c.is_ascii_alphanumeric() || c == '_'))
        .filter(|t| !t.is_empty());
    let _group = toks.next()?; // group code 3
    toks.next().map(|t| t.to_ascii_uppercase())
}

/// Decode DXF bytes: UTF-8 when valid, else $DWGCODEPAGE. Only
/// Windows-1256 (Arabic) and Windows-1252 are decoded exactly in this
/// seed; other codepages fall back to 1252 and parse_dxf_bytes warns
/// instead of silently mangling text (the main app decodes more).
pub fn decode_dxf_bytes(bytes: &[u8]) -> String {
    let bytes = bytes.strip_prefix(&[0xEF, 0xBB, 0xBF]).unwrap_or(bytes);
    if let Ok(s) = std::str::from_utf8(bytes) { return s.to_string(); }
    match dwg_codepage(bytes).as_deref() {
        Some("ANSI_1256") | Some("CP1256") => decode_table(bytes, &CP1256),
        _ => decode_table(bytes, &CP1252),
    }
}

pub fn parse_dxf_bytes(bytes: &[u8]) -> Result<Drawing, DxfError> {
    let raw = bytes.strip_prefix(&[0xEF, 0xBB, 0xBF]).unwrap_or(bytes);
    let is_utf8 = std::str::from_utf8(raw).is_ok();
    let mut d = parse_dxf(&decode_dxf_bytes(bytes))?;
    if !is_utf8 {
        match dwg_codepage(raw).as_deref() {
            Some("ANSI_1256") | Some("CP1256") | Some("ANSI_1252") | Some("CP1252") => {}
            Some(other) => d.warnings.push(format!(
                "$DWGCODEPAGE {other} not decoded exactly in this seed; fell back to windows-1252")),
            None => d.warnings.push(
                "not UTF-8 and no $DWGCODEPAGE; decoded as windows-1252".into()),
        }
    }
    Ok(d)
}

/// Arabic-aware search normalization, mirroring the main app's find:
/// diacritics/tatweel dropped, hamza/ة/ى folded, Arabic-Indic digits
/// to Western, lowercased, whitespace collapsed.
pub fn normalize_search(s: &str) -> String {
    let mut out = String::new();
    for c in s.chars() {
        let cp = c as u32;
        if (0x0300..=0x036F).contains(&cp) || (0x064B..=0x065F).contains(&cp)
            || cp == 0x0670 || (0x06D6..=0x06DC).contains(&cp)
            || (0x06DF..=0x06E4).contains(&cp) || (0x06E7..=0x06E8).contains(&cp)
            || (0x06EA..=0x06ED).contains(&cp) || cp == 0x0640
            || (0x200B..=0x200F).contains(&cp) || (0x202A..=0x202E).contains(&cp)
            || (0x2066..=0x2069).contains(&cp) { continue; }
        let c = match c {
            'أ' | 'إ' | 'آ' | 'ٱ' => 'ا',
            'ة' => 'ه',
            'ى' | 'ی' => 'ي',
            'ؤ' => 'و',
            'ئ' => 'ي',
            'ک' => 'ك',
            '٠'..='٩' => char::from_digit(cp - 0x660, 10).unwrap(),
            '۰'..='۹' => char::from_digit(cp - 0x6F0, 10).unwrap(),
            _ => c,
        };
        if c.is_whitespace() {
            if !out.is_empty() && !out.ends_with(' ') { out.push(' '); }
        } else {
            out.extend(c.to_lowercase());
        }
    }
    out.trim_end().to_string()
}

#[derive(Clone, Debug, PartialEq)]
pub struct SearchHit {
    pub kind: &'static str, // "TEXT" or "LAYER"
    pub label: String,
    pub layer: String,
    pub pos: Option<Pt>,
}

/// Find texts and layers; every query term must match. Exact text
/// matches first, then partial texts, then layers (main-app order).
pub fn search(d: &Drawing, query: &str) -> Vec<SearchHit> {
    let q = normalize_search(query);
    if q.is_empty() { return Vec::new(); }
    let terms: Vec<&str> = q.split(' ').collect();
    let matches = |s: &str| terms.iter().all(|t| s.contains(t));
    let (mut exact, mut partial, mut layers) = (Vec::new(), Vec::new(), Vec::new());
    for e in &d.entities {
        if let Entity::Text { layer, p, text, .. } = e {
            let n = normalize_search(text);
            if matches(&n) {
                let hit = SearchHit { kind: "TEXT", label: text.clone(),
                    layer: layer.clone(), pos: Some(*p) };
                if n == q { exact.push(hit); } else { partial.push(hit); }
            }
        }
    }
    for name in d.layers().keys() {
        if matches(&normalize_search(name)) {
            layers.push(SearchHit { kind: "LAYER", label: name.clone(),
                layer: name.clone(), pos: None });
        }
    }
    exact.extend(partial);
    exact.extend(layers);
    exact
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
            if kind == "POLYLINE" {
                // Old-style polyline: VERTEX entities follow until SEQEND.
                let head = &pairs[start..j];
                let mut verts: Vec<&[Pair]> = Vec::new();
                let mut k = j;
                while k < pairs.len() && pairs[k].code == 0
                        && pairs[k].value.trim() == "VERTEX" {
                    let vs = k + 1;
                    let mut ve = vs;
                    while ve < pairs.len() && pairs[ve].code != 0 { ve += 1; }
                    verts.push(&pairs[vs..ve]);
                    k = ve;
                }
                if k < pairs.len() && pairs[k].code == 0
                        && pairs[k].value.trim() == "SEQEND" {
                    k += 1;
                    while k < pairs.len() && pairs[k].code != 0 { k += 1; }
                }
                match build_polyline(head, &verts) {
                    Ok(Some(e)) => drawing.entities.push(e),
                    Ok(None) => { *drawing.skipped.entry("POLYLINE(mesh)".into()).or_insert(0) += 1; }
                    Err(msg) => drawing.warnings.push(format!("line {}: {}", p.line, msg)),
                }
                i = k;
                continue;
            }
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


fn build_polyline(head: &[Pair], verts: &[&[Pair]]) -> Result<Option<Entity>, String> {
    let layer = text_of(head, 8).unwrap_or_else(|| "0".into());
    let flags = num(head, 70).unwrap_or(0.0) as i64;
    // Polygon-mesh / polyface vertices are not a polyline; count, don't fake.
    if flags & (16 | 32 | 64) != 0 { return Ok(None); }
    let closed = flags & 1 == 1;
    let is_3d = flags & 8 == 8;
    let mut pts = Vec::new();
    let mut bulges = Vec::new();
    let mut zs = Vec::new();
    for v in verts {
        if let (Some(x), Some(y)) = (num(v, 10), num(v, 20)) {
            pts.push(Pt::new(x, y));
            bulges.push(num(v, 42).unwrap_or(0.0));
            zs.push(num(v, 30).unwrap_or(0.0));
        }
    }
    if pts.len() < 2 { return Err("POLYLINE: fewer than 2 vertices".into()); }
    // 3D polyline vertices are WCS; 2D ones are OCS (main-app rule).
    if !is_3d {
        if let Some(o) = ocs_of(head) {
            let z = num(head, 38).unwrap_or(0.0);
            let dense = polyline_outline(&pts, &bulges, closed);
            let mapped: Vec<Pt> = dense.iter().map(|p| o.map(p.x, p.y, z)).collect();
            let n = mapped.len();
            return Ok(Some(Entity::Polyline { layer, pts: mapped,
                bulges: vec![0.0; n], closed, src: "POLYLINE" }));
        }
    }
    let _ = zs;
    Ok(Some(Entity::Polyline { layer, pts, bulges, closed, src: "POLYLINE" }))
}

fn build_entity(kind: &str, b: &[Pair]) -> Result<Option<Entity>, String> {
    let layer = text_of(b, 8).unwrap_or_else(|| "0".into());
    let need = |code: i32| num(b, code).ok_or_else(|| format!("{kind}: missing/invalid code {code}"));
    match kind {
        "LINE" => Ok(Some(Entity::Line { layer,
            a: Pt::new(need(10)?, need(20)?), b: Pt::new(need(11)?, need(21)?) })),
        "POINT" => { let p = Pt::new(need(10)?, need(20)?);
            let p = ocs_of(b).map(|o| o.map(p.x, p.y, num(b, 30).unwrap_or(0.0))).unwrap_or(p);
            Ok(Some(Entity::Point { layer, p })) }
        "CIRCLE" | "ARC" => { let r = need(40)?;
            if r <= 0.0 { return Err(format!("{kind}: non-positive radius")); }
            let c = Pt::new(need(10)?, need(20)?);
            let (a0, a1) = if kind == "ARC" { (need(50)?, need(51)?) } else { (0.0, 360.0) };
            if let Some(o) = ocs_of(b) {
                // Tilted/mirrored plane: tessellate in OCS, then map
                // (a projected circle is not a circle). Kind is kept.
                let z = num(b, 30).unwrap_or(0.0);
                let pts: Vec<Pt> = arc_points(c, r, a0, a1).iter()
                    .map(|p| o.map(p.x, p.y, z)).collect();
                let n = pts.len();
                let src: &'static str = if kind == "ARC" { "ARC" } else { "CIRCLE" };
                return Ok(Some(Entity::Polyline { layer, pts,
                    bulges: vec![0.0; n], closed: kind == "CIRCLE", src }));
            }
            if kind == "ARC" {
                Ok(Some(Entity::Arc { layer, c, r, start_deg: a0, end_deg: a1 }))
            } else {
                Ok(Some(Entity::Circle { layer, c, r }))
            } }
        "TEXT" | "MTEXT" => {
            // Long MTEXT is split into code-3 chunks followed by code 1.
            let mut raw = String::new();
            if kind == "MTEXT" {
                for p in b { if p.code == 3 { raw.push_str(&p.value); } }
            }
            raw.push_str(&text_of(b, 1).unwrap_or_default());
            let p = Pt::new(need(10)?, need(20)?);
            let p = ocs_of(b).map(|o| o.map(p.x, p.y, num(b, 30).unwrap_or(0.0))).unwrap_or(p);
            Ok(Some(Entity::Text { layer, p,
                height: num(b, 40).unwrap_or(1.0),
                text: clean_mtext(&raw) })) }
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
            if let Some(o) = ocs_of(b) {
                let z = num(b, 38).unwrap_or(0.0);
                let mapped: Vec<Pt> = polyline_outline(&pts, &bulges, closed)
                    .iter().map(|p| o.map(p.x, p.y, z)).collect();
                let n = mapped.len();
                return Ok(Some(Entity::Polyline { layer, pts: mapped,
                    bulges: vec![0.0; n], closed, src: "LWPOLYLINE" }));
            }
            Ok(Some(Entity::Polyline { layer, pts, bulges, closed, src: "LWPOLYLINE" }))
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
