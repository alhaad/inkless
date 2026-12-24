# `inkless` Base SVG Library

A curated, extensible library of authoritative, semantically tagged base SVGs designed to be loaded, restyled, annotated, and composed on top of using `inkless` (CLI, `.ink` DSL, Inkscape `--actions`, or MCP).

Instead of asking an AI agent to approximate complex real-world geometry from scratch (such as country borders, coastlines, device frames, or scientific diagrams), start from a verified base SVG in `library/` and focus the agent on styling, data encoding (choropleths, callouts, legends), typography, and layout assertions.

---

## Available Base SVGs

| ID | Category | Dimensions | Elements / Schema | Source |
|----|----------|------------|-------------------|--------|
| `maps/india_political` | `maps` | `800×900` | 36 regions (28 States + 8 Union Territories) tagged with ISO 3166-2:IN IDs (`IN-AN`..`IN-WB`), plus `#ocean_bg` & `#india_border` | Official [Survey of India](https://surveyofindia.gov.in) 1:16M Outline Map with State Boundaries |

All entries are indexed in [`catalog.json`](./catalog.json) and discoverable via:

```bash
inkless library list
inkless library list --json
inkless library info maps/india_political
```

---

## Using a Base SVG

### 1. Inside an `.ink` DSL script (`use_base`)

```ink
use_base("maps/india_political")

select("#IN-MH") | fill("#0ea5e9")
select("#IN-KA") | fill("#10b981")
select("#IN-LA, #IN-JK") | fill("#f59e0b")

mh = bbox("IN-MH")
text("Maharashtra", mh.cx, mh.cy, size=11, anchor="middle", weight="bold", fill="#0f172a")
```

Run directly:

```bash
inkless eval my_map.ink --out my_map.svg,my_map.png
```

### 2. From the CLI via `library:<id>`

Any CLI command that accepts an input SVG supports the `library:<id>` shorthand:

```bash
# Inspect bounding boxes of all 36 states & UTs
inkless inspect library:maps/india_political --bboxes

# Drop-in Inkscape query / export
inkless library:maps/india_political --query-all
inkless library:maps/india_political -o india_base.png

# Quick DOM surgery with Inkscape --actions
inkless actions library:maps/india_political \
  --actions "select-by-id:IN-DL,IN-MH,IN-KA; object-set-property:fill,#2563eb" \
  --out highlighted.png

# Start an eval script from a library base via --in
inkless eval overlay.ink --in library:maps/india_political --out styled.png
```

### 3. Over MCP (`inkless mcp`)

Pass `"load": "library:maps/india_political"` to `eval` or `{"op": "load", "path": "library:maps/india_political"}` to `tx` (or call `use_base("maps/india_political")` inside `eval.code`). Library paths are resolved safely inside the configured library root even when `inkless mcp --root ...` sandboxing is enabled.

### Custom Library Location

By default, `inkless` searches:
1. `$INKLESS_LIBRARY_DIR` (if set)
2. `./library`
3. `<executable_dir>/../../library` (automatic when running from a source checkout)

---

## Conventions for Adding New Items

To add a new base SVG to the library (e.g. world/country maps, UI device mockups, architecture stencil sheets, scientific/anatomical diagrams):

1. Place the cleaned, self-contained SVG under `library/<category>/<name>.svg` with:
   - Explicit `width`, `height`, and `viewBox`.
   - Clean Inkscape layers (`inkscape:groupmode="layer"`).
   - Stable, semantic element `id`s (e.g., ISO codes for geographic regions) and `data-*` attributes.
   - Zero `inkless lint` errors or warnings (`inkless lint library/<category>/<name>.svg`).
   - Authoritative `<title>` and `<desc>` attribution.
2. Register the item in [`library/catalog.json`](./catalog.json).
3. Include a reproducible extraction/build script under `scripts/` when deriving from official open data sources (for example, [`scripts/extract_soi_india.py`](../scripts/extract_soi_india.py)).
