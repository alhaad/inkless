# inkless Showcase 02: Alpenglow — Mid-Century Alpine Twilight Travel Poster
# Demonstrates: Multi-stop atmospheric sky gradients, boolean-sliced retro sun,
# clipped artwork viewport, atmospheric mist blur, faceted sunlit mountain ridges,
# powerstroke calligraphic water waves, editorial poster layout, and WCAG assertions.

canvas(w=800, h=1040, bg="#f5efe6")

swatch("paper", "#f5efe6")
swatch("ink", "#141b2d")
swatch("coral", "#e85d4a")
swatch("gold", "#f7b267")
swatch("plum", "#3d2c5e")
swatch("slate", "#475569")

linear_grad("twilight_sky", x1=0, y1=0, x2=0, y2=1, stops=[
  (0.0, "#0b1536"),
  (0.28, "#26255c"),
  (0.56, "#7b3366"),
  (0.80, "#dd5947"),
  (1.0, "#f8b366")
])
radial_grad("sun_halo", cx=0.5, cy=0.5, r=0.5, stops=[
  (0.0, "#fef08a", 0.55),
  (0.45, "#f97316", 0.28),
  (1.0, "#7b3366", 0.0)
])
linear_grad("sun_disc", x1=0, y1=0, x2=0, y2=1, stops=[
  (0.0, "#fef9c3"),
  (0.42, "#fbbf24"),
  (0.78, "#f97316"),
  (1.0, "#dc2626")
])
linear_grad("lake_water", x1=0, y1=0, x2=0, y2=1, stops=[
  (0.0, "#c24b53"),
  (0.28, "#582c5c"),
  (0.68, "#1b2147"),
  (1.0, "#0b1126")
])
linear_grad("peak_lit", x1=0, y1=0, x2=1, y2=1, stops=[
  (0.0, "#fde68a"),
  (0.45, "#f59e6c"),
  (1.0, "#9d4467")
])
linear_grad("peak_shadow", x1=0, y1=0, x2=0, y2=1, stops=[
  (0.0, "#312354"),
  (1.0, "#141833")
])
linear_grad("peak_fore", x1=0, y1=0, x2=0, y2=1, stops=[
  (0.0, "#182340"),
  (1.0, "#0b1021")
])
linear_grad("wave_foam", x1=0, y1=0, x2=1, y2=0, stops=[
  (0.0, "#fef3c7", 0.15),
  (0.5, "#fde68a", 0.78),
  (1.0, "#f97316", 0.15)
])

# --- Layer 1: Art Window Sky & Sliced Sun ---
layer("Sky & Sun")

# Clipped poster viewport: x=52, y=52, w=696, h=748 (bottom at y=800)
sky_rect = rect(52, 52, 696, 520) | fill("url(#twilight_sky)") | clip(rect(52, 52, 696, 748, rx=16))

# High-altitude twilight stars
s1 = star(142, 118, 6, 2.0, points=4) | fill("#fef9c3") | opacity(0.85)
s2 = star(256, 94, 4.5, 1.6, points=4) | fill("#e0f2fe") | opacity(0.75)
s3 = star(612, 112, 7, 2.4, points=4) | fill("#fef9c3") | opacity(0.9)
s4 = star(682, 168, 4.5, 1.5, points=4) | fill("#fde68a") | opacity(0.7)
s5 = circle(192, 162, 2.0) | fill("#ffffff") | opacity(0.65)
s6 = circle(516, 86, 2.2) | fill("#ffffff") | opacity(0.7)
s7 = circle(348, 124, 1.8) | fill("#e0f2fe") | opacity(0.6)
s8 = circle(654, 96, 1.8) | fill("#ffffff") | opacity(0.55)

# Radiant solar atmosphere
halo = circle(400, 326, 275) | fill("url(#sun_halo)") | clip(rect(52, 52, 696, 748, rx=16))

# Retro-modern boolean-sliced sun disc (4 progressive horizontal cuts visible above the peaks)
sun = circle(400, 326, 146)
  | diff(rect(240, 322, 320, 6))
  | diff(rect(240, 344, 320, 9))
  | diff(rect(240, 370, 320, 12))
  | diff(rect(240, 398, 320, 15))
  | fill("url(#sun_disc)")
  | clip(rect(52, 52, 696, 748, rx=16))

# Drifting twilight cloud ribbons
cloud1 = rect(96, 224, 164, 16, rx=8) | fill("#fda4af") | opacity(0.32) | blur(3)
cloud2 = rect(538, 258, 186, 14, rx=7) | fill("#fed7aa") | opacity(0.35) | blur(3)
cloud3 = rect(148, 294, 118, 10, rx=5) | fill("#fde68a") | opacity(0.28) | blur(2)

# --- Layer 2: Multi-Plane Alpine Mountain Ranges ---
layer("Alpine Peaks")

# Far violet range
far_ridge = polygon([
  (52, 568), (52, 466), (138, 398), (214, 442), (308, 364),
  (384, 426), (482, 352), (566, 422), (654, 376), (748, 452), (748, 568)
]) | fill("#4c2a63") | clip(rect(52, 52, 696, 748, rx=16))

# Warm golden mist separating far and mid peaks
valley_mist = ellipse(400, 505, 390, 54)
  | fill("#fb923c") | opacity(0.34) | blur(20)
  | clip(rect(52, 52, 696, 748, rx=16))

