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


#[test]
fn old_polyline_vertex_bulge_honored() {
    // POLYLINE/VERTEX (pre-LWPOLYLINE) with bulge +1 on a closed chord:
    // same ezdxf-verified semicircle as LWPOLYLINE.
    let d = dxf("0\nPOLYLINE\n8\nW\n70\n1\n10\n0\n20\n0\n30\n0\n\
                 0\nVERTEX\n8\nW\n10\n0\n20\n0\n42\n1.0\n\
                 0\nVERTEX\n8\nW\n10\n20\n20\n0\n\
                 0\nSEQEND\n8\nW\n");
    assert_eq!(d.entities.len(), 1);
    assert_eq!(d.kinds()["POLYLINE"], 1);
    let bb = d.bbox().unwrap();
    assert!((bb.max.y - 10.0).abs() < 0.05, "max.y={}", bb.max.y);
    assert!(d.skipped.is_empty(), "{:?}", d.skipped);
}

#[test]
fn polyline_mesh_counted_not_faked() {
    let d = dxf("0\nPOLYLINE\n8\n0\n70\n16\n10\n0\n20\n0\n30\n0\n\
                 0\nVERTEX\n8\n0\n10\n0\n20\n0\n0\nVERTEX\n8\n0\n10\n1\n20\n0\n\
                 0\nSEQEND\n8\n0\n");
    assert!(d.entities.is_empty());
    assert_eq!(d.skipped["POLYLINE(mesh)"], 1);
}

#[test]
fn ocs_mirror_circle_and_text() {
    // Extrusion (0,0,-1): OCS x flips. Circle centre (10,0) r5 -> x -15..-5.
    let d = dxf("0\nCIRCLE\n8\n0\n10\n10\n20\n0\n30\n0\n40\n5\n210\n0\n220\n0\n230\n-1\n\
                 0\nTEXT\n8\n0\n10\n10\n20\n2\n30\n0\n40\n1\n1\nHi\n210\n0\n220\n0\n230\n-1\n");
    let bb = d.bbox().unwrap();
    assert!((bb.min.x + 15.0).abs() < 0.05 && (bb.max.x + 5.0).abs() < 0.05, "{bb:?}");
    assert_eq!(d.kinds()["CIRCLE"], 1);
    let hits = search(&d, "hi");
    assert_eq!(hits[0].pos, Some(Pt::new(-10.0, 2.0)));
}

#[test]
fn ocs_lwpolyline_bulge_mirrored_not_flattened_wrong() {
    let d = dxf("0\nLWPOLYLINE\n8\n0\n90\n2\n70\n0\n10\n0\n20\n0\n42\n1.0\n10\n20\n20\n0\n\
                 210\n0\n220\n0\n230\n-1\n");
    let bb = d.bbox().unwrap();
    assert!((bb.min.x + 20.0).abs() < 0.05 && bb.max.x.abs() < 0.05, "{bb:?}");
    assert!((bb.max.y - 10.0).abs() < 0.05, "max.y={}", bb.max.y);
}

#[test]
fn dwgcodepage_windows1256_arabic_text_and_search() {
    // "غرفة" in windows-1256 bytes, layer "الأبواب" likewise.
    let mut bytes = Vec::new();
    bytes.extend_from_slice(b"0\nSECTION\n2\nHEADER\n9\n$DWGCODEPAGE\n3\nANSI_1256\n0\nENDSEC\n\
        0\nSECTION\n2\nENTITIES\n0\nTEXT\n8\n");
    bytes.extend_from_slice(&[199, 225, 195, 200, 230, 199, 200]); // الأبواب
    bytes.extend_from_slice(b"\n10\n1\n20\n2\n40\n1\n1\n");
    bytes.extend_from_slice(&[219, 209, 221, 201]); // غرفة
    bytes.extend_from_slice(b"\n0\nENDSEC\n0\nEOF\n");
    let d = parse_dxf_bytes(&bytes).unwrap();
    assert!(d.warnings.is_empty(), "{:?}", d.warnings);
    // ة/ه folding: searching غرفه finds غرفة; hamza folding finds layer.
    let hits = search(&d, "غرفه");
    assert_eq!(hits.len(), 1);
    assert_eq!(hits[0].label, "غرفة");
    let hits = search(&d, "الابواب");
    assert_eq!(hits[0].kind, "LAYER");
    assert_eq!(hits[0].label, "الأبواب");
}

#[test]
fn utf8_wins_over_codepage_and_unknown_codepage_warns() {
    let ok = parse_dxf_bytes("0\nSECTION\n2\nENTITIES\n0\nTEXT\n8\n0\n10\n0\n20\n0\n40\n1\n1\nغرفة\n0\nENDSEC\n".as_bytes()).unwrap();
    assert_eq!(search(&ok, "غرفة")[0].label, "غرفة");
    let mut bytes = Vec::new();
    bytes.extend_from_slice(b"0\nSECTION\n2\nHEADER\n9\n$DWGCODEPAGE\n3\nANSI_1251\n0\nENDSEC\n\
        0\nSECTION\n2\nENTITIES\n0\nTEXT\n8\n0\n10\n0\n20\n0\n40\n1\n1\n");
    bytes.extend_from_slice(&[0xC0, 0xC1]);
    bytes.extend_from_slice(b"\n0\nENDSEC\n");
    let d = parse_dxf_bytes(&bytes).unwrap();
    assert!(d.warnings.iter().any(|w| w.contains("ANSI_1251")), "{:?}", d.warnings);
}

#[test]
fn search_exact_first_terms_and_layers() {
    let d = dxf("0\nTEXT\n8\nROOMS\n10\n0\n20\n0\n40\n1\n1\nKitchen sink\n\
                 0\nTEXT\n8\nROOMS\n10\n5\n20\n0\n40\n1\n1\nKitchen\n\
                 0\nLINE\n8\nKITCHEN-WALLS\n10\n0\n20\n0\n11\n1\n21\n0\n");
    let hits = search(&d, "kitchen");
    assert_eq!(hits[0].label, "Kitchen"); // exact before partial
    assert_eq!(hits[1].label, "Kitchen sink");
    assert_eq!(hits[2].kind, "LAYER");
    assert_eq!(search(&d, "kitchen sink").len(), 1); // all terms must match
    assert!(search(&d, "  ").is_empty());
    assert_eq!(normalize_search("الأَبْواب ٣"), "الابواب 3");
}

#[test]
fn mtext_code3_chunks_joined() {
    let d = dxf("0\nMTEXT\n8\n0\n10\n0\n20\n0\n40\n1\n3\nFirst part \n3\nsecond \n1\nthird\n");
    assert_eq!(search(&d, "second third").len(), 1);
}
