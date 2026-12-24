# `inkless`

**A compact, zero-dependency pure-Rust headless Inkscape engine built for AI agents — SVG-native DOM surgery, drop-in Inkscape `--actions` & `--query-all`, path booleans, LPEs, SVG filters, PNG/PDF/SVG export, visual audit sheets, and a 4-tool MCP server in a 1.31 MB binary.**

<p align="center">
  <img src="examples/01_celestial_astrolabe.png" alt="Celestial Astrolabe — Rendered in Pure Rust by inkless" width="48%" />
  <img src="examples/04_tiffany_lotus_rose.png" alt="Tiffany Lotus Rose — Rendered in Pure Rust by inkless" width="48%" />
</p>

`inkless` replaces headless Inkscape's 140+ MB GTK/Cairo/Pango/Poppler/lib2geom desktop stack with a single **1.31 MB pure-Rust binary** (**0 external crate dependencies**, **0 system fonts**, **0 GPU**). It is built specifically for AI agents and automated pipelines that need fast, deterministic SVG creation, surgical editing of existing Inkscape documents, exact bounding-box queries, spatial/WCAG lint, and instant visual feedback.

---

## Visual Showcase Gallery

Every example in [`examples/`](examples/README.md) pairs its `.ink` (or `.svg`) source directly with its rendered `.png` output — all produced deterministically by `inkless` with zero external crates:

| Mechanical Chronometer Caliber ([`03_mechanical_chronometer.ink`](examples/03_mechanical_chronometer.ink)) | Alpenglow Alpine Poster ([`02_alpine_twilight_poster.ink`](examples/02_alpine_twilight_poster.ink)) |
|---|---|
| <img src="examples/03_mechanical_chronometer.png" alt="Mechanical Chronometer Caliber" width="100%" /> | <img src="examples/02_alpine_twilight_poster.png" alt="Alpenglow Alpine Twilight Poster" width="82%" /> |

### Existing Inkscape SVG DOM Surgery (Before → After)
Non-destructive surgical editing on an existing multi-layer Inkscape document ([`05_inkscape_source.svg`](examples/05_inkscape_source.svg) + [`05_inkscape_dom_surgery.ink`](examples/05_inkscape_dom_surgery.ink)) — preserving `inkscape:groupmode="layer"`, `<style>` CSS, `<defs>`, and filters while fusing geometry via booleans, applying `fillet` & `powerstroke` LPEs, and asserting WCAG contrast:

| Before (`05_inkscape_source.svg`) | After (`05_inkscape_dom_surgery.ink`) |
|---|---|
| <img src="examples/05_inkscape_before.png" alt="Before Inkscape DOM Surgery" width="100%" /> | <img src="examples/05_inkscape_after.png" alt="After Inkscape DOM Surgery" width="100%" /> |

### Base SVG Library: Authoritative Maps & Templates ([`library/`](library/README.md))
Build choropleths, atlases, and annotated graphics directly on top of curated, semantically tagged base SVGs with one line (`use_base("maps/india_political")` or `library:maps/india_political`). Starting with the official **Survey of India 1:16M** Political Map of India (all 28 States + 8 Union Territories tagged with ISO 3166-2:IN IDs `IN-AN`..`IN-WB`), styled and labeled via [`06_india_political_map.ink`](examples/06_india_political_map.ink):

<p align="center">
  <img src="examples/06_india_political_map.png" alt="Political Map of India — Official Survey of India 1:16M Base SVG Styled with inkless" width="66%" />
</p>

### 2×2 Diagnostic Visual Audit Sheet (`--audit`)
Built-in 4-quadrant visual verification (Rendered, Wireframe, Bounds & IDs, Lint Heatmap) for vision-capable AI agents ([`01_celestial_astrolabe_audit.png`](examples/01_celestial_astrolabe_audit.png)):

<p align="center">
  <img src="examples/01_celestial_astrolabe_audit.png" alt="Celestial Astrolabe 2x2 Visual Audit Sheet" width="76%" />
</p>

See [`examples/README.md`](examples/README.md) and [`library/README.md`](library/README.md) for the full gallery, catalog, and exact reproduction commands.