# Hero central massif (faceted sunlit left slopes + shadowed right slopes)
mid_shadow = polygon([
  (52, 578), (52, 492), (168, 362), (264, 462), (400, 286),
  (524, 448), (626, 336), (748, 482), (748, 578)
]) | fill("url(#peak_shadow)") | clip(rect(52, 52, 696, 748, rx=16))

# Sunlit golden-coral snow faces on hero peaks
lit_peak_c = polygon([(400, 286), (344, 364), (376, 396), (358, 452), (412, 412), (400, 286)])
  | fill("url(#peak_lit)") | opacity(0.92)
lit_peak_l = polygon([(168, 362), (112, 448), (154, 460), (186, 424)])
  | fill("url(#peak_lit)") | opacity(0.84)
lit_peak_r = polygon([(626, 336), (576, 418), (608, 434), (622, 384)])
  | fill("url(#peak_lit)") | opacity(0.82)

# Foreground dark silhouette shoulders framing the lake
fore_left = polygon([(52, 580), (52, 496), (144, 514), (242, 580)])
  | fill("url(#peak_fore)") | clip(rect(52, 52, 696, 748, rx=16))
fore_right = polygon([(558, 580), (656, 512), (748, 488), (748, 580)])
  | fill("url(#peak_fore)") | clip(rect(52, 52, 696, 748, rx=16))

# --- Layer 3: Alpine Mirror Lake & Calligraphic Waves ---
layer("Mirror Lake")
lake = rect(52, 568, 696, 232) | fill("url(#lake_water)") | clip(rect(52, 52, 696, 748, rx=16))

# Inverted peak reflection silhouette in lake
peak_reflect = polygon([
  (240, 568), (400, 742), (558, 568)
]) | fill("#0b1024") | opacity(0.36) | blur(5) | clip(rect(52, 568, 696, 232))

# Shimmering horizontal solar reflection bars on the water
shimmer1 = rect(312, 584, 176, 7, rx=3.5) | fill("#fde68a") | opacity(0.75)
shimmer2 = rect(332, 604, 136, 6, rx=3.0) | fill("#fbbf24") | opacity(0.65)
shimmer3 = rect(350, 624, 100, 5, rx=2.5) | fill("#fb923c") | opacity(0.55)
shimmer4 = rect(366, 644, 68, 4.5, rx=2.2) | fill("#f97316") | opacity(0.45)
shimmer5 = rect(378, 664, 44, 4, rx=2.0) | fill("#fde68a") | opacity(0.35)

# Flowing powerstroke calligraphic waves sweeping across the foreground water
wave1 = path("M 66 728 C 190 692 310 762 436 726 C 546 694 646 742 736 712")
  | stroke("#fde68a", width=3)
  | powerstroke([(0.0, 1.2), (0.28, 7.5), (0.58, 3.0), (0.82, 8.0), (1.0, 1.0)])
  | fill("url(#wave_foam)")
  | clip(rect(52, 52, 696, 748, rx=16))

wave2 = path("M 82 764 C 228 738 358 784 510 756 C 606 738 672 768 738 748")
  | stroke("#93c5fd", width=2)
  | powerstroke([(0.0, 1.0), (0.4, 5.5), (0.75, 4.0), (1.0, 0.8)])
  | fill("#93c5fd")
  | opacity(0.42)
  | clip(rect(52, 52, 696, 748, rx=16))

# Crisp border around the art window
art_frame = rect(52, 52, 696, 748, rx=16) | fill("none") | stroke("$ink", width=3.0)

# --- Layer 4: Swiss / Mid-Century Editorial Typography ---
layer("Editorial Typography")
rule_top = line(52, 824, 748, 824) | stroke("$ink", width=1.8)
title = text("ALPENGLOW", x=400, y=892, size=58, anchor="middle", bold=true) | fill("$ink")
subtitle = text("HIGH ALTITUDE VECTOR OBSERVATORY  |  ELEV. 4,478 M", x=400, y=934, size=15, anchor="middle") | fill("$slate")
rule_bot = line(52, 958, 748, 958) | stroke("#cbd5e1", width=1.2)

# Mini 5-color poster palette dots on bottom right
dot1 = circle(650, 992, 7) | fill("#0b1536")
dot2 = circle(672, 992, 7) | fill("#7b3366")
dot3 = circle(694, 992, 7) | fill("#dd5947")
dot4 = circle(716, 992, 7) | fill("#f8b366")
dot5 = circle(738, 992, 7) | fill("#141b2d")

credit = text("RENDERED IN PURE RUST BY INKLESS", x=52, y=997, size=12, anchor="start") | fill("$slate")

# Strict spatial & WCAG accessibility assertions
assert inside("art_frame", canvas), "Poster art window must stay inside canvas"
assert inside("title", canvas), "Poster title must stay inside canvas"
assert no_overlap("art_frame", "title"), "Title must sit cleanly below art window"
assert no_overlap("title", "subtitle"), "Title and subtitle must not collide"
assert contrast("$ink", "$paper") >= 12.0, "Poster headline must exceed WCAG AAA contrast"
assert contrast("$slate", "$paper") >= 4.5, "Poster subtitle must pass WCAG AA contrast"
