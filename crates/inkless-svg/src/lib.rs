//! SVG-native, Inkscape-aware DOM, pure-Rust XML parser, CSS/style resolver,
//! bounding-box query engine, serializers, and spatial/accessibility linter for `inkless`.
//!
//! Built strictly on Rust `std`, `inkless-geom`, and `inkless-font` with zero external crates.

pub mod color;
pub mod dom;
pub mod lint;
pub mod serialize;
pub mod style;
pub mod xml;

pub use color::Color;
pub use dom::{
    element_to_path, layout_text_runs, Document, Element, ElementGeom, FilterDef, FilterPrimitive,
    GradientDef, GradientStop, GradientUnits, Node, PositionedTextRun,
};
pub use lint::{LintIssue, LintSeverity};
pub use serialize::SvgFormat;
pub use style::{
    format_inline_style, parse_css_rules, parse_inline_style, parse_svg_length,
    parse_svg_length_with_ref, parse_url_id, CssRule, CssSelector, FillRule, Paint, ResolvedStyle,
    Style,
};
pub use xml::{escape_xml_attr, escape_xml_text, parse_xml, unescape_xml};

pub use inkless_font::{FontFamily, TextAnchor};
pub use inkless_geom::{LineCap, LineJoin, Path, Point, Rect, Transform};

#[cfg(test)]
mod integration_tests {
    use super::*;

    #[test]
    fn document_new_mutate_roundtrip_and_canvas_fit() {
        let mut doc = Document::new(800.0, 600.0);
        assert_eq!(doc.width(), 800.0);
        assert_eq!(doc.height(), 600.0);
        assert_eq!(doc.view_box(), Rect::from_xywh(0.0, 0.0, 800.0, 600.0));

        let mut layer = Element::new("g");
        layer.set_id("layer1");
        layer.set_attr("inkscape:groupmode", "layer");
        layer.set_attr("inkscape:label", "Art");

        let mut rect = Element::new("rect");
        rect.set_id("box1");
        rect.set_attr("x", "50");
        rect.set_attr("y", "60");
        rect.set_attr("width", "100");
        rect.set_attr("height", "80");
        rect.set_style_prop("fill", "#224488");
        rect.set_style_prop("stroke", "#111111");
        rect.set_style_prop("stroke-width", "4");
        assert_eq!(rect.get_style_prop("fill").as_deref(), Some("#224488"));

        // Switch to inline style and verify set_style_prop updates inline style cleanly.
        rect.set_attr("style", "fill:#224488;stroke:#111111;stroke-width:4");
        rect.set_style_prop("fill", "#336699");
        assert_eq!(rect.get_style_prop("fill").as_deref(), Some("#336699"));
        assert!(rect.attr("fill").is_none());

        layer.push_child(rect);
        doc.root.push_child(layer);

        let drawing = doc.drawing_bbox();
        assert!(drawing.approx_eq(Rect::new(48.0, 58.0, 152.0, 142.0), 1e-9));

        doc.set_canvas(drawing.width(), drawing.height(), drawing);
        assert!((doc.width() - 104.0).abs() < 1e-9);
        assert!((doc.height() - 84.0).abs() < 1e-9);
        assert!(doc.view_box().approx_eq(drawing, 1e-9));

        let xml = doc.to_svg_string(SvgFormat::Inkscape);
        let parsed = Document::parse(&xml).unwrap();
        assert_eq!(parsed.layers(), vec![("layer1".into(), "Art".into())]);
        let queried = parsed.query_id("box1").unwrap();
        assert!(queried.visual_bbox.approx_eq(drawing, 1e-9));
        assert!(parsed.lint().is_empty());
    }

    #[test]
    fn large_text_wcag_threshold_and_tspan_geometry() {
        // #767676 on #ffffff has ratio ~4.54; #8c8c8c on #ffffff has ratio ~3.39:
        // passes for >= 24px large text (>= 3.0), fails for 16px body text (< 4.5).
        let svg = r##"<svg xmlns="http://www.w3.org/2000/svg" width="400" height="200" viewBox="0 0 400 200">
            <text id="big" x="20" y="60" font-size="24" fill="#8c8c8c">Large Title</text>
            <text id="small" x="20" y="120" font-size="16" fill="#8c8c8c">Small Body</text>
            <text id="multi" x="20" y="160" font-size="16" fill="#111111">
                <tspan x="20" dy="0">Line 1</tspan>
                <tspan x="20" dy="20">Line 2</tspan>
            </text>
        </svg>"##;

        let doc = Document::parse(svg).unwrap();
        let issues = doc.lint();
        assert!(!issues
            .iter()
            .any(|i| i.code == "LOW_CONTRAST" && i.element_id.as_deref() == Some("big")));
        assert!(issues
            .iter()
            .any(|i| i.code == "LOW_CONTRAST" && i.element_id.as_deref() == Some("small")));

        let multi = doc.query_id("multi").unwrap();
        assert!(multi.geom_bbox.height() > 20.0);
    }

