use mimar::*;

fn dxf(body: &str) -> Drawing {
    parse_dxf(&format!("0\nSECTION\n2\nENTITIES\n{body}0\nENDSEC\n0\nEOF\n")).unwrap()
}

#[test]
fn parses_line_circle_arc_text_layers() {
    let d = dxf("0\nLINE\n8\nWALLS\n10\n0\n20\n0\n11\n10\n21\n6\n\
                 0\nCIRCLE\n8\nCOLUMNS\n10\n5\n20\n3\n40\n0.3\n\
                 0\nTEXT\n8\nLABELS\n10\n1\n20\n5\n40\n0.4\n1\nHello\n");
    assert_eq!(d.entities.len(), 3);
    assert_eq!(d.layers()["WALLS"], 1);
    let bb = d.bbox().unwrap();
    assert!((bb.max.x - 10.0).abs() < 1e-9 && (bb.max.y - 6.0).abs() < 1e-9);
}

#[test]
fn bulge_positive_semicircle_above_chord() {
    // ezdxf-verified convention: [(0,0),(20,0)] bulge +1 closed = D above.
    let pts = bulge_points(Pt::new(0.0, 0.0), Pt::new(20.0, 0.0), 1.0);
    let ymax = pts.iter().map(|p| p.y).fold(f64::MIN, f64::max);
    assert!((ymax - 10.0).abs() < 0.05, "ymax={ymax}");
    assert!(pts.iter().all(|p| p.y >= -1e-9));
}

#[test]
fn bulge_negative_semicircle_below_chord() {
    let pts = bulge_points(Pt::new(0.0, 0.0), Pt::new(20.0, 0.0), -1.0);
    let ymin = pts.iter().map(|p| p.y).fold(f64::MAX, f64::min);
    assert!((ymin + 10.0).abs() < 0.05, "ymin={ymin}");
}

#[test]
fn arc_wraps_past_zero_degrees() {
    let d = dxf("0\nARC\n8\n0\n10\n0\n20\n0\n40\n10\n50\n350\n51\n10\n");
    let bb = d.bbox().unwrap();
    // 20-degree arc on the right side: x near 10, y within about +-1.74
    assert!(bb.min.x > 9.8, "min.x={}", bb.min.x);
    assert!(bb.max.y < 1.8 && bb.min.y > -1.8);
}

#[test]
fn lwpolyline_bulge_and_closed() {
    let d = dxf("0\nLWPOLYLINE\n8\nW\n90\n2\n70\n1\n10\n0\n20\n0\n42\n1.0\n10\n20\n20\n0\n");
    assert_eq!(d.entities.len(), 1);
    let bb = d.bbox().unwrap();
    assert!((bb.max.y - 10.0).abs() < 0.05, "max.y={}", bb.max.y);
}

#[test]
fn nan_and_bad_radius_rejected_not_panicked() {
    let d = dxf("0\nCIRCLE\n8\n0\n10\nNaN\n20\n0\n40\n5\n\
                 0\nCIRCLE\n8\n0\n10\n0\n20\n0\n40\n-2\n\
                 0\nLINE\n8\n0\n10\n0\n20\n0\n11\n1\n21\n1\n");
    assert_eq!(d.entities.len(), 1);
    assert_eq!(d.warnings.len(), 2);
    assert!(!to_svg(&d).contains("NaN"));
}

#[test]
fn dwg_and_binary_dxf_rejected_clearly() {
    assert!(parse_dxf("AC1032 rest of dwg").is_err());
    assert!(parse_dxf("AutoCAD Binary DXF\r\n").is_err());
}

#[test]
fn svg_escapes_hostile_layer_and_text() {
    let d = dxf("0\nTEXT\n8\n</svg><script>alert(1)</script>\n10\n0\n20\n0\n40\n1\n1\nA & B <C>\n");
    let svg = to_svg(&d);
    assert!(!svg.contains("<script>"));
    assert!(svg.contains("&lt;script&gt;") && svg.contains("A &amp; B &lt;C&gt;"));
}

#[test]
fn mtext_codes_cleaned_arabic_kept() {
    assert_eq!(clean_mtext(r"{\fArial;مرحبا}\Pسطر\U+0645"), "مرحبا\nسطرم");
}

#[test]
fn negative_coordinates_bbox() {
    let d = dxf("0\nLINE\n8\n0\n10\n-50\n20\n-40\n11\n-10\n21\n-5\n");
    let bb = d.bbox().unwrap();
    assert_eq!((bb.min.x, bb.min.y, bb.max.x, bb.max.y), (-50.0, -40.0, -10.0, -5.0));
    assert!(to_svg(&d).contains("viewBox"));
}

#[test]
fn unsupported_entities_counted_not_silent() {
    let d = dxf("0\nHATCH\n8\n0\n10\n0\n20\n0\n0\nLINE\n8\n0\n10\n0\n20\n0\n11\n1\n21\n0\n");
    assert_eq!(d.skipped["HATCH"], 1);
    assert_eq!(d.entities.len(), 1);
}

#[test]
fn sample_room_parses() {
    let text = include_str!("../samples/room.dxf");
    let d = parse_dxf(text).unwrap();
    assert_eq!(d.entities.len(), 8);
    assert!(validate(&d).is_empty(), "{:?}", validate(&d));
}
