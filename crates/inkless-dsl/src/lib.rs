//! Compact declarative and DOM-mutation vector DSL with spatial assertions for AI agents
//! (pure Rust `std` + workspace crates only, zero external dependencies).

pub mod ast;
pub mod eval;
pub mod lexer;
pub mod parser;

pub use ast::{BinOp, CallArg, Expr, Script, Span, Stmt, UnaryOp};
pub use eval::{eval_script, EvalOptions, EvalReport};
pub use parser::parse_script;

#[cfg(test)]
mod tests {
    use super::*;
    use inkless_actions::Session;
    use inkless_geom::Path;
    use inkless_svg::{Document, FilterPrimitive, GradientDef};

    #[test]
    fn greenfield_authoring_layers_swatches_gradients_shadows_and_assertions() {
        let mut session = Session::new(Document::new(100.0, 100.0));
        let script = r##"
            # Brand palette tokens
            swatch("primary", "#2563eb")
            swatch("accent", "#7c3aed")
            swatch("ink", "#0f172a")
            swatch("surface", "#ffffff")

            canvas(w=800, h=400, bg="$surface")

            linear_grad("hero_bg", x1=0, y1=0, x2=1, y2=0, stops=[(0, "$primary"), (1, "$accent")])
            radial_grad("orb_grad", cx=0.5, cy=0.5, r=0.5, stops=[(0, "#ffffff"), (1, "$primary")])

            layer("Background", id="layer_bg")
            card = rect(40, 40, 720, 320, rx=20)
                | fill("url(#hero_bg)")
                | shadow(dx=0, dy=6, blur=12, color="#00000044")
            header_bar = rect(60, 60, 680, 76, rx=12)
                | fill("$ink")

            layer("Foreground")
            badge = circle(40, at=(140, 220))
                | fill("url(#orb_grad)")
                | stroke("$surface", width=3, cap="round", join="round", dash=[6, 3])
                | blur(1.5)

            group("Icons")
            gem = star(260, 220, 32, 14, points=5) | fill("#facc15")
            hex = regpoly(360, 220, 28, sides=6) | fill("#38bdf8") | id("custom_hex")
            tri = polygon([(430, 245), (460, 195), (490, 245)]) | fill("#34d399")
            zig = polyline([(520, 230), (540, 205), (560, 230)]) | stroke("#ffffff", width=3)
            sep = line(100, 310, 700, 310) | stroke("#ffffff", width=2) | opacity(0.6)
            ovl = ellipse(640, 220, 36, 20) | fill("#fb7185")
            end_group()

            title = text("Inkless Vector DSL", x=400, y=108, size=32, anchor="middle", bold=true)
                | fill("$surface")

            // Spatial & WCAG assertions
            assert canvas.w == 800 && canvas.h == 400
            assert bbox("card").w == 720 && bbox("card").h == 320
            assert inside("card", canvas), "card must stay inside canvas"
            assert inside("title", "header_bar"), "title must sit inside header bar"
            assert no_overlap("gem", "custom_hex"), "icons should not collide"
            assert contrast("$ink", "$surface") >= 10.0, "high contrast ink on white"
            assert contrast("$surface", "$primary") >= 4.5, "WCAG AA white on primary"
            assert lint_clean(), "generated document must have zero lint errors/warnings"
        "##;

        let report = eval_script(&mut session, script, EvalOptions { strict: true }).unwrap();
        assert_eq!(report.assertions_passed, 8);
        assert!(report.warnings.is_empty());
        assert!(
            report.lint_issues.is_empty(),
            "lint={:?}",
            report.lint_issues
        );

        let doc = session.document();
        assert_eq!(doc.width(), 800.0);
        assert_eq!(doc.height(), 400.0);
        assert_eq!(doc.layers().len(), 2);
        assert!(doc.find_by_id("card").is_some());
        assert!(doc.find_by_id("custom_hex").is_some());
        assert!(doc.find_by_id("hex").is_none()); // overridden by `| id("custom_hex")`
        assert!(matches!(
            doc.resolve_gradient("hero_bg"),
            Some(GradientDef::Linear { .. })
        ));
        assert!(matches!(
            doc.resolve_gradient("orb_grad"),
            Some(GradientDef::Radial { .. })
        ));

        // Verify shadow & blur filters were auto-generated in <defs>
        let card_filter = doc
            .find_by_id("card")
            .unwrap()
            .get_style_prop("filter")
            .unwrap();
        let shadow_id = inkless_svg::parse_url_id(&card_filter).unwrap();
        let shadow_def = doc.resolve_filter(&shadow_id).unwrap();
        assert!(matches!(
            shadow_def.primitives[0],
            FilterPrimitive::DropShadow { .. }
        ));

        let badge_filter = doc
            .find_by_id("badge")
            .unwrap()
            .get_style_prop("filter")
            .unwrap();
        let blur_id = inkless_svg::parse_url_id(&badge_filter).unwrap();
        let blur_def = doc.resolve_filter(&blur_id).unwrap();
        assert!(matches!(
            blur_def.primitives[0],
            FilterPrimitive::GaussianBlur { .. }
        ));

        // Entire script is a single undoable transaction on Session
        assert!(session.undo());
        assert_eq!(session.document().width(), 100.0);
    }

