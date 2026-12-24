# `inkless` Architecture

`inkless` is a zero-dependency, pure-Rust headless vector graphics engine designed as a fast, deterministic, Inkscape-native replacement for AI agents and automated pipelines.

## Design Goals

1. **Zero external crate dependencies (`std`-only):** Sub-2 MB release binaries, instant builds, zero supply-chain bloat, and deterministic output.
2. **SVG-Native & Inkscape-Aware:** First-class XML/SVG DOM round-trip preserving `inkscape:` / `sodipodi:` metadata, layers (`inkscape:groupmode="layer"`), IDs, CSS styles, `<defs>`, gradients, `<clipPath>`, `<mask>`, `<filter>`, `<marker>`, and `<use>`.
3. **Drop-In Headless Inkscape CLI:** Supports `--export-filename`, `--export-type`, `--export-plain-svg`, `--export-area-drawing`, `--export-area-page`, `--export-id`, `--export-dpi`, `--export-text-to-path`, `--query-id`, `--query-all`, and `--actions="..."`.
4. **Agent-First Ergonomics:** Compact pipe & DOM-mutation DSL (`inkless-dsl`), transactional snapshots (`checkpoint` / `rollback` / `undo` / `redo`), deterministic spatial & WCAG contrast lint, built-in zero-GPU raster preview & 2×2 visual audit sheets, and a 4-tool stdio MCP server (`eval`, `inspect`, `tx`, `export`).

## Crate Dependency Graph

```text
inkless-geom  (2D math, Bezier, SVG path d, transforms, exact bbox, booleans, offset, simplify, LPEs)
inkless-font  (Built-in pure-Rust geometric vector font, metrics, text-to-path)
      │
      ▼
inkless-svg   (XML/SVG DOM, Inkscape layers/metadata, CSS styles, gradients/filters/defs, plain/opt SVG, lint)
      ├───────────────────────┐
      ▼                       ▼
inkless-render          inkless-actions   (Inkscape --actions, query-all, transactional Session)
(4x4 SSAA rasterizer,         │
 SVG filters, PNG,            ▼
 PDF, 2x2 audit sheet)   inkless-dsl      (Declarative authoring + DOM surgery + spatial assertions)
      │                       │
      └───────────┬───────────┘
                  ▼
            inkless-mcp   (Pure-Rust JSON + stdio JSON-RPC 2.0 4-tool MCP server)
                  │
                  ▼
            inkless-cli   (Drop-in Inkscape CLI + eval/inspect/lint/actions/convert/spec/mcp)
```
