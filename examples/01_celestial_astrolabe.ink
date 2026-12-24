# inkless Showcase 01: Celestial Astrolabe & Cosmic Compass Rose
# Demonstrates: 12/36/72-fold repeat_radial, concentric boolean diffs, crescent moon diff,
# clipped ecliptic ring, focal radial gradients, blur nebula, drop shadows, and strict assertions.

canvas(w=960, h=960, bg="#050816")

swatch("brass_hi", "#fde68a")
swatch("brass", "#d99b38")
swatch("brass_lo", "#7c4a12")
swatch("sapphire", "#38bdf8")
swatch("ivory", "#f8fafc")
swatch("slate", "#94a3b8")

radial_grad("cosmos_bg", cx=0.5, cy=0.5, r=0.68, stops=[
  (0.0, "#132248"),
  (0.45, "#0a132c"),
  (1.0, "#040712")
])
linear_grad("gold_bezel", x1=0, y1=0, x2=1, y2=1, stops=[
  (0.0, "#fef08a"),
  (0.32, "#e0a43b"),
  (0.68, "#9a5d17"),
  (1.0, "#facc15")
])
linear_grad("gold_soft", x1=0, y1=1, x2=1, y2=0, stops=[
  (0.0, "#b45309"),
  (0.5, "#f59e0b"),
  (1.0, "#fef3c7")
])
radial_grad("basin_grad", cx=0.5, cy=0.45, r=0.55, stops=[
  (0.0, "#172e5c"),
  (0.6, "#0b1736"),
  (1.0, "#050b1c")
])
radial_grad("moon_glow", cx=0.35, cy=0.35, r=0.65, stops=[
  (0.0, "#ffffff"),
  (0.55, "#dbeafe"),
  (1.0, "#93c5fd")
])
radial_grad("sapphire_gem", cx=0.36, cy=0.32, fx=0.32, fy=0.28, r=0.62, stops=[
  (0.0, "#e0f2fe"),
  (0.28, "#38bdf8"),
  (0.68, "#1d4ed8"),
  (1.0, "#172554")
])
radial_grad("nebula_cyan", cx=0.5, cy=0.5, r=0.5, stops=[
  (0.0, "#38bdf8", 0.34),
  (0.6, "#1d4ed8", 0.12),
  (1.0, "#050816", 0.0)
])
radial_grad("nebula_gold", cx=0.5, cy=0.5, r=0.5, stops=[
  (0.0, "#f59e0b", 0.28),
  (0.55, "#b45309", 0.10),
  (1.0, "#050816", 0.0)
])

# --- Layer 1: Deep Cosmic Backdrop & Soft Nebula ---
layer("Cosmos")
bg_sky = rect(0, 0, 960, 960) | fill("url(#cosmos_bg)")
neb1 = circle(340, 350, 235) | fill("url(#nebula_cyan)") | blur(24)
neb2 = circle(620, 610, 235) | fill("url(#nebula_gold)") | blur(24)

# Outer corner astronomical framing brackets
frame_outer = rect(24, 24, 912, 912, rx=18) | fill("none") | stroke("#1e3a5f", width=1.5)
frame_inner = rect(36, 36, 888, 888, rx=12) | fill("none") | stroke("#d99b38", width=0.8) | opacity(0.45)

# Constellation starfield ring outside the bezel
outer_stars = star(480, 92, 5.5, 2.0, points=4) | rotate(15, 480, 480) | fill("#fde68a") | opacity(0.8) | repeat_radial(12, 480, 480)
mid_stars = circle(480, 102, 2.0) | rotate(7.5, 480, 480) | fill("#bae6fd") | opacity(0.65) | repeat_radial(24, 480, 480)

# --- Layer 2: Astrolabe Basin & Coordinate Grid ---
layer("Astrolabe Basin")
basin_shadow = circle(480, 480, 366) | fill("#02040b") | shadow(dx=0, dy=12, blur=20, color="#000000cc")
basin = circle(480, 480, 326) | fill("url(#basin_grad)")

# Concentric altitude & tropic coordinate circles
tropic_cap = circle(480, 480, 290) | fill("none") | stroke("#38bdf8", width=0.9, dash=[4, 6]) | opacity(0.45)
equator = circle(480, 480, 224) | fill("none") | stroke("#f59e0b", width=1.1) | opacity(0.55)
tropic_can = circle(480, 480, 154) | fill("none") | stroke("#38bdf8", width=0.9, dash=[3, 5]) | opacity(0.45)
horizon_ring = circle(480, 480, 102) | fill("none") | stroke("#fde68a", width=1.0) | opacity(0.5)

# 12 radial azimuth meridians
azimuth_lines = line(480, 154, 480, 806) | stroke("#38bdf8", width=0.7) | opacity(0.24) | repeat_radial(6, 480, 480)

# --- Layer 3: Clipped Ecliptic Rete & Orbital Arcs ---
layer("Ecliptic Rete")
orbit_a = ellipse(480, 480, 286, 122) | fill("none") | stroke("#38bdf8", width=1.4) | opacity(0.55) | rotate(30, 480, 480)
orbit_b = ellipse(480, 480, 286, 122) | fill("none") | stroke("#818cf8", width=1.4) | opacity(0.50) | rotate(-30, 480, 480)

# Offset golden ecliptic ring clipped cleanly inside the astrolabe basin
ecliptic = circle(480, 426, 218)
  | diff(circle(480, 426, 196))
  | fill("url(#gold_soft)")
  | stroke("#fef08a", width=1.0)
  | opacity(0.92)
  | clip(circle(480, 480, 324))
  | shadow(dx=0, dy=4, blur=8, color="#00000099")

