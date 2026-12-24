//! Zero-GPU 4×4 SSAA scanline rasterizer, pure-Rust SVG filter engine, PNG encoder,
//! vector PDF 1.4 exporter, and 2×2 visual audit sheet generator for `inkless`.
//!
//! Built strictly on Rust `std`, `inkless-geom`, `inkless-font`, and `inkless-svg`
//! with zero external crate dependencies.

pub mod audit;
pub mod canvas;
pub mod filter;
pub mod pdf;
pub mod png;
pub mod raster;

pub use audit::{render_audit_pixmap, render_audit_png};
pub use canvas::Pixmap;
pub use filter::{apply_filter, filter_margin_px, gaussian_blur};
pub use pdf::render_pdf;
pub use png::{encode_png, render_png};
pub use raster::{render_document, ExportArea, RenderOptions};

#[cfg(test)]
mod integration_tests {
    use super::*;
    use inkless_svg::{Color, Document, Rect};

    #[test]
    fn renders_shapes_gradients_clip_use_and_text() {
        let svg = r##"<svg xmlns="http://www.w3.org/2000/svg" width="200" height="200" viewBox="0 0 200 200">
            <defs>
                <linearGradient id="lg1" x1="0%" y1="0%" x2="100%" y2="0%">
                    <stop offset="0%" stop-color="#ff0000"/>
                    <stop offset="100%" stop-color="#0000ff"/>
                </linearGradient>
                <radialGradient id="rg1" cx="50%" cy="50%" r="50%">
                    <stop offset="0%" stop-color="#ffffff"/>
                    <stop offset="100%" stop-color="#00aa00"/>
                </radialGradient>
                <clipPath id="clipHalf">
                    <rect x="0" y="0" width="50" height="200"/>
                </clipPath>
                <g id="badge">
                    <circle cx="0" cy="0" r="15" fill="#ffaa00"/>
                </g>
            </defs>

            <!-- Linear gradient rect across top -->
            <rect id="gradRect" x="10" y="10" width="180" height="40" fill="url(#lg1)"/>

            <!-- Radial gradient circle in middle-right -->
            <circle id="radCirc" cx="150" cy="100" r="30" fill="url(#rg1)"/>

            <!-- Clipped purple rect: spans x=20..80, clipped at x=50 -->
            <rect id="clipped" x="20" y="70" width="60" height="50" fill="#8800aa" clip-path="url(#clipHalf)"/>

            <!-- <use> instance placed at (40, 160) -->
            <use id="u1" href="#badge" x="40" y="160"/>

            <!-- Text element in bottom-right -->
            <text id="lbl" x="100" y="175" font-size="24" fill="#111111">HI</text>
        </svg>"##;

        let doc = Document::parse(svg).unwrap();
        let pm = render_document(&doc, &RenderOptions::default()).unwrap();
        assert_eq!((pm.width, pm.height), (200, 200));

        // Linear gradient: left is red, middle is purple-ish, right is blue
        let left = pm.get_pixel(15, 30);
        let right = pm.get_pixel(185, 30);
        assert!(
            left.r > 230 && left.b < 30 && left.a == 255,
            "left={left:?}"
        );
        assert!(
            right.b > 230 && right.r < 30 && right.a == 255,
            "right={right:?}"
        );

        // Radial gradient: center is white, outer ring is greenish
        let r_center = pm.get_pixel(150, 100);
        let r_edge = pm.get_pixel(176, 100);
        assert!(r_center.r > 230 && r_center.g > 230 && r_center.b > 230);
        assert!(
            r_edge.g > r_edge.r + 50 && r_edge.a == 255,
            "r_edge={r_edge:?}"
        );

        // Clip path: inside x<50 is purple, outside x>55 is transparent
        let inside_clip = pm.get_pixel(35, 95);
        let outside_clip = pm.get_pixel(65, 95);
        assert_eq!(inside_clip, Color::rgb(0x88, 0x00, 0xaa));
        assert_eq!(outside_clip.a, 0);

        // <use> circle at (40, 160)
        let u_px = pm.get_pixel(40, 160);
        assert_eq!(u_px, Color::rgb(0xff, 0xaa, 0x00));

        // Text "HI" region should contain opaque dark glyph pixels
        let mut text_pixels = 0usize;
        for y in 150..180 {
            for x in 95..150 {
                let p = pm.get_pixel(x, y);
                if p.a > 128 && p.r < 40 && p.g < 40 && p.b < 40 {
                    text_pixels += 1;
                }
            }
        }
        assert!(
            text_pixels > 20,
            "expected rendered text pixels, got {text_pixels}"
        );
    }