    #[test]
    fn symbol_use_and_radial_gradient_and_color_matrix() {
        let svg = r##"<svg xmlns="http://www.w3.org/2000/svg" width="300" height="300" viewBox="0 0 300 300">
            <defs>
                <symbol id="badge" viewBox="0 0 10 10">
                    <rect x="0" y="0" width="10" height="10"/>
                </symbol>
                <radialGradient id="rg1" cx="50%" cy="50%" r="50%" fx="25%" fy="25%">
                    <stop offset="0" stop-color="white"/>
                    <stop offset="1" stop-color="navy"/>
                </radialGradient>
                <filter id="f1">
                    <feFlood flood-color="#ff0000" flood-opacity="0.5" result="fl"/>
                    <feColorMatrix type="luminanceToAlpha" in="SourceGraphic" result="lum"/>
                    <feComposite operator="in" in="fl" in2="lum" result="comp"/>
                </filter>
            </defs>
            <use id="u_badge" href="#badge" x="20" y="30" width="50" height="40" fill="url(#rg1)" filter="url(#f1)"/>
        </svg>"##;

        let doc = Document::parse(svg).unwrap();
        let u = doc.query_id("u_badge").unwrap();
        assert!(u
            .geom_bbox
            .approx_eq(Rect::new(20.0, 30.0, 70.0, 70.0), 1e-9));

        match doc.resolve_gradient("rg1").unwrap() {
            GradientDef::Radial {
                cx,
                cy,
                r,
                fx,
                fy,
                stops,
                ..
            } => {
                assert!((cx - 0.5).abs() < 1e-9);
                assert!((cy - 0.5).abs() < 1e-9);
                assert!((r - 0.5).abs() < 1e-9);
                assert!((fx - 0.25).abs() < 1e-9);
                assert!((fy - 0.25).abs() < 1e-9);
                assert_eq!(stops.len(), 2);
            }
            _ => panic!("expected radial gradient"),
        }

        let filter = doc.resolve_filter("f1").unwrap();
        assert_eq!(filter.primitives.len(), 3);
        assert!(matches!(
            filter.primitives[0],
            FilterPrimitive::Flood { .. }
        ));
        assert!(matches!(
            filter.primitives[1],
            FilterPrimitive::ColorMatrix { .. }
        ));
        assert!(matches!(
            &filter.primitives[2],
            FilterPrimitive::Composite { op, in1, in2, .. }
            if op == "in" && in1 == "fl" && in2 == "lum"
        ));

        assert!(doc.lint().is_empty());
    }

    #[test]
    fn all_shapes_element_to_path_and_cycle_safety() {
        let svg = r##"<svg xmlns="http://www.w3.org/2000/svg" width="500" height="500" viewBox="0 0 500 500">
            <defs>
                <linearGradient id="cycA" href="#cycB"/>
                <linearGradient id="cycB" href="#cycA"/>
            </defs>
            <g id="cycG">
                <use id="selfUse" href="#cycG"/>
            </g>
            <g color="#11aa22" visibility="hidden">
                <rect id="visRect" x="10" y="10" width="40" height="20" rx="5" fill="currentColor" visibility="visible"/>
                <rect id="hidRect" x="10" y="10" width="40" height="20"/>
            </g>
            <circle id="c1" cx="100" cy="100" r="20"/>
            <ellipse id="e1" cx="200" cy="100" rx="30" ry="15"/>
            <line id="l1" x1="10" y1="200" x2="110" y2="200" stroke="#000" stroke-width="2"/>
            <polyline id="pl1" points="0,0 20,10 40,0" fill="none" stroke="#000"/>
            <polygon id="pg1" points="10,10 50,10 30,50"/>
            <path id="p1" d="M 0 0 L 20 0 L 20 20 Z"/>
            <text id="tx1" x="10" y="300" font-size="20">Hi</text>
        </svg>"##;

        let doc = Document::parse(svg).unwrap();
        // Cyclic gradient and cyclic <use> must terminate safely.
        assert!(doc.resolve_gradient("cycA").is_some());
        let all = doc.query_all();
        assert!(all.iter().any(|g| g.id == "visRect"));
        assert!(!all.iter().any(|g| g.id == "hidRect"));

        let vis = doc.query_id("visRect").unwrap();
        assert_eq!(
            vis.resolved_style
                .resolve_paint_color(&vis.resolved_style.fill),
            Some(Color::rgb(0x11, 0xaa, 0x22))
        );

        let default_style = ResolvedStyle::default();
        for id in ["visRect", "c1", "e1", "l1", "pl1", "pg1", "p1", "tx1"] {
            let el = doc.find_by_id(id).unwrap();
            let path = element_to_path(el, &default_style).expect("path");
            assert!(!path.is_empty(), "empty path for {id}");
        }
    }

    #[test]
    fn xml_bom_single_quotes_and_entity_roundtrip() {
        let raw = "\u{FEFF}<svg xmlns='http://www.w3.org/2000/svg' width='100' height='100'><text id='t1' x='5' y='20' data-note='&quot;a&quot; &amp; &lt;b&gt;'>1 &lt; 2 &amp; 3 &gt; 0</text></svg>";
        let doc = Document::parse(raw).unwrap();
        let t1 = doc.find_by_id("t1").unwrap();
        assert_eq!(t1.attr("data-note"), Some("\"a\" & <b>"));
        assert_eq!(t1.text_content(), "1 < 2 & 3 > 0");

        let serialized = doc.to_svg_string(SvgFormat::Plain);
        let reparsed = Document::parse(&serialized).unwrap();
        let t1_rt = reparsed.find_by_id("t1").unwrap();
        assert_eq!(t1_rt.attr("data-note"), Some("\"a\" & <b>"));
        assert_eq!(t1_rt.text_content(), "1 < 2 & 3 > 0");
    }
}
