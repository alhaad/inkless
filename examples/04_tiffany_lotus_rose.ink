# inkless Showcase 04: Tiffany Lotus Rose — Backlit Stained-Glass Medallion
# Demonstrates: 12-fold & 24-fold cathedral symmetry (repeat_radial), jewel-toned
# linear & focal radial glass gradients, dark lead-came framing, boolean ring cuts,
# backlit radial glow blur, clipped cathedral tracery, and strict spatial assertions.

canvas(w=960, h=960, bg="#0b0d14")

swatch("lead", "#0f172a")
swatch("bronze", "#78350f")
swatch("gold", "#fbbf24")
swatch("ivory", "#fef3c7")
swatch("slate", "#94a3b8")

radial_grad("cathedral_halo", cx=0.5, cy=0.5, r=0.52, stops=[
  (0.0, "#fde68a", 0.42),
  (0.55, "#0ea5e9", 0.22),
  (0.85, "#4c1d95", 0.14),
  (1.0, "#0b0d14", 0.0)
])
linear_grad("cobalt_glass", x1=0, y1=0, x2=0, y2=1, stops=[
  (0.0, "#38bdf8"),
  (0.45, "#1d4ed8"),
  (1.0, "#1e1b4b")
])
linear_grad("teal_glass", x1=0, y1=0, x2=0, y2=1, stops=[
  (0.0, "#5eead4"),
  (0.5, "#0d9488"),
  (1.0, "#134e4a")
])
linear_grad("emerald_leaf", x1=0, y1=0, x2=0, y2=1, stops=[
  (0.0, "#86efac"),
  (0.45, "#10b981"),
  (1.0, "#065f46")
])
linear_grad("ruby_petal", x1=0, y1=0, x2=0, y2=1, stops=[
  (0.0, "#fef08a"),
  (0.32, "#fb923c"),
  (0.68, "#e11d48"),
  (1.0, "#881337")
])
linear_grad("magenta_petal", x1=0, y1=0, x2=0, y2=1, stops=[
  (0.0, "#fbcfe8"),
  (0.42, "#ec4899"),
  (1.0, "#701a75")
])
radial_grad("sun_center", cx=0.42, cy=0.40, fx=0.38, fy=0.36, r=0.62, stops=[
  (0.0, "#ffffff"),
  (0.28, "#fef08a"),
  (0.62, "#f59e0b"),
  (1.0, "#b45309")
])
radial_grad("amber_bead", cx=0.36, cy=0.32, fx=0.32, fy=0.28, r=0.65, stops=[
  (0.0, "#fef9c3"),
  (0.45, "#f59e0b"),
  (1.0, "#78350f")
])
radial_grad("amethyst_bead", cx=0.36, cy=0.32, fx=0.32, fy=0.28, r=0.65, stops=[
  (0.0, "#f5d0fe"),
  (0.45, "#a855f7"),
  (1.0, "#3b0764")
])
linear_grad("bronze_ring", x1=0, y1=0, x2=1, y2=1, stops=[
  (0.0, "#d97706"),
  (0.35, "#78350f"),
  (0.7, "#b45309"),
  (1.0, "#451a03")
])

# --- Layer 1: Backlit Cathedral Wall & Glow ---
layer("Backlight")
halo_glow = circle(480, 480, 468) | fill("url(#cathedral_halo)") | blur(20)
stone_bezel_shadow = circle(480, 480, 424) | fill("#02040a") | shadow(dx=0, dy=12, blur=24, color="#000000dd")
glass_backing = circle(480, 480, 392) | fill("#0f172a")

# --- Layer 2: Outer 24-Fold Cobalt & Teal Cathedral Lancets ---
layer("Outer Lancets")
lancet_cobalt = path("M 480 480 L 456 124 C 468 96 492 96 504 124 Z")
  | fill("url(#cobalt_glass)")
  | stroke("$lead", width=4.5, join="round")
  | repeat_radial(12, 480, 480)
  | clip(circle(480, 480, 386))

