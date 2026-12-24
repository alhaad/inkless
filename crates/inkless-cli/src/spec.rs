//! Compact LLM-oriented specification (`inkless spec`), help text, and version banner.

pub const VERSION_TEXT: &str = concat!(
    "inkless ",
    env!("CARGO_PKG_VERSION"),
    " (Inkscape-compatible headless vector engine)"
);

pub const HELP_TEXT: &str = "\
inkless — headless Inkscape-compatible vector engine & AI agent SVG toolkit

USAGE (Agent Subcommands):
  inkless eval [script.ink] [--in in.svg|library:<id>] [--strict|--no-strict] [--out a.svg,b.png]
               [--plain] [--optimized] [--audit audit.png] [--dpi 96] [--json]
  inkless actions <in.svg|library:<id>> --actions \"...\" [-o out.svg] [--plain] [--optimized] [--dpi 96]
  inkless inspect <in.svg|library:<id>> [--id ID] [--query-all] [--layers] [--json]
  inkless lint <in.svg|library:<id>> [--json] [--strict]
  inkless convert <in.svg|library:<id>> -o a.png,b.pdf,c.svg [--plain] [--optimized] [--area page|drawing]
                  [--dpi 96] [--width W] [--height H] [--bg COLOR] [--text-to-path] [--audit out.png]
  inkless library list [--category CAT] [--json] | info <id> [--json]
  inkless spec
  inkless mcp [--root <dir>]

USAGE (Drop-in Headless Inkscape Mode):
  inkless <in.svg|library:<id>|-> [-o path] [--export-type=png,pdf,svg] [--export-plain-svg]
          [--export-optimized-svg] [--export-area-page|--export-area-drawing|--export-area=x0:y0:x1:y1]
          [--export-id=ID] [--export-id-only] [--export-dpi=N|-d N] [-w W] [-h H]
          [--export-background=COLOR|-b COLOR] [--export-background-opacity=0..1|-y N]
          [--export-text-to-path|-T] [--actions=\"...\"] [--batch-process]
          [--query-all|-S] [--query-id=ID|-I ID] [-X] [-Y] [-W] [-H] [-V|--version]

EXIT CODES:
  0  Success
  1  CLI, parse, I/O, or runtime error
  2  `lint --strict` found Error-level lint issues
  3  `eval --strict` assertion failure (document rolled back)";

/// Ultra-compact (~480-token) cheat sheet optimized for LLM context windows.
pub const SPEC_TEXT: &str = r##"# inkless spec (zero-GPU SVG / Inkscape engine)

## 1. inkless DSL (`inkless eval` / MCP `eval.code`)
Comments: `#` or `//`. Pipe chains: `expr | op(...) | op(...)`.
Setup:
  canvas(w, h, bg="#fff", font="sans|serif")  use_base("maps/india_political")  # Base SVG Library
  layer("Name", id="l1")        group("Name") ... end_group()     fit_canvas(pad=0)
  swatch("brand", "#2563eb")    # use via "$brand"
  linear_grad("g1", x1=0, y1=0, x2=1, y2=0, stops=[(0,"#fff"),(1,"$brand")])
  radial_grad("r1", cx=0.5, cy=0.5, r=0.5, stops=[(0,"#fff"),(1,"$brand")])

Shapes (assignment `card = rect(...)` sets element `id="card"`):
  rect(x, y, w, h, rx=0, ry=0)  | rect(w, h, at=(x,y))
  circle(cx, cy, r)             | circle(r, at=(cx,cy))
  ellipse(cx, cy, rx, ry)       line(x1, y1, x2, y2)
  polygon([(x,y),...])          polyline([(x,y),...])
  star(cx, cy, r1, r2, points=5) regpoly(cx, cy, r, sides=6)
  path("M 0 0 L 10 10 Z")       text("A_{sub} x^{2}", x=0, y=0, size=16, anchor="start|middle|end", bold=false, italic=false, font="sans|serif")

DOM surgery & Pipes:
  select("#id" | ".class" | "tag")   duplicate("#id", as="new_id")   delete("#id"|".cls")
  | id("x") | class("a b") | fill(c) | stroke(c, width=2, cap="round", join="round", dash=[4,2])
  | opacity(0.8) | set(attr="val") | blur(2) | shadow(dx=0, dy=4, blur=8, color="#0004")
  | translate(dx, dy) | scale(sx[, sy]) | rotate(deg) | flip_x() | flip_y()
  | align(canvas|"#id", h="left|center|right", v="top|center|bottom", pad=0)
  | union(s) | diff(s) | intersect(s) | xor(s) | clip(s)   (inline shape cleaned up; "#id" kept)
  | to_path() | stroke_to_path() | fillet(r) | chamfer(d) | offset(d)
  | simplify(tol) | mirror(axis="x|y", fuse=true) | powerstroke([(t,w),...])
  | repeat_radial(n, cx, cy[, step]) | repeat_linear(n, dx, dy)

Assertions (strict mode rolls back on failure; CLI exit code 3):
  bbox("id").{x,y,w,h,max_x,max_y,cx,cy}   canvas.{w,h}
  assert inside("a", canvas|"b"), "msg"    assert no_overlap("a", "b")
  assert overlaps("a", "b")                assert contrast("#fg", "#bg") >= 4.5
  assert lint_clean()

## 2. Inkscape `--actions` (semicolon-separated)
  select-by-id:a,b | select-by-class:c | select-by-element:rect | select-all[:layers|all] | select-invert | select-clear
  object-to-path | stroke-to-path | path-union | path-difference | path-intersection | path-exclusion
  path-combine | path-break-apart | path-simplify:0.5 | path-reverse | path-inset:2 | path-outset:2
  lpe-fillet:6 | lpe-chamfer:4 | lpe-mirror:x|y
  transform-translate:dx,dy | transform-scale:sx[,sy] | transform-rotate:deg | object-flip-horizontal|vertical
  object-align:hcenter|vcenter|left|right|top|bottom,page|selection | object-distribute:horizontal|vertical
  object-set-property:k,v | object-set-attribute:k,v | object-remove-attribute:k | duplicate | delete
  fit-canvas-to-drawing | fit-canvas-to-selection | query-all | query-x|y|width|height
  export-filename:f | export-type:png|svg|pdf | export-plain-svg | export-optimized-svg
  export-area-page|drawing | export-area:x0:y0:x1:y1 | export-dpi:96 | export-id:id | export-id-only
  export-background:#fff | export-text-to-path | export-do

## 3. CLI, Base Library & MCP
  CLI: eval | actions | inspect | lint [--strict] | convert -o a.png,b.pdf,c.svg | library list|info | spec | mcp [--root DIR]
  Base SVGs: `library:<id>` in CLI/MCP input paths or `use_base("<id>")` in DSL (e.g. `maps/india_political`)
  Drop-in: inkless in.svg -o out.png --export-type=png,pdf --export-plain-svg --query-all --actions="..."
  MCP (4 tools): eval(code/actions/load/out/preview/audit) | inspect(mode/id/format) | tx(op) | export(paths/inline_png/audit_size)
"##;
