# `inkless`

**A compact, zero-dependency pure-Rust headless Inkscape engine built for AI agents — SVG-native DOM surgery, drop-in Inkscape `--actions` & `--query-all`, path booleans, LPEs, SVG filters, PNG/PDF/SVG export, visual audit sheets, and a 4-tool MCP server in a 1.31 MB binary.**

<p align="center">
  <img src="assets/showcase_badge.png" alt="inkless — Pure-Rust Headless Inkscape Showcase" width="76%" />
</p>

`inkless` replaces headless Inkscape's 140+ MB GTK/Cairo/Pango/Poppler/lib2geom desktop stack with a single **1.31 MB pure-Rust binary** (**0 external crate dependencies**). It is built specifically for AI agents and automated pipelines that need fast, deterministic SVG creation, surgical editing of existing Inkscape documents, exact bounding-box queries, spatial/WCAG lint, and instant visual feedback.

---

## Benchmarks vs. Headless Inkscape

Measured head-to-head on Linux x86\_64 (median of 7 cold starts, exact per-process peak RSS via `os.wait4`, reproducible with `python3 bench/run_bench.py`) against **Inkscape 1.2.2** on [`examples/03_existing_inkscape_doc.svg`](examples/03_existing_inkscape_doc.svg) (600×400 Inkscape SVG with layers, CSS classes, linear gradient, `feDropShadow` filter, shapes, and text):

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
  - Author new diagrams/badges or surgically edit existing Inkscape SVGs (`select("#shape_a") | union("#shape_b") | fillet(6)`).
  - Transactional `--strict` mode automatically rolls back and exits with code `3` if any `assert inside(...)`, `assert no_overlap(...)`, `assert bbox(...)`, or `assert contrast(...) >= 4.5` fails.
- **Deterministic Spatial & Accessibility Linter (`inkless lint`):**
  - Checks `OUT_OF_VIEWBOX`, `TEXT_OVERLAP`, `LOW_CONTRAST` (WCAG 2.1), `DEGENERATE_SHAPE`, `BROKEN_REF`, `UNREFERENCED_DEF`, and `DUPLICATE_ID`.
- **4-Tool Stdio MCP Server (`inkless mcp`):**
  - Pure-Rust JSON-RPC 2.0 server with **2,655-byte** tool schema (`eval`, `inspect`, `tx`, `export`), fused multi-format export, inline base64 PNG previews/audit sheets, transactional checkpoints, and `--root` path sandboxing.

---

## Visual Showcase

### 2×2 Diagnostic Visual Audit Sheet (`--audit`)
Generated directly from [`examples/01_badge_logo.ink`](examples/01_badge_logo.ink) with zero external crates and zero system fonts:

<p align="center">
  <img src="assets/showcase_audit.png" alt="inkless 2x2 Visual Audit Sheet" width="84%" />
</p>

### Multi-Layer Architecture Diagram & Existing SVG DOM Surgery

| Multi-Layer Diagram ([`02_architecture_diagram.ink`](examples/02_architecture_diagram.ink)) | Existing Inkscape SVG Surgery ([`04_svg_surgery.ink`](examples/04_svg_surgery.ink)) |
|---|---|
| <img src="assets/showcase_arch.png" alt="Architecture Diagram" width="100%" /> | <img src="assets/showcase_surgery.png" alt="SVG DOM Surgery" width="100%" /> |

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
inkless examples/03_existing_inkscape_doc.svg --query-all

# Export Plain SVG (strips inkscape:/sodipodi: metadata)
inkless examples/03_existing_inkscape_doc.svg --export-plain-svg -o plain.svg

# Convert all <text> elements to filled <path> outlines
inkless examples/03_existing_inkscape_doc.svg --export-text-to-path -o paths.svg

# Run Inkscape --actions boolean union and export drawing-area PNG
inkless examples/03_existing_inkscape_doc.svg --batch-process \
  --actions="select-by-id:shape_a,shape_b;path-union;export-area-drawing;export-filename:fused.png;export-do"

# Single-pass multi-format export (PNG + PDF + Plain SVG + Audit Sheet)
inkless convert examples/03_existing_inkscape_doc.svg \
  -o out.png,out.pdf,plain.svg --plain --audit audit.png
```

### 2. Agent DSL: Authoring & Existing SVG Surgery

```bash
# Author a badge with booleans, gradients, drop shadow, and WCAG/spatial asserts
inkless eval examples/01_badge_logo.ink --strict \
  --out badge.svg,badge.png,badge.pdf --audit audit.png

# Surgically edit an existing Inkscape SVG while preserving layers & filters
inkless eval examples/04_svg_surgery.ink --in examples/03_existing_inkscape_doc.svg \
  --strict --out edited.svg,edited.png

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
| [`inkless-font`](crates/inkless-font) | Built-in geometric sans-serif vector font (printable ASCII 32–126), metrics, and filled outline `text-to-path` |
| [`inkless-svg`](crates/inkless-svg) | XML/SVG DOM, Inkscape layers & metadata, CSS cascade, gradients/filters/clips, Inkscape/Plain/Optimized serialization, spatial & WCAG lint |
| [`inkless-render`](crates/inkless-render) | 4×4 SSAA rasterizer, SVG `<filter>` engine, LZ77+Fixed-Huffman PNG encoder, Vector PDF 1.4 exporter, 2×2 visual audit sheets |
| [`inkless-actions`](crates/inkless-actions) | Headless Inkscape `--actions` engine, `--query-all`, and transactional `Session` (undo/redo/checkpoint/rollback) |
| [`inkless-dsl`](crates/inkless-dsl) | Compact pipe & DOM-mutation DSL with inline spatial/accessibility `assert` contracts |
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