lancet_teal = path("M 480 480 L 456 128 C 468 100 492 100 504 128 Z")
  | rotate(15, 480, 480)
  | fill("url(#teal_glass)")
  | stroke("$lead", width=4.5, join="round")
  | repeat_radial(12, 480, 480)
  | clip(circle(480, 480, 386))

# Concentric lead-came structural rings
came_ring_1 = circle(480, 480, 340) | fill("none") | stroke("$lead", width=6.0)
came_ring_2 = circle(480, 480, 272) | fill("none") | stroke("$lead", width=5.5)

# --- Layer 3: 12-Fold Emerald Art Nouveau Leaves ---
layer("Emerald Foliage")
emerald_leaf = path("M 480 480 C 430 398 426 266 480 174 C 534 266 530 398 480 480 Z")
  | rotate(15, 480, 480)
  | fill("url(#emerald_leaf)")
  | stroke("$lead", width=4.8, join="round")
  | repeat_radial(12, 480, 480)

# Glowing gold leaf veins
leaf_veins = line(480, 212, 480, 420)
  | rotate(15, 480, 480)
  | stroke("#fef08a", width=1.6, cap="round")
  | opacity(0.7)
  | repeat_radial(12, 480, 480)

# --- Layer 4: Layered Sunset Ruby & Magenta Lotus Petals ---
layer("Lotus Blossom")
ruby_outer = path("M 480 480 C 424 410 426 302 480 214 C 534 302 536 410 480 480 Z")
  | fill("url(#ruby_petal)")
  | stroke("$lead", width=4.6, join="round")
  | repeat_radial(12, 480, 480)

magenta_inner = path("M 480 480 C 446 426 446 350 480 294 C 514 350 514 426 480 480 Z")
  | rotate(15, 480, 480)
  | fill("url(#magenta_petal)")
  | stroke("$lead", width=4.0, join="round")
  | repeat_radial(12, 480, 480)

# --- Layer 5: Central Radiant Sunburst Core ---
layer("Sunburst Core")
core_aura = circle(480, 480, 128) | fill("#fef08a") | opacity(0.32) | blur(16)
core_petals = star(480, 480, 114, 72, points=12)
  | fill("#fbbf24")
  | stroke("$lead", width=4.2, join="round")
core_disc = circle(480, 480, 74)
  | fill("url(#sun_center)")
  | stroke("$lead", width=5.0)
core_star = star(480, 480, 52, 22, points=12)
  | fill("#ffffff")
  | opacity(0.75)
  | stroke("#b45309", width=1.2)
core_jewel = circle(480, 480, 22)
  | fill("url(#amber_bead)")
  | stroke("$lead", width=3.2)

# --- Layer 6: Heavy Leaded Bronze Frame & Cabochon Gems ---
layer("Bronze Frame")
outer_frame = circle(480, 480, 424)
  | diff(circle(480, 480, 384))
  | fill("url(#bronze_ring)")
  | stroke("$lead", width=4.0)
  | shadow(dx=0, dy=8, blur=16, color="#000000bb")

# Alternating amber and amethyst cabochon gems set into the bronze border
amber_gems = circle(480, 76, 11)
  | fill("url(#amber_bead)")
  | stroke("$lead", width=2.6)
  | repeat_radial(12, 480, 480)

amethyst_gems = circle(480, 76, 11)
  | rotate(15, 480, 480)
  | fill("url(#amethyst_bead)")
  | stroke("$lead", width=2.6)
  | repeat_radial(12, 480, 480)

# Subtle gallery plaque at bottom
title = text("TIFFANY LOTUS ROSE  |  STAINED-GLASS MEDALLION", x=480, y=936, size=14, anchor="middle", bold=true)
  | fill("$ivory")

assert inside("outer_frame", canvas), "Stained-glass medallion must fit inside canvas"
assert inside("title", canvas), "Caption must fit inside canvas"
assert no_overlap("outer_frame", "title"), "Caption must clear outer bronze frame"
assert contrast("$ivory", "#0b0d14") >= 12.0, "Caption must exceed WCAG AAA contrast"