    #[test]
    fn booleans_inline_cleanup_and_all_lpes() {
        let mut session = Session::new(Document::new(400.0, 400.0));
        let script = r##"
            canvas(400, 400)

            // Inline tool shape in diff() must be deleted after boolean
            donut = rect(20, 20, 100, 100)
                | diff(circle(70, 70, 25))
                | fill("#2563eb")

            // Named tool shape in union() remains in document
            lobe = circle(260, 70, 30) | fill("#94a3b8")
            merged = rect(200, 40, 60, 60) | union("#lobe") | fill("#10b981")

            // Intersect & XOR
            inter = rect(20, 160, 80, 80) | intersect(rect(60, 160, 80, 80)) | fill("#f59e0b")
            excl = rect(200, 160, 60, 60) | xor(rect(230, 160, 60, 60)) | fill("#ef4444")

            // LPEs: fillet, chamfer, offset, simplify, mirror, stroke_to_path, powerstroke
            filleted = rect(20, 280, 60, 40) | fillet(8) | simplify(0.2) | fill("#6366f1")
            chamfered = rect(100, 280, 60, 40) | chamfer(6) | offset(2) | fill("#ec4899")
            mirrored = rect(190, 280, 30, 40) | mirror(axis="x", fuse=true) | fill("#14b8a6")
            stroked = line(280, 290, 360, 290) | stroke("#0f172a", width=10) | stroke_to_path()
            callig = path("M 280 340 L 360 340") | fill("none") | stroke("#0f172a", width=4) | powerstroke([(0, 2), (0.5, 10), (1, 2)])

            assert bbox("inter").w >= 39 && bbox("inter").w <= 41
            assert bbox("mirrored").w >= 58 && bbox("mirrored").w <= 62
            assert bbox("stroked").h >= 9 && bbox("stroked").h <= 11
            assert bbox("callig").h >= 9 && bbox("callig").h <= 11
        "##;

        let report = eval_script(&mut session, script, EvalOptions { strict: true }).unwrap();
        assert_eq!(report.assertions_passed, 4);

        let doc = session.document();
        // Only `lobe` (named) should still exist as <circle>; the inline circle in `donut` was cleaned up!
        assert_eq!(doc.ids_by_tag("circle"), vec!["lobe".to_string()]);

        // Donut area should be 100*100 - pi*25^2 ≈ 8036.5
        let donut_d = doc.find_by_id("donut").unwrap().attr("d").unwrap();
        let donut_area = Path::parse_svg(donut_d).unwrap().area();
        assert!(
            (donut_area - (10000.0 - std::f64::consts::PI * 625.0)).abs() < 60.0,
            "donut_area={donut_area}"
        );

        // Stroke-to-path moved stroke color to fill
        let stroked_el = doc.find_by_id("stroked").unwrap();
        assert_eq!(stroked_el.tag, "path");
        assert_eq!(
            stroked_el.get_style_prop("fill").as_deref(),
            Some("#0f172a")
        );
        assert_eq!(stroked_el.get_style_prop("stroke").as_deref(), Some("none"));
    }