# 24 degree ticks along the ecliptic ring
ecliptic_ticks = line(480, 210, 480, 228)
  | stroke("#451a03", width=1.4)
  | repeat_radial(24, 480, 426)
  | clip(circle(480, 480, 324))

# --- Layer 4: Outer Graduated Brass Bezel ---
layer("Brass Bezel")
outer_bezel = circle(480, 480, 368)
  | diff(circle(480, 480, 324))
  | fill("url(#gold_bezel)")
  | stroke("#fef08a", width=1.4)
  | shadow(dx=0, dy=8, blur=16, color="#000000aa")

inner_bezel_rim = circle(480, 480, 324) | fill("none") | stroke("#78350f", width=2.5)
outer_bezel_rim = circle(480, 480, 368) | fill("none") | stroke("#fde68a", width=1.5)

# 72 fine 5-degree graduation ticks engraved right on the brass bezel
minor_ticks = line(480, 114, 480, 128) | stroke("#451a03", width=1.2) | repeat_radial(72, 480, 480)
# 12 major zodiac/hour diamond markers engraved along the bezel
major_ticks = polygon([(480, 118), (485, 134), (480, 150), (475, 134)])
  | fill("#1e1b4b")
  | stroke("#fef3c7", width=0.9)
  | repeat_radial(12, 480, 480)

# 4 Cardinal sapphire jewel medallions set into the bezel
cardinal_gems = circle(480, 134, 12)
  | fill("url(#sapphire_gem)")
  | stroke("#fef08a", width=2.0)
  | repeat_radial(4, 480, 480)

# --- Layer 5: Celestial Filigree, Crescent Moon & Compass Rose ---
layer("Filigree & Compass Rose")

# 12-fold curved golden gothic filigree arches
filigree_petal = path("M 480 356 C 508 396 512 440 480 480 C 448 440 452 396 480 356 Z")
  | fill("none")
  | stroke("#f59e0b", width=1.6)
  | opacity(0.75)
  | repeat_radial(12, 480, 480)

# Glowing boolean crescent moon in upper-left quadrant
moon_aura = circle(356, 360, 62) | fill("#bae6fd") | opacity(0.22) | blur(14)
crescent_moon = circle(356, 360, 46)
  | diff(circle(379, 344, 38))
  | fill("url(#moon_glow)")
  | stroke("#f8fafc", width=1.0)
  | shadow(dx=0, dy=4, blur=10, color="#38bdf866")

# Companion blazing sun emblem in lower-right quadrant
mini_sun_rays = star(604, 600, 40, 22, points=12) | fill("url(#gold_soft)") | opacity(0.92)
mini_sun_core = circle(604, 600, 20) | fill("#fef08a") | stroke("#b45309", width=1.5)

# Central 16-point layered compass rose
rose_back = star(480, 480, 142, 40, points=8)
  | rotate(22.5, 480, 480)
  | fill("#92400e")
  | stroke("#fde68a", width=1.2)
  | shadow(dx=0, dy=6, blur=12, color="#000000bb")

rose_front = star(480, 480, 188, 44, points=8)
  | fill("url(#gold_bezel)")
  | stroke("#fef9c3", width=1.4)
  | shadow(dx=0, dy=6, blur=14, color="#000000aa")

# Inner faceted star highlight
rose_inner = star(480, 480, 78, 30, points=8)
  | fill("#fef3c7")
  | stroke("#b45309", width=1.2)

# Center sapphire cabochon jewel + specular glint
center_ring = circle(480, 480, 40) | fill("url(#gold_bezel)") | stroke("#fef08a", width=1.5)
center_gem = circle(480, 480, 30) | fill("url(#sapphire_gem)") | stroke("#bae6fd", width=1.2)
gem_glint = circle(470, 470, 6.5) | fill("#ffffff") | opacity(0.85) | blur(1.5)

# --- Layer 6: Astronomical Typography ---
layer("Typography")
title = text("CELESTIAL ASTROLABE", x=480, y=68, size=24, anchor="middle", bold=true) | fill("$brass_hi")
footer = text("ECLIPTIC 23.4 DEG  |  PURE-RUST ZERO-DEP VECTOR ENGINE", x=480, y=916, size=14, anchor="middle") | fill("$slate")

# Cardinal direction medallions tucked cleanly outside bezel with solid dark backing
badge_n = circle(480, 96, 12) | fill("#050816") | stroke("#d99b38", width=1.0)
badge_s = circle(480, 864, 12) | fill("#050816") | stroke("#d99b38", width=1.0)
badge_e = circle(864, 480, 12) | fill("#050816") | stroke("#d99b38", width=1.0)
badge_w = circle(96, 480, 12) | fill("#050816") | stroke("#d99b38", width=1.0)

lbl_n = text("N", x=480, y=101, size=13, anchor="middle", bold=true) | fill("$ivory")
lbl_s = text("S", x=480, y=869, size=13, anchor="middle", bold=true) | fill("$ivory")
lbl_e = text("E", x=864, y=485, size=13, anchor="middle", bold=true) | fill("$ivory")
lbl_w = text("W", x=96, y=485, size=13, anchor="middle", bold=true) | fill("$ivory")

# Spatial & contrast verification contracts
assert inside("outer_bezel", canvas), "Astrolabe bezel must fit cleanly inside canvas"
assert inside("title", canvas), "Title must stay within canvas"
assert inside("footer", canvas), "Footer must stay within canvas"
assert no_overlap("title", "badge_n"), "Title must clear North cardinal medallion"
assert no_overlap("footer", "badge_s"), "Footer must clear South cardinal medallion"
assert contrast("$brass_hi", "#050816") >= 10.0, "Title must exceed WCAG AAA contrast"
assert contrast("$slate", "#050816") >= 6.0, "Footer must exceed WCAG AA contrast"
assert lint_clean(), "Astrolabe must have zero lint issues"