    #[test]
    fn fill_rule_nonzero_vs_evenodd_and_strokes() {
        // Two concentric squares with same winding: NonZero fills center, EvenOdd cuts a hole!
        let svg = r##"<svg xmlns="http://www.w3.org/2000/svg" width="200" height="100" viewBox="0 0 200 100">
            <path d="M 10 10 L 90 10 L 90 90 L 10 90 Z M 30 30 L 70 30 L 70 70 L 30 70 Z"
                  fill="#0000ff" fill-rule="nonzero"/>
            <path d="M 110 10 L 190 10 L 190 90 L 110 90 Z M 130 30 L 170 30 L 170 70 L 130 70 Z"
                  fill="#00aa00" fill-rule="evenodd" stroke="#ff0000" stroke-width="6"/>
        </svg>"##;

        let doc = Document::parse(svg).unwrap();
        let pm = render_document(&doc, &RenderOptions::default()).unwrap();

        // NonZero center (50, 50) is filled blue
        assert_eq!(pm.get_pixel(50, 50), Color::BLUE);
        // EvenOdd center (150, 50) is hollow (transparent)
        assert_eq!(pm.get_pixel(150, 50).a, 0);
        // EvenOdd ring (120, 50) is filled green
        assert_eq!(pm.get_pixel(120, 50), Color::rgb(0x00, 0xaa, 0x00));
        // Red stroke on outer border (110, 50)
        assert_eq!(pm.get_pixel(110, 50), Color::RED);
    }

    #[test]
    fn svg_gaussian_blur_and_drop_shadow_filters() {
        let svg = r##"<svg xmlns="http://www.w3.org/2000/svg" width="200" height="100" viewBox="0 0 200 100">
            <defs>
                <filter id="blurF">
                    <feGaussianBlur stdDeviation="4"/>
                </filter>
                <filter id="shadowF">
                    <feDropShadow dx="6" dy="6" stdDeviation="3" flood-color="#000000" flood-opacity="0.8"/>
                </filter>
            </defs>
            <rect id="blurred" x="25" y="25" width="40" height="40" fill="#ff0000" filter="url(#blurF)"/>
            <rect id="shadowed" x="115" y="25" width="40" height="40" fill="#0066ff" filter="url(#shadowF)"/>
        </svg>"##;

        let doc = Document::parse(svg).unwrap();
        let pm = render_document(&doc, &RenderOptions::default()).unwrap();

        // Blurred rect should have smooth non-zero alpha outside its crisp x=25..65 boundary
        let halo = pm.get_pixel(21, 45);
        assert!(
            halo.a > 5 && halo.a < 230,
            "expected blurred halo, got {halo:?}"
        );
        assert!(
            halo.r > 200,
            "premultiplied blur should keep red vivid: {halo:?}"
        );

        // Drop shadow: original blue rect stays vivid blue, offset (158, 68) has dark shadow
        let body = pm.get_pixel(135, 45);
        assert_eq!(body, Color::rgb(0x00, 0x66, 0xff));
        let shadow = pm.get_pixel(158, 68);
        assert!(
            shadow.a > 20,
            "expected shadow alpha outside body, got {shadow:?}"
        );
        assert!(shadow.r < 20 && shadow.g < 20 && shadow.b < 20);
    }

    #[test]
    fn export_id_only_and_custom_area_and_group_opacity() {
        let svg = r##"<svg xmlns="http://www.w3.org/2000/svg" width="100" height="100" viewBox="0 0 100 100">
            <rect id="bg" x="0" y="0" width="100" height="100" fill="#ff0000"/>
            <g id="grp" opacity="0.5">
                <rect id="a" x="20" y="20" width="40" height="40" fill="#0000ff"/>
                <rect id="b" x="30" y="30" width="40" height="40" fill="#0000ff"/>
            </g>
        </svg>"##;

        let doc = Document::parse(svg).unwrap();

        // Group opacity must composite the group once at 0.5, so overlap (40,40) has same alpha as non-overlap (22,22)
        let opts_grp = RenderOptions {
            export_id: Some("grp".to_string()),
            export_id_only: true,
            ..Default::default()
        };
        let pm_grp = render_document(&doc, &opts_grp).unwrap();
        assert_eq!((pm_grp.width, pm_grp.height), (50, 50));
        // Background red should NOT be rendered because export_id_only = true!
        assert_eq!(pm_grp.get_pixel(48, 2).a, 0);
        // Overlap vs non-overlap inside group both have ~128 alpha (no double-blending!)
        let non_overlap = pm_grp.get_pixel(5, 5);
        let overlap = pm_grp.get_pixel(25, 25);
        assert!((non_overlap.a as i32 - 128).abs() <= 2);
        assert_eq!(non_overlap, overlap);

        // Custom area
        let opts_custom = RenderOptions {
            area: ExportArea::Custom(Rect::from_xywh(0.0, 0.0, 50.0, 50.0)),
            dpi: 192.0,
            ..Default::default()
        };
        let pm_custom = render_document(&doc, &opts_custom).unwrap();
        assert_eq!((pm_custom.width, pm_custom.height), (100, 100));
    }