    #[test]
    fn dom_surgery_align_duplicate_delete_and_fit_canvas() {
        let initial_svg = r##"<svg xmlns="http://www.w3.org/2000/svg" width="500" height="300" viewBox="0 0 500 300">
            <rect id="panel" class="card" x="50" y="50" width="200" height="100" fill="#e2e8f0"/>
            <text id="title" class="label" x="60" y="90" font-size="20" fill="#111111">Old</text>
            <circle id="obsolete" class="trash" cx="450" cy="250" r="20" fill="#999999"/>
        </svg>"##;

        let mut session = Session::from_svg(initial_svg).unwrap();
        let script = r##"
            select("#title") | fill("#1d4ed8") | translate(0, 10) | to_path()
            select(".card") | align(canvas, h="center", v="center") | set(data_role="main")
            cloned = duplicate("#panel", as="panel_shadow") | translate(8, 8) | opacity(0.3)
            delete(".trash")

            assert bbox("panel").cx == 250
            assert bbox("panel").cy == 150
            assert overlaps("panel", "panel_shadow")
            fit_canvas(pad=10)
        "##;

        let report = eval_script(&mut session, script, EvalOptions { strict: true }).unwrap();
        assert_eq!(report.assertions_passed, 3);
        assert!(report.modified_ids.contains(&"title".to_string()));
        assert!(report.modified_ids.contains(&"panel".to_string()));
        assert!(report.created_ids.contains(&"panel_shadow".to_string()));
        assert_eq!(report.deleted_ids, vec!["obsolete".to_string()]);

        let doc = session.document();
        assert!(doc.find_by_id("obsolete").is_none());
        assert_eq!(doc.find_by_id("title").unwrap().tag, "path");
        assert_eq!(
            doc.find_by_id("panel").unwrap().attr("data_role"),
            Some("main")
        );
        // After fit_canvas(pad=10), width shrunk from 500
        assert!(doc.width() < 400.0, "w={}", doc.width());
    }

    #[test]
    fn strict_assert_failure_rolls_back_session_with_diagnostics() {
        let initial_svg = r##"<svg xmlns="http://www.w3.org/2000/svg" width="200" height="200" viewBox="0 0 200 200">
            <rect id="orig" x="10" y="10" width="50" height="50" fill="#111111"/>
        </svg>"##;
        let mut session = Session::from_svg(initial_svg).unwrap();
        let snapshot_before = session.document().clone();

        let bad_script = r##"
            swatch("fg", "#aaaaaa")
            swatch("bg", "#ffffff")
            extra = rect(180, 10, 60, 40) | fill("#2563eb")
            assert contrast("$fg", "$bg") >= 4.5, "insufficient text contrast"
        "##;

        let err = eval_script(&mut session, bad_script, EvalOptions { strict: true }).unwrap_err();
        assert!(err.contains("insufficient text contrast"), "err={err}");
        assert!(err.contains("expected"), "err={err}");
        // Session must be rolled back completely to pre-eval snapshot!
        assert_eq!(session.document(), &snapshot_before);
        assert!(session.document().find_by_id("extra").is_none());
        assert_eq!(session.undo_depth(), 0);

        // Non-strict mode records warning without rolling back
        let report = eval_script(&mut session, bad_script, EvalOptions { strict: false }).unwrap();
        assert_eq!(report.warnings.len(), 1);
        assert!(session.document().find_by_id("extra").is_some());
    }

    #[test]
    fn rect_at_syntax_transforms_and_arithmetic_expressions() {
        let mut session = Session::new(Document::new(300.0, 200.0));
        let script = r##"
            canvas(300, 200)
            w = 80
            h = w / 2 + 10
            box = rect(w, h, at=(20, 30), rx=4) | fill("#0ea5e9") | scale(1.5) | rotate(0) | flip_x() | flip_y()
            assert bbox(box).w == 120
            assert bbox(box).h == 75
            assert !overlaps(box, rect(220, 140, 40, 40))
        "##;

        let report = eval_script(&mut session, script, EvalOptions { strict: true }).unwrap();
        assert_eq!(report.assertions_passed, 3);
    }

