# inkless showcase 02: Multi-Layer Architecture Diagram
canvas(w=800, h=420, bg="#f8fafc")

swatch("navy", "#0f172a")
swatch("blue", "#2563eb")
swatch("teal", "#0d9488")
swatch("purple", "#7c3aed")
swatch("border", "#cbd5e1")
swatch("white", "#ffffff")

layer("header")
heading = text("INKLESS AGENT PIPELINE", x=400, y=54, size=26, anchor="middle", bold=true)
  | fill("$navy")
subhead = text("Zero-Dependency Pure-Rust Vector Engine", x=400, y=82, size=14, anchor="middle")
  | fill("#475569")

layer("connectors")
conn1 = line(220, 210, 290, 210) | stroke("#64748b", width=3, dash=[6, 4])
conn2 = line(510, 210, 580, 210) | stroke("#64748b", width=3, dash=[6, 4])
arrow1 = polygon([(284, 202), (298, 210), (284, 218)]) | fill("#64748b")
arrow2 = polygon([(574, 202), (588, 210), (574, 218)]) | fill("#64748b")

layer("nodes")
node_in = rect(40, 145, 180, 130, rx=14)
  | fill("$white") | stroke("$blue", width=2.5)
  | shadow(dx=0, dy=4, blur=6, color="#0f172a22")

node_core = rect(300, 145, 210, 130, rx=14)
  | fill("$navy") | stroke("$teal", width=2.5)
  | shadow(dx=0, dy=6, blur=10, color="#0f172a33")

node_out = rect(590, 145, 170, 130, rx=14)
  | fill("$white") | stroke("$purple", width=2.5)
  | shadow(dx=0, dy=4, blur=6, color="#0f172a22")

layer("labels")
in_title = text("INPUTS", x=130, y=185, size=16, anchor="middle", bold=true) | fill("$blue")
in_body = text("SVG DOM\n--actions\nDSL / MCP", x=130, y=214, size=13, anchor="middle") | fill("$navy")

core_title = text("INKLESS CORE", x=405, y=185, size=16, anchor="middle", bold=true) | fill("#2dd4bf")
core_body = text("Booleans + LPEs\n4x4 SSAA + Filters\nSpatial Lint", x=405, y=214, size=13, anchor="middle") | fill("$white")

out_title = text("OUTPUTS", x=675, y=185, size=16, anchor="middle", bold=true) | fill("$purple")
out_body = text("Plain / Opt SVG\nPNG + Audit Sheet\nVector PDF 1.4", x=675, y=214, size=13, anchor="middle") | fill("$navy")

footer = text("Deterministic | Transactional | Drop-in Headless Inkscape", x=400, y=365, size=13, anchor="middle")
  | fill("#64748b")

assert inside("node_in", canvas)
assert inside("node_core", canvas)
assert inside("node_out", canvas)
assert no_overlap("node_in", "node_core")
assert no_overlap("node_core", "node_out")
assert no_overlap("heading", "subhead")
assert contrast("$white", "$navy") >= 7.0
