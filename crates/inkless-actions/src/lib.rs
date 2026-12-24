//! Headless Inkscape `--actions` execution engine, geometry queries, and transactional sessions
//! for `inkless` (pure Rust `std` + workspace crates only, zero external dependencies).

pub mod actions;
pub mod dom_ops;
pub mod library;
pub mod session;

pub use actions::{run_actions, ActionOutput};
pub use dom_ops::{
    apply_world_transform, break_apart_element_by_id, convert_all_text_to_paths,
    convert_element_to_path_in_place, duplicate_element_by_id, element_context, element_local_path,
    element_visual_bbox, element_world_path, fmt_coord, format_query_all, rewrite_element_as_path,
    selection_visual_bbox, set_element_world_path, ElementContext,
};
pub use library::{
    find_library_dir, find_library_entry, list_library_entries, load_library_svg,
    normalize_library_id, resolve_input_path, resolve_library_svg, strip_library_prefix,
    LibraryEntry,
};
pub use session::{ActionExportArea, ExportConfig, ExportFormat, ExportRequest, Session};

#[cfg(test)]
mod tests {
    use super::*;
    use inkless_geom::{Path, Rect};
    use inkless_svg::{Color, Document};

    fn sample_svg() -> &'static str {
        r##"<svg xmlns="http://www.w3.org/2000/svg"
            xmlns:inkscape="http://www.inkscape.org/namespaces/inkscape"
            width="400" height="300" viewBox="0 0 400 300">
            <g id="layer1" inkscape:groupmode="layer" inkscape:label="Main">
                <rect id="r1" class="box primary" x="20" y="30" width="80" height="60" fill="#2563eb"/>
                <rect id="r2" class="box" x="60" y="50" width="80" height="60" fill="#ef4444"/>
                <circle id="c1" class="dot" cx="250" cy="100" r="30" fill="#10b981"/>
                <text id="t1" x="20" y="200" font-size="24" fill="#111111">Hello</text>
            </g>
        </svg>"##
    }

    #[test]
    fn session_undo_redo_checkpoint_rollback_and_reset() {
        let mut session = Session::from_svg(sample_svg()).unwrap();
        assert_eq!(session.document().width(), 400.0);
        assert_eq!(session.document().height(), 300.0);

        session.checkpoint("initial");

        run_actions(
            &mut session,
            "select-by-id:r1; object-set-property:fill,#00ff00",
        )
        .unwrap();
        assert_eq!(
            session
                .document()
                .find_by_id("r1")
                .unwrap()
                .get_style_prop("fill")
                .as_deref(),
            Some("#00ff00")
        );

        run_actions(&mut session, "select-by-id:r2; delete").unwrap();
        assert!(session.document().find_by_id("r1").is_none());
        assert!(session.document().find_by_id("r2").is_none());

        assert!(session.undo());
        assert!(session.document().find_by_id("r1").is_some());
        assert!(session.document().find_by_id("r2").is_some());

        assert!(session.undo());
        assert_eq!(
            session
                .document()
                .find_by_id("r1")
                .unwrap()
                .get_style_prop("fill")
                .as_deref(),
            Some("#2563eb")
        );
        assert!(!session.undo());

        assert!(session.redo());
        assert_eq!(
            session
                .document()
                .find_by_id("r1")
                .unwrap()
                .get_style_prop("fill")
                .as_deref(),
            Some("#00ff00")
        );

        // Rollback to named checkpoint
        session.rollback("initial").unwrap();
        assert_eq!(
            session
                .document()
                .find_by_id("r1")
                .unwrap()
                .get_style_prop("fill")
                .as_deref(),
            Some("#2563eb")
        );
        assert!(session.rollback("missing").is_err());

        // Reset session
        session.reset(640.0, 480.0);
        assert_eq!(session.document().width(), 640.0);
        assert_eq!(session.document().height(), 480.0);
        assert!(session.selection().is_empty());
        assert_eq!(session.undo_depth(), 0);
    }

    #[test]
    fn selection_actions_work_properly() {
        let mut session = Session::from_svg(sample_svg()).unwrap();

        let out = run_actions(&mut session, "select-by-id:r1,c1; select-list").unwrap();
        assert_eq!(session.selection(), &["r1", "c1"]);
        assert_eq!(out.logs, vec!["r1", "c1"]);

        run_actions(&mut session, "select-invert").unwrap();
        assert_eq!(session.selection(), &["r2", "t1"]);

        run_actions(&mut session, "select-clear; select-by-class:box").unwrap();
        assert_eq!(session.selection(), &["r1", "r2"]);

        run_actions(&mut session, "select-clear; select-by-element:circle").unwrap();
        assert_eq!(session.selection(), &["c1"]);

        run_actions(&mut session, "select-all").unwrap();
        assert_eq!(session.selection(), &["r1", "r2", "c1", "t1"]);

        run_actions(&mut session, "select-all:layers").unwrap();
        assert_eq!(session.selection(), &["layer1"]);

        run_actions(&mut session, "select-all:all").unwrap();
        assert!(session.selection().contains(&"layer1".to_string()));
        assert!(session.selection().contains(&"r1".to_string()));
    }

    #[test]
    fn object_to_path_preserves_id_style_transform_for_shapes_and_text() {
        let svg = r##"<svg xmlns="http://www.w3.org/2000/svg" width="300" height="200" viewBox="0 0 300 200">
            <rect id="box1" x="10" y="20" width="80" height="40" rx="5" fill="#224488" transform="translate(5, 10)"/>
            <text id="lbl" x="20" y="120" font-size="24" fill="#111111" transform="translate(4, 0)">Hi!</text>
        </svg>"##;
        let mut session = Session::from_svg(svg).unwrap();
        let box_before = session.document().query_id("box1").unwrap().geom_bbox;
        let txt_before = session.document().query_id("lbl").unwrap().geom_bbox;

        run_actions(&mut session, "select-by-id:box1,lbl; object-to-path").unwrap();

        let box_el = session.document().find_by_id("box1").unwrap();
        assert_eq!(box_el.tag, "path");
        assert_eq!(box_el.get_style_prop("fill").as_deref(), Some("#224488"));
        assert_eq!(box_el.attr("transform"), Some("translate(5, 10)"));
        assert!(box_el.attr("x").is_none());
        let box_after = session.document().query_id("box1").unwrap().geom_bbox;
        assert!(box_before.approx_eq(box_after, 1e-2));

        let txt_el = session.document().find_by_id("lbl").unwrap();
        assert_eq!(txt_el.tag, "path");
        assert_eq!(txt_el.get_style_prop("fill").as_deref(), Some("#111111"));
        assert_eq!(txt_el.attr("transform"), Some("translate(4, 0)"));
        assert!(txt_el.children.is_empty());
        let txt_after = session.document().query_id("lbl").unwrap().geom_bbox;
        assert!(txt_before.approx_eq(txt_after, 1e-2));
    }

    #[test]
    fn path_booleans_combine_break_apart_simplify_reverse_inset_outset_and_stroke_to_path() {
        // Union
        let mut s = Session::from_svg(sample_svg()).unwrap();
        run_actions(&mut s, "select-by-id:r1,r2; path-union").unwrap();
        assert!(s.document().find_by_id("r1").is_some());
        assert!(s.document().find_by_id("r2").is_none());
        assert_eq!(s.selection(), &["r1"]);
        let union_bb = s.document().query_id("r1").unwrap().geom_bbox;
        assert!(union_bb.approx_eq(Rect::new(20.0, 30.0, 140.0, 110.0), 0.5));

        // Difference
        let mut s_diff = Session::from_svg(sample_svg()).unwrap();
        run_actions(&mut s_diff, "select-by-id:r1,r2; path-difference").unwrap();
        let d_path = Path::parse_svg(
            s_diff
                .document()
                .find_by_id("r1")
                .unwrap()
                .attr("d")
                .unwrap(),
        )
        .unwrap();
        // Area of r1 (80*60=4800) minus overlap ([60..100]x[50..90] = 40*40=1600) = 3200
        assert!(
            (d_path.area() - 3200.0).abs() < 5.0,
            "area={}",
            d_path.area()
        );

        // Intersection
        let mut s_int = Session::from_svg(sample_svg()).unwrap();
        run_actions(&mut s_int, "select-by-id:r1,r2; path-intersection").unwrap();
        let i_path = Path::parse_svg(
            s_int
                .document()
                .find_by_id("r1")
                .unwrap()
                .attr("d")
                .unwrap(),
        )
        .unwrap();
        assert!(
            (i_path.area() - 1600.0).abs() < 5.0,
            "area={}",
            i_path.area()
        );

        // Exclusion
        let mut s_xor = Session::from_svg(sample_svg()).unwrap();
        run_actions(&mut s_xor, "select-by-id:r1,r2; path-exclusion").unwrap();
        let x_path = Path::parse_svg(
            s_xor
                .document()
                .find_by_id("r1")
                .unwrap()
                .attr("d")
                .unwrap(),
        )
        .unwrap();
        // 4800 + 4800 - 2*1600 = 6400
        assert!(
            (x_path.area() - 6400.0).abs() < 10.0,
            "area={}",
            x_path.area()
        );

        // Combine + Break apart
        let mut s_cb = Session::from_svg(sample_svg()).unwrap();
        run_actions(&mut s_cb, "select-by-id:r1,c1; path-combine").unwrap();
        assert!(s_cb.document().find_by_id("c1").is_none());
        run_actions(&mut s_cb, "path-break-apart").unwrap();
        assert_eq!(s_cb.selection().len(), 2);

        // Inset / Outset / Reverse / Simplify
        let mut s_off = Session::from_svg(sample_svg()).unwrap();
        let orig_w = s_off.document().query_id("r1").unwrap().geom_bbox.width();
        run_actions(&mut s_off, "select-by-id:r1; path-outset:5").unwrap();
        let out_w = s_off.document().query_id("r1").unwrap().geom_bbox.width();
        assert!((out_w - (orig_w + 10.0)).abs() < 1.0, "out_w={out_w}");
        run_actions(&mut s_off, "path-inset:5; path-reverse; path-simplify:0.5").unwrap();
        let back_w = s_off.document().query_id("r1").unwrap().geom_bbox.width();
        assert!((back_w - orig_w).abs() < 2.0, "back_w={back_w}");

        // Stroke to path
        let line_svg = r##"<svg xmlns="http://www.w3.org/2000/svg" width="200" height="100" viewBox="0 0 200 100">
            <line id="ln" x1="20" y1="50" x2="120" y2="50" stroke="#ff0000" stroke-width="10"/>
        </svg>"##;
        let mut s_st = Session::from_svg(line_svg).unwrap();
        run_actions(&mut s_st, "select-by-id:ln; stroke-to-path").unwrap();
        let ln_el = s_st.document().find_by_id("ln").unwrap();
        assert_eq!(ln_el.tag, "path");
        assert_eq!(ln_el.get_style_prop("fill").as_deref(), Some("#ff0000"));
        assert_eq!(ln_el.get_style_prop("stroke").as_deref(), Some("none"));
        let bb = s_st.document().query_id("ln").unwrap().geom_bbox;
        assert!((bb.width() - 100.0).abs() < 1.0);
        assert!((bb.height() - 10.0).abs() < 1.0);
    }

    #[test]
    fn lpes_transforms_alignment_distribution_and_dom_mutations() {
        let mut s = Session::from_svg(sample_svg()).unwrap();
        run_actions(
            &mut s,
            "select-by-id:r1; lpe-fillet:8; lpe-chamfer:2; transform-translate:10,20",
        )
        .unwrap();
        let bb = s.document().query_id("r1").unwrap().geom_bbox;
        assert!((bb.min_x - 30.0).abs() < 1.0);
        assert!((bb.min_y - 50.0).abs() < 1.0);

        // Mirror LPE doubles width horizontally
        let mut s_mir = Session::from_svg(sample_svg()).unwrap();
        let w0 = s_mir.document().query_id("r1").unwrap().geom_bbox.width();
        run_actions(&mut s_mir, "select-by-id:r1; lpe-mirror:x").unwrap();
        let w1 = s_mir.document().query_id("r1").unwrap().geom_bbox.width();
        assert!((w1 - 2.0 * w0).abs() < 1.0, "w0={w0} w1={w1}");

        // Scale, rotate, flip, align to page center
        let mut s_tr = Session::from_svg(sample_svg()).unwrap();
        run_actions(
            &mut s_tr,
            "select-by-id:r1; transform-scale:2; transform-rotate:90; object-flip-horizontal; object-flip-vertical; object-align:hcenter,page; object-align:vcenter,page",
        )
        .unwrap();
        let c = s_tr.document().query_id("r1").unwrap().geom_bbox.center();
        assert!((c.x - 200.0).abs() < 1e-3, "cx={}", c.x);
        assert!((c.y - 150.0).abs() < 1e-3, "cy={}", c.y);

        // Distribute 3 boxes horizontally
        let dist_svg = r##"<svg xmlns="http://www.w3.org/2000/svg" width="400" height="100" viewBox="0 0 400 100">
            <rect id="a" x="0" y="10" width="20" height="20"/>
            <rect id="b" x="30" y="10" width="20" height="20"/>
            <rect id="c" x="180" y="10" width="20" height="20"/>
        </svg>"##;
        let mut s_dist = Session::from_svg(dist_svg).unwrap();
        run_actions(
            &mut s_dist,
            "select-by-id:a,b,c; object-distribute:horizontal",
        )
        .unwrap();
        let b_bb = s_dist.document().query_id("b").unwrap().geom_bbox;
        assert!((b_bb.min_x - 90.0).abs() < 1e-3, "b.min_x={}", b_bb.min_x);

        // Duplicate, set/remove attribute, fit-canvas-to-selection
        let mut s_dom = Session::from_svg(sample_svg()).unwrap();
        run_actions(
            &mut s_dom,
            "select-by-id:r1; object-set-attribute:data-tag,\"hero;1\"; duplicate; fit-canvas-to-selection",
        )
        .unwrap();
        let dup_id = s_dom.selection()[0].clone();
        assert_ne!(dup_id, "r1");
        assert_eq!(
            s_dom
                .document()
                .find_by_id(&dup_id)
                .unwrap()
                .attr("data-tag"),
            Some("hero;1")
        );
        run_actions(&mut s_dom, "object-remove-attribute:data-tag").unwrap();
        assert!(s_dom
            .document()
            .find_by_id(&dup_id)
            .unwrap()
            .attr("data-tag")
            .is_none());
        assert!((s_dom.document().width() - 80.0).abs() < 1e-3);
    }

    #[test]
    fn queries_export_requests_and_convert_all_text_to_paths() {
        let mut s = Session::from_svg(sample_svg()).unwrap();
        let out = run_actions(
            &mut s,
            "query-all; select-by-id:r1; query-x; query-y; query-width; query-height; \
             export-filename:out.png; export-type:png; export-area-drawing; export-dpi:150; \
             export-width:800; export-height:600; export-id:r1; export-id-only; \
             export-background:#ffffff; export-text-to-path; export-do; \
             export-plain-svg; export-area:10:20:110:120; export-filename:plain.svg; export-do",
        )
        .unwrap();

        assert!(out.queries.iter().any(|q| q == "r1,20,30,80,60"));
        let tail = &out.queries[out.queries.len() - 4..];
        assert_eq!(tail, &["20", "30", "80", "60"]);

        assert_eq!(out.exports.len(), 2);
        let e0 = &out.exports[0];
        assert_eq!(e0.filename.as_deref(), Some("out.png"));
        assert_eq!(e0.format, ExportFormat::Png);
        assert_eq!(e0.area, ActionExportArea::Drawing);
        assert_eq!(e0.dpi, 150.0);
        assert_eq!(e0.width, Some(800));
        assert_eq!(e0.height, Some(600));
        assert_eq!(e0.export_id.as_deref(), Some("r1"));
        assert!(e0.export_id_only);
        assert_eq!(e0.background, Some(Color::WHITE));
        assert!(e0.text_to_path);

        let e1 = &out.exports[1];
        assert_eq!(e1.filename.as_deref(), Some("plain.svg"));
        assert_eq!(e1.format, ExportFormat::PlainSvg);
        assert_eq!(
            e1.area,
            ActionExportArea::Custom(Rect::new(10.0, 20.0, 110.0, 120.0))
        );

        // convert_all_text_to_paths helper
        let mut doc = Document::parse(sample_svg()).unwrap();
        assert_eq!(doc.find_by_id("t1").unwrap().tag, "text");
        convert_all_text_to_paths(&mut doc);
        assert_eq!(doc.find_by_id("t1").unwrap().tag, "path");
        assert!(!doc.find_by_id("t1").unwrap().attr("d").unwrap().is_empty());
    }

    #[test]
    fn transformed_group_alignment_vertical_distribute_and_fit_canvas_to_drawing() {
        let svg = r##"<svg xmlns="http://www.w3.org/2000/svg" width="500" height="400" viewBox="0 0 500 400">
            <g id="shifted" transform="translate(100, 50)">
                <rect id="n1" x="0" y="0" width="40" height="20" fill="#111111"/>
                <rect id="n2" x="0" y="30" width="40" height="20" fill="#222222"/>
                <rect id="n3" x="0" y="180" width="40" height="20" fill="#333333"/>
            </g>
        </svg>"##;
        let mut s = Session::from_svg(svg).unwrap();
        run_actions(
            &mut s,
            "select-by-id:n1,n2,n3; object-distribute:vertical; select-clear; select-by-id:n1; object-align:left,page; fit-canvas-to-drawing",
        )
        .unwrap();

        let n1_bb = s.document().query_id("n1").unwrap().geom_bbox;
        let n2_bb = s.document().query_id("n2").unwrap().geom_bbox;
        let n3_bb = s.document().query_id("n3").unwrap().geom_bbox;
        // n1 aligned to page left (x = 0) despite parent translate(100, 50)
        assert!(n1_bb.min_x.abs() < 1e-3, "n1.min_x={}", n1_bb.min_x);
        // n2 vertically centered between n1 (y=50..70) and n3 (y=230..250) -> y=140..160
        assert!(
            (n2_bb.min_y - 140.0).abs() < 1e-3,
            "n2.min_y={}",
            n2_bb.min_y
        );
        assert!(
            (n3_bb.min_y - 230.0).abs() < 1e-3,
            "n3.min_y={}",
            n3_bb.min_y
        );
        // fit-canvas-to-drawing should shrink canvas height to 200 (y=50..250)
        assert!(
            (s.document().height() - 200.0).abs() < 1e-3,
            "h={}",
            s.document().height()
        );
    }
}