---

## Benchmarks vs. Headless Inkscape

Measured head-to-head on Linux x86\_64 (median of 7 cold starts, exact per-process peak RSS via `os.wait4`, reproducible with `python3 bench/run_bench.py`) against **Inkscape 1.2.2** on [`bench/fixtures/inkscape_bench.svg`](bench/fixtures/inkscape_bench.svg) (600×400 Inkscape SVG with layers, CSS classes, linear gradient, `feDropShadow` filter, shapes, and text):

| Task | Headless Inkscape 1.2.2 | **`inkless` v0.1.0** | Speedup | Inkscape RSS | **`inkless` RSS** | RAM Saved |
|---|---:|---:|---:|---:|---:|---:|
| **SVG → Plain SVG (`--export-plain-svg`)** | 475.4 ms | **3.9 ms** | **122.5×** | 77.4 MB | **12.1 MB** | **6.4×** |
| **Geometry Query (`--query-all`)** | 455.1 ms | **4.9 ms** | **93.1×** | 77.2 MB | **12.1 MB** | **6.4×** |
| **SVG → Vector PDF** | 477.9 ms | **6.6 ms** | **72.8×** | 79.2 MB | **12.1 MB** | **6.5×** |
| **Text to Path (`--export-text-to-path`)** | 519.8 ms | **7.9 ms** | **66.1×** | 77.7 MB | **12.1 MB** | **6.4×** |
| **Actions: Boolean Union + Drawing PNG** | 2,577.7 ms | **76.2 ms** | **33.8×** | 112.9 MB | **12.2 MB** | **9.2×** |
| **SVG → PNG (600×400 + gradient + shadow)** | 489.7 ms | **67.8 ms** | **7.2×** | 78.0 MB | **12.1 MB** | **6.4×** |
| **Multi-Export (PNG + PDF + Plain SVG)** | 548.1 ms | **81.4 ms** | **6.7×** | 79.4 MB | **12.1 MB** | **6.5×** |
| **Footprint (Binary + Shared Libs)** | 140.9 MB (149 `.so`s) | **1.31 MB** (0 crates) | **107× smaller** | — | — | — |
| **Token Budget (4-Piece Showcase Suite)** | ~37,105 raw SVG tokens | **~7,652 DSL tokens** | **4.8× fewer** (up to **5.9×**) | — | — | — |
| **MCP Tool Schema Budget** | — | **4 tools / 2,655 B** | ~660 tokens | — | — | — |

Raw machine-readable results live in [`bench/results.json`](bench/results.json).

---

## Key Features

- **Drop-In Headless Inkscape CLI & `--actions` Engine:**
  - Supports `--export-filename` / `-o`, `--export-type=png,pdf,svg`, `--export-plain-svg`, `--export-optimized-svg`, `--export-area-page`, `--export-area-drawing`, `--export-area=x0:y0:x1:y1`, `--export-id`, `--export-id-only`, `--export-dpi`, `--export-width`/`--export-height`, `--export-background`, `--export-text-to-path`, `--batch-process`, `--query-all` (`-S`), and `--query-id` + `-X/-Y/-W/-H`.
  - Runs semicolon-separated `--actions`: `select-by-id`, `select-by-class`, `select-by-element`, `select-all`, `object-to-path`, `path-union`, `path-difference`, `path-intersection`, `path-exclusion`, `path-combine`, `path-break-apart`, `path-simplify`, `path-reverse`, `path-inset`, `path-outset`, `stroke-to-path`, `object-align`, `object-distribute`, `object-flip-horizontal/vertical`, `transform-translate/scale/rotate`, `object-set-attribute/property`, `fit-canvas-to-drawing`, `lpe-fillet`, `lpe-chamfer`, `lpe-mirror`, and `export-do`.
- **SVG-Native & Inkscape-Aware DOM Round-Trip:**
  - Pure-Rust XML/SVG parser & serializer preserving `inkscape:groupmode="layer"`, `inkscape:label`, `sodipodi:namedview`, attribute order, `<style>` CSS rules (`.class`, `#id`, tag specificity), `<defs>`, linear & focal radial gradients, `<clipPath>`, `<filter>`, `<use>`/`<symbol>`, and exact 96-DPI unit handling (`px`, `mm`, `cm`, `in`, `pt`, `pc`).
  - Exact `--query-all` bounding boxes matching Inkscape's analytical Bezier extrema and stroke expansion.