    #[test]
    fn align_to_element_with_padding_and_spatial_failure_diagnostics() {
        let mut session = Session::new(Document::new(400.0, 300.0));
        let script = r##"
            canvas(400, 300)
            frame = rect(50, 50, 200, 120) | fill("#f1f5f9")
            chip = rect(0, 0, 40, 20) | fill("#2563eb") | align("#frame", h="right", v="bottom", pad=10)
            assert bbox("chip").max_x == 240 && bbox("chip").max_y == 160
            assert inside("chip", "frame")
        "##;
        let report = eval_script(&mut session, script, EvalOptions { strict: true }).unwrap();
        assert_eq!(report.assertions_passed, 2);

        // Now verify strict rollback when `inside()` fails
        let snap = session.document().clone();
        let bad = r##"
            overflow = rect(350, 250, 100, 100) | fill("#ef4444")
            assert inside("overflow", canvas), "must fit on canvas"
        "##;
        let err = eval_script(&mut session, bad, EvalOptions { strict: true }).unwrap_err();
        assert!(err.contains("must fit on canvas"), "err={err}");
        assert!(err.contains("inside check failed"), "err={err}");
        assert_eq!(session.document(), &snap);
    }

    #[test]
    fn repeat_and_clip_pipe_operators() {
        let mut session = Session::new(Document::new(200.0, 200.0));
        let script = r##"
            canvas(200, 200)
            ticks = line(100, 20, 100, 32) | stroke("#0f172a", width=2) | repeat_radial(12, 100, 100)
            bars = rect(10, 10, 8, 8) | fill("#2563eb") | repeat_linear(4, 20, 0)
            masked = circle(100, 100, 60) | fill("#f59e0b") | clip(rect(50, 50, 100, 100))
            assert inside("masked", canvas)
        "##;
        let report = eval_script(&mut session, script, EvalOptions { strict: true }).unwrap();
        assert_eq!(report.assertions_passed, 1);
        // 12 radial ticks + 4 linear bars + 1 masked circle = 17 created drawable elements
        // (inline clip rect must be cleaned up from canvas and placed into <defs><clipPath>)
        assert_eq!(report.created_ids.len(), 17);
        let doc = session.document();
        let masked = doc.find_by_id("masked").unwrap();
        let clip_attr = masked.attr("clip-path").expect("clip-path must be set");
        assert!(clip_attr.starts_with("url(#__clip"));
        let clip_id = clip_attr.trim_start_matches("url(#").trim_end_matches(')');
        assert!(!doc.resolve_clip_paths(clip_id).is_empty());
    }

    #[test]
    fn rich_text_subscripts_and_superscripts_anchor_cleanly() {
        let mut session = Session::new(Document::new(400.0, 200.0));
        let script = r##"
            canvas(400, 200, bg="#0f172a")
            mid = text("HALT_{TM} · 2^{-n}", x=200, y=100, size=20, anchor="middle", bold=true) | fill("#f8fafc")
            end = text("EQ_{ROBP}", x=360, y=150, size=18, anchor="end") | fill("#f8fafc")
            assert inside("mid", canvas)
            assert inside("end", canvas)
        "##;
        let report = eval_script(&mut session, script, EvalOptions { strict: true }).unwrap();
        assert_eq!(report.assertions_passed, 2);

        let doc = session.document();
        let mid_el = doc.find_by_id("mid").unwrap();
        let tspans: Vec<_> = mid_el
            .child_elements()
            .filter(|e| e.tag == "tspan")
            .collect();
        assert_eq!(tspans.len(), 4);
        assert_eq!(tspans[0].text_content(), "HALT");
        assert_eq!(tspans[1].text_content(), "TM");
        assert_eq!(tspans[2].text_content(), " · 2");
        assert_eq!(tspans[3].text_content(), "-n");

        // Centered chunk bbox should sit symmetrically around x = 200.
        let mid_geom = doc.query_id("mid").unwrap();
        let cx = mid_geom.geom_bbox.center().x;
        assert!(
            (cx - 200.0).abs() < 3.0,
            "expected centered around 200, got cx={cx}"
        );

        // End-anchored chunk should terminate cleanly near x = 360.
        let end_geom = doc.query_id("end").unwrap();
        assert!(
            (end_geom.geom_bbox.max_x - 360.0).abs() < 3.0,
            "expected max_x near 360, got {}",
            end_geom.geom_bbox.max_x
        );
    }
}
