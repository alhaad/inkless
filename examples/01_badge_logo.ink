# inkless showcase 01: Geometric Badge Logo with Booleans, Gradients, Shadow & Assertions
canvas(w=640, h=400, bg="#0f172a")

swatch("accent", "#38bdf8")
swatch("violet", "#818cf8")
swatch("ink", "#f8fafc")
swatch("muted", "#94a3b8")

linear_grad("card_bg", x1=0, y1=0, x2=1, y2=1, stops=[(0, "#1e293b"), (1, "#0f172a")])
linear_grad("emblem_grad", x1=0, y1=0, x2=1, y2=1, stops=[(0, "#38bdf8"), (1, "#818cf8")])

layer("backdrop")
card = rect(40, 40, 560, 320, rx=24)
  | fill("url(#card_bg)")
  | stroke("#334155", width=2)
  | shadow(dx=0, dy=8, blur=12, color="#00000066")

layer("emblem")
ring = circle(175, 200, 82)
  | diff(circle(175, 200, 48))
  | fill("url(#emblem_grad)")

crest = star(175, 200, 36, 16, points=6)
  | fill("$ink")

layer("typography")
title = text("INKLESS", x=300, y=185, size=48, bold=true)
  | fill("$ink")

subtitle = text("Pure-Rust Headless Inkscape", x=300, y=225, size=18)
  | fill("$muted")

pill = rect(300, 252, 236, 36, rx=18)
  | fill("#1d4ed8")

pill_label = text("0 DEPS | CLI + MCP", x=418, y=276, size=14, anchor="middle", bold=true)
  | fill("$ink")

# Spatial and accessibility contracts
assert inside("card", canvas), "Card must stay within canvas"
assert inside("title", "card"), "Title must fit inside card"
assert no_overlap("ring", "title"), "Emblem must not overlap title"
assert no_overlap("title", "subtitle"), "Title and subtitle must not collide"
assert contrast("$ink", "#1d4ed8") >= 4.5, "Badge pill must pass WCAG AA contrast"