    #[test]
    fn render_png_and_pdf_and_audit_sheet_end_to_end() {
        let svg = r##"<svg xmlns="http://www.w3.org/2000/svg" width="300" height="200" viewBox="0 0 300 200">
            <rect id="card" x="20" y="20" width="260" height="160" rx="12" fill="#f1f5f9" stroke="#334155" stroke-width="2"/>
            <circle id="dot" cx="80" cy="100" r="35" fill="#2563eb"/>
            <text id="title" x="140" y="95" font-size="22" fill="#0f172a">Inkless</text>
            <text id="lowc" x="140" y="130" font-size="14" fill="#d4d4d8">Low Contrast</text>
        </svg>"##;

        let doc = Document::parse(svg).unwrap();

        // 1. PNG
        let png_bytes = render_png(&doc, &RenderOptions::default()).unwrap();
        assert!(png_bytes.starts_with(&[137, 80, 78, 71, 13, 10, 26, 10]));

        // 2. PDF
        let pdf_bytes = render_pdf(&doc, &RenderOptions::default()).unwrap();
        assert!(pdf_bytes.starts_with(b"%PDF-1.4\n"));
        assert!(pdf_bytes.ends_with(b"%%EOF\n"));

        // 3. 2×2 Audit Sheet
        let audit_pm = render_audit_pixmap(&doc, 400).unwrap();
        assert_eq!((audit_pm.width, audit_pm.height), (400, 400));
        // Header strip at top-left should be dark slate (#1e293b)
        assert_eq!(audit_pm.get_pixel(2, 2), Color::rgb(30, 41, 59));
        // Divider line at x=200 should be slate (#334155)
        assert_eq!(audit_pm.get_pixel(200, 100), Color::rgb(51, 65, 85));

        let audit_png = render_audit_png(&doc, 400).unwrap();
        assert!(audit_png.starts_with(&[137, 80, 78, 71, 13, 10, 26, 10]));
        assert!(
            audit_png.len() < 150_000,
            "audit PNG unexpectedly large: {}",
            audit_png.len()
        );
    }