- **Exact 2D Geometry Kernel, Booleans & LPEs (`inkless-geom`):**
  - Full SVG path parser (`M/L/H/V/C/S/Q/T/A/Z`, W3C F.6.5/F.6.6 elliptical arc conversion, compressed arc flags, scientific notation).
  - Deterministic planar-arrangement 2D booleans (`union`, `difference`, `intersection`, `exclusion`) handling holes, pinch vertices, T-junctions, and non-convex shapes.
  - Exact Minkowski `offset` (`inset`/`outset`), `stroke_to_path` (caps, joins, miter limit, dashes), Ramer-Douglas-Peucker `simplify`, and Inkscape Live Path Effects: `fillet`, `chamfer`, `mirror`, and `powerstroke`.
- **Zero-GPU 4×4 SSAA Renderer, SVG Filters & 2×2 Visual Audit Sheet (`inkless-render`):**
  - Anti-aliased 4×4 supersampled scanline rasterizer (`nonzero` & `evenodd`), solid/linear/radial gradients, `<clipPath>`, `<use>`, built-in pure-Rust geometric vector font (`inkless-font` — zero system fonts required!), and full SVG `<filter>` graph (`feGaussianBlur`, `feOffset`, `feDropShadow`, `feColorMatrix`, `feFlood`, `feComposite`, `feMerge`).
  - Pure-Rust LZ77 + Fixed-Huffman DEFLATE **PNG** encoder and **Vector PDF 1.4** exporter.
  - Built-in **2×2 Visual Audit Sheet** (`--audit audit.png`) combining Rendered, Wireframe, Bounds & IDs, and Lint Heatmap in one image for vision-capable agents.
- **Compact Agent DSL with Inline Spatial & WCAG Assertions (`inkless-dsl`):**
  - Author intricate symmetrical compositions (`repeat_radial`, `repeat_linear`, `clip`, focal gradients, `powerstroke`, booleans) or surgically edit existing Inkscape SVGs (`select("#shield_base") | fillet(14)`).
  - Transactional `--strict` mode automatically rolls back and exits with code `3` if any `assert inside(...)`, `assert no_overlap(...)`, `assert bbox(...)`, `assert contrast(...) >= 4.5`, or `assert lint_clean()` fails.
- **Deterministic Spatial & Accessibility Linter (`inkless lint`):**
  - Checks `OUT_OF_VIEWBOX`, `TEXT_OVERLAP`, `LOW_CONTRAST` (WCAG 2.1), `DEGENERATE_SHAPE`, `BROKEN_REF`, `UNREFERENCED_DEF`, and `DUPLICATE_ID`.
- **4-Tool Stdio MCP Server (`inkless mcp`):**
  - Pure-Rust JSON-RPC 2.0 server with **2,655-byte** tool schema (`eval`, `inspect`, `tx`, `export`), fused multi-format export, inline base64 PNG previews/audit sheets, transactional checkpoints, and `--root` path sandboxing.

---

## Quickstart

### Build from Source (Zero External Crates)

Requires Rust 1.75+ (tested on Rust 1.100):

```bash
git clone https://github.com/alhaad/inkless.git
cd inkless
cargo build --release --bin inkless
./target/release/inkless --version
```

### 1. Drop-In Headless Inkscape CLI

```bash
# Exact bounding-box query (matches Inkscape --query-all CSV format)
inkless examples/05_inkscape_source.svg --query-all

# Export Plain SVG (strips inkscape:/sodipodi: metadata)
inkless examples/05_inkscape_source.svg --export-plain-svg -o plain.svg

# Convert all <text> elements to filled <path> outlines
inkless examples/05_inkscape_source.svg --export-text-to-path -o paths.svg

# Run Inkscape --actions boolean difference and export drawing-area PNG
inkless examples/05_inkscape_source.svg --batch-process \
  --actions="select-by-id:planet_body,planet_cut;path-difference;export-area-drawing;export-filename:crescent.png;export-do"

# Single-pass multi-format export (PNG + PDF + Plain SVG + Audit Sheet)
inkless convert examples/05_inkscape_source.svg \
  -o out.png,out.pdf,plain.svg --plain --audit audit.png
```