    #[test]
    fn user_space_gradients_focal_radial_gradient_stroke_symbol_and_chained_filter() {
        let svg = r##"<svg xmlns="http://www.w3.org/2000/svg" width="240" height="160" viewBox="0 0 240 160">
            <defs>
                <linearGradient id="usGrad" gradientUnits="userSpaceOnUse" x1="0" y1="0" x2="100" y2="0">
                    <stop offset="0" stop-color="#ff0000"/>
                    <stop offset="1" stop-color="#00ff00"/>
                </linearGradient>
                <radialGradient id="focalRad" cx="50%" cy="50%" r="50%" fx="25%" fy="50%">
                    <stop offset="0" stop-color="#ffffff"/>
                    <stop offset="1" stop-color="#0000ff"/>
                </radialGradient>
                <symbol id="symBox" viewBox="0 0 10 10">
                    <rect x="0" y="0" width="10" height="10" fill="#aa00cc"/>
                </symbol>
                <filter id="chainF">
                    <feGaussianBlur in="SourceAlpha" stdDeviation="2" result="b"/>
                    <feOffset in="b" dx="5" dy="5" result="off"/>
                    <feMerge>
                        <feMergeNode in="off"/>
                        <feMergeNode in="SourceGraphic"/>
                    </feMerge>
                </filter>
            </defs>

            <!-- Gradient stroke using userSpaceOnUse -->
            <line id="gline" x1="10" y1="20" x2="90" y2="20" stroke="url(#usGrad)" stroke-width="10"/>

            <!-- Off-center focal radial gradient -->
            <circle id="fcirc" cx="170" cy="40" r="30" fill="url(#focalRad)"/>

            <!-- <use> referencing <symbol> with viewBox scaling -->
            <use id="usym" href="#symBox" x="10" y="60" width="40" height="40"/>

            <!-- Chained filter (feGaussianBlur + feOffset + feMerge) -->
            <rect id="frect" x="80" y="70" width="40" height="40" fill="#00aa55" filter="url(#chainF)"/>

            <!-- Multi-tspan text with distinct colors -->
            <text id="ts" x="140" y="110" font-size="18">
                <tspan fill="#ff0000">R</tspan>
                <tspan dy="20" x="140" fill="#0000ff">B</tspan>
            </text>
        </svg>"##;

        let doc = Document::parse(svg).unwrap();
        let pm = render_document(&doc, &RenderOptions::default()).unwrap();

        // Gradient stroke: left end red-dominant, right end green-dominant
        let gl_l = pm.get_pixel(15, 20);
        let gl_r = pm.get_pixel(85, 20);
        assert!(gl_l.r > gl_l.g + 100 && gl_l.a == 255, "gl_l={gl_l:?}");
        assert!(gl_r.g > gl_r.r + 100 && gl_r.a == 255, "gl_r={gl_r:?}");

        // Off-center focal radial gradient: focal point at x=155 (25% of 140..200) is whiter than x=185
        let near_focal = pm.get_pixel(155, 40);
        let far_focal = pm.get_pixel(190, 40);
        assert!(
            near_focal.r > far_focal.r + 80,
            "near={near_focal:?} far={far_focal:?}"
        );

        // <use href="#symBox"> scaled to 40x40 at (10, 60)
        assert_eq!(pm.get_pixel(30, 80), Color::rgb(0xaa, 0x00, 0xcc));

        // Chained filter preserves green body and offsets dark blur shadow at (123, 113)
        assert_eq!(pm.get_pixel(100, 90), Color::rgb(0x00, 0xaa, 0x55));
        let sh = pm.get_pixel(123, 113);
        assert!(
            sh.a > 20 && sh.r < 10 && sh.g < 10 && sh.b < 10,
            "sh={sh:?}"
        );

        // Tspan colors: red pixels in upper row, blue pixels in lower row
        let mut saw_red = false;
        let mut saw_blue = false;
        for y in 92..114 {
            for x in 138..165 {
                let p = pm.get_pixel(x, y);
                if p.a > 128 && p.r > 200 && p.b < 50 {
                    saw_red = true;
                }
            }
        }
        for y in 114..136 {
            for x in 138..165 {
                let p = pm.get_pixel(x, y);
                if p.a > 128 && p.b > 200 && p.r < 50 {
                    saw_blue = true;
                }
            }
        }
        assert!(
            saw_red && saw_blue,
            "expected both red and blue tspan pixels"
        );

        // Wireframe and draw_bboxes modes succeed cleanly
        let wire = render_document(
            &doc,
            &RenderOptions {
                wireframe: true,
                background: Some(Color::WHITE),
                ..Default::default()
            },
        )
        .unwrap();
        assert_eq!((wire.width, wire.height), (240, 160));
        // Interior of scaled symbol rect (30, 80) is unfilled white in wireframe mode
        assert_eq!(wire.get_pixel(30, 80), Color::WHITE);

        let bboxes = render_document(
            &doc,
            &RenderOptions {
                draw_bboxes: true,
                background: Some(Color::WHITE),
                ..Default::default()
            },
        )
        .unwrap();
        assert_eq!((bboxes.width, bboxes.height), (240, 160));
    }

    #[test]
    fn ssaa_produces_smooth_antialiased_diagonal_edges() {
        let svg = r##"<svg xmlns="http://www.w3.org/2000/svg" width="100" height="100" viewBox="0 0 100 100">
            <polygon points="10,10 90,30 50,90" fill="#000000"/>
        </svg>"##;
        let doc = Document::parse(svg).unwrap();
        let pm = render_document(&doc, &RenderOptions::default()).unwrap();

        let mut partial_alpha_pixels = 0usize;
        for y in 0..100 {
            for x in 0..100 {
                let a = pm.get_pixel(x, y).a;
                if a > 0 && a < 255 {
                    partial_alpha_pixels += 1;
                }
            }
        }
        assert!(
            partial_alpha_pixels > 40,
            "expected smooth 4x4 SSAA partial-coverage edge pixels, got {partial_alpha_pixels}"
        );
    }
}