### 2. Agent DSL: Authoring & Existing SVG Surgery

```bash
# Render the Celestial Astrolabe with strict assertions and a 2x2 audit sheet
inkless eval examples/01_celestial_astrolabe.ink --strict \
  --out astrolabe.svg,astrolabe.png,astrolabe.pdf --audit audit.png

# Surgically upgrade an existing Inkscape SVG while preserving layers & filters
inkless eval examples/05_inkscape_dom_surgery.ink --in examples/05_inkscape_source.svg \
  --strict --out upgraded.svg,upgraded.png

# Compact ~450-token language & CLI reference for LLMs
inkless spec
```

### 3. MCP Server for AI Agents

Add `inkless` to any MCP client (Claude Code, Cursor, Antigravity, Codex, etc.):

```json
{
  "mcpServers": {
    "inkless": {
      "command": "/path/to/inkless",
      "args": ["mcp", "--root", "/path/to/your/project"]
    }
  }
}
```

See [`AGENTS.md`](AGENTS.md) and [`skills/inkless/SKILL.md`](skills/inkless/SKILL.md) for complete agent workflows.

---

## Workspace Architecture

Zero external Rust dependencies (`std`-only across all 8 crates):

| Crate | Purpose |
|---|---|
| [`inkless-geom`](crates/inkless-geom) | 2D transforms, SVG path parser/serializer, analytical Bezier extrema bbox, planar booleans, Minkowski offset, stroke-to-path, LPEs |
| [`inkless-font`](crates/inkless-font) | Built-in sans-serif & academic serif vector fonts (ASCII + Unicode math, Greek & typographic glyphs), metrics, and filled outline `text-to-path` |
| [`inkless-svg`](crates/inkless-svg) | XML/SVG DOM, Inkscape layers & metadata, CSS cascade, gradients/filters/clips, Inkscape/Plain/Optimized serialization, spatial & WCAG lint |
| [`inkless-render`](crates/inkless-render) | 4×4 SSAA rasterizer, SVG `<filter>` engine, LZ77+Fixed-Huffman PNG encoder, Vector PDF 1.4 exporter, 2×2 visual audit sheets |
| [`inkless-actions`](crates/inkless-actions) | Headless Inkscape `--actions` engine, `--query-all`, and transactional `Session` (undo/redo/checkpoint/rollback) |
| [`inkless-dsl`](crates/inkless-dsl) | Compact pipe & DOM-mutation DSL (`repeat_radial`, `repeat_linear`, `clip`, booleans, LPEs) with inline spatial/WCAG `assert` contracts |
| [`inkless-mcp`](crates/inkless-mcp) | Pure-Rust JSON-RPC 2.0 stdio MCP server (4 tools, 2,655 B schema, `--root` sandboxing) |
| [`inkless-cli`](crates/inkless-cli) | Drop-in Inkscape CLI + `eval`, `actions`, `inspect`, `lint`, `convert`, `spec`, and `mcp` subcommands |

See [`docs/architecture.md`](docs/architecture.md) for details.

---

## Inspiration & Related Work

Inspired by [Sculta](https://github.com/wrong-nebula/sculta) (compact pure-Rust headless Blender for AI agents). If you are looking for an Illustrator/MoI3D-oriented 2D NURBS & `.ai` CAD engine, also check out Sculta's sister project [Clipen](https://github.com/wrong-nebula/clipen). `inkless` focuses specifically on being a **drop-in, SVG-native headless Inkscape replacement** — preserving Inkscape layers/DOM semantics, supporting Inkscape CLI flags & `--actions`, SVG filters, and surgical editing of existing SVGs alongside an agent-first DSL and MCP server.

---

## License

Dual-licensed under either of:

- [MIT License](LICENSE-MIT)
- [Apache License, Version 2.0](LICENSE-APACHE)

at your option.
