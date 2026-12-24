# inkless Showcase 03: Mechanical Chronometer Caliber (Horological Blueprint)
# Demonstrates: Precision drafting grids, 60-tick & 12-baton repeat_radial dials,
# chamfered/filleted skeletonized movement bridges with boolean bearing cutouts,
# 3 meshing toothed gear trains, focal radial ruby jewels, powerstroke hands, & asserts.

canvas(w=1040, h=720, bg="#0a101f")

swatch("bg", "#0a101f")
swatch("cyan", "#38bdf8")
swatch("steel_hi", "#e2e8f0")
swatch("steel", "#94a3b8")
swatch("brass", "#eab308")
swatch("ruby", "#f43f5e")
swatch("ink", "#f8fafc")

linear_grad("titanium_ring", x1=0, y1=0, x2=1, y2=1, stops=[
  (0.0, "#e2e8f0"),
  (0.28, "#64748b"),
  (0.55, "#cbd5e1"),
  (0.82, "#334155"),
  (1.0, "#94a3b8")
])
linear_grad("bridge_steel", x1=0, y1=0, x2=1, y2=1, stops=[
  (0.0, "#475569"),
  (0.45, "#1e293b"),
  (1.0, "#334155")
])
linear_grad("brass_gear", x1=0, y1=0, x2=1, y2=1, stops=[
  (0.0, "#fef08a"),
  (0.45, "#d97706"),
  (1.0, "#92400e")
])
linear_grad("rose_gear", x1=0, y1=1, x2=1, y2=0, stops=[
  (0.0, "#fb7185"),
  (0.5, "#e29578"),
  (1.0, "#fde68a")
])
radial_grad("dial_basin", cx=0.48, cy=0.46, r=0.56, stops=[
  (0.0, "#172038"),
  (0.7, "#0d1426"),
  (1.0, "#070b17")
])
radial_grad("ruby_jewel", cx=0.36, cy=0.34, fx=0.30, fy=0.28, r=0.62, stops=[
  (0.0, "#ffe4e6"),
  (0.25, "#fb7185"),
  (0.65, "#be123c"),
  (1.0, "#4c0519")
])

# --- Layer 1: Blueprint Grid & Technical Border ---
layer("Drafting Grid")
vgrid = line(40, 24, 40, 696) | stroke("#38bdf8", width=0.6) | opacity(0.08) | repeat_linear(25, 40, 0)
hgrid = line(24, 40, 1016, 40) | stroke("#38bdf8", width=0.6) | opacity(0.08) | repeat_linear(17, 0, 40)

sheet_border = rect(22, 22, 996, 676)
  | chamfer(16)
  | fill("none")
  | stroke("#1e3a5f", width=1.6)

# Centerline crosshairs for watch caliber at (370, 360)
axis_h = line(48, 360, 692, 360) | stroke("#38bdf8", width=0.8, dash=[8, 5]) | opacity(0.32)
axis_v = line(370, 46, 370, 674) | stroke("#38bdf8", width=0.8, dash=[8, 5]) | opacity(0.32)

# --- Layer 2: Watch Case, Dial Basin & Minute Track ---
layer("Case & Dial")
case_shadow = circle(370, 360, 292) | fill("#02050e") | shadow(dx=0, dy=12, blur=20, color="#000000cc")
dial_bg = circle(370, 360, 266) | fill("url(#dial_basin)")

# Reference pitch circles (dashed blue drafting lines)
pitch_main = circle(370, 360, 118) | fill("none") | stroke("#38bdf8", width=0.9, dash=[4, 4]) | opacity(0.42)
pitch_sub = circle(484, 278, 66) | fill("none") | stroke("#38bdf8", width=0.9, dash=[4, 4]) | opacity(0.38)
pitch_bal = circle(266, 444, 78) | fill("none") | stroke("#38bdf8", width=0.9, dash=[4, 4]) | opacity(0.38)

# Outer brushed titanium bezel
bezel = circle(370, 360, 288)
  | diff(circle(370, 360, 256))
  | fill("url(#titanium_ring)")
  | stroke("#cbd5e1", width=1.2)
  | shadow(dx=0, dy=6, blur=14, color="#000000aa")

# 60 precision minute ticks
min_ticks = line(370, 112, 370, 124) | stroke("#94a3b8", width=1.2) | repeat_radial(60, 370, 360)
# 12 bold hour baton indices
hour_batons = rect(366, 110, 8, 26, rx=2)
  | fill("#f8fafc")
  | stroke("#475569", width=0.8)
  | repeat_radial(12, 370, 360)

# --- Layer 3: Meshing Gear Train (3 Toothed Wheels) ---
layer("Gear Train")

# Gear 1: Escapement rose-gold wheel at (484, 278), 16 teeth
g1_teeth = rect(480, 206, 8, 18, rx=1.5) | fill("url(#rose_gear)") | repeat_radial(16, 484, 278)
g1_rim = circle(484, 278, 60)
  | diff(circle(484, 278, 44))
  | fill("url(#rose_gear)")
  | stroke("#fef3c7", width=0.8)
g1_spokes = rect(481, 232, 6, 92) | fill("url(#rose_gear)") | repeat_radial(3, 484, 278)
g1_hub = circle(484, 278, 18) | fill("url(#rose_gear)") | stroke("#7c2d12", width=1.2)

# Gear 2: Main brass drive wheel at (370, 360), 24 teeth
g2_teeth = rect(365, 236, 10, 22, rx=2) | fill("url(#brass_gear)") | repeat_radial(24, 370, 360)
g2_rim = circle(370, 360, 110)
  | diff(circle(370, 360, 86))
  | fill("url(#brass_gear)")
  | stroke("#fef08a", width=1.0)
  | shadow(dx=0, dy=4, blur=8, color="#00000088")
g2_spokes = rect(365, 272, 10, 176) | fill("url(#brass_gear)") | repeat_radial(5, 370, 360)
g2_hub = circle(370, 360, 30) | fill("url(#brass_gear)") | stroke("#78350f", width=1.5)

# Gear 3: Tourbillon balance wheel at (266, 444), 18 inertia weights + hairspring
g3_weights = rect(263, 362, 6, 14, rx=1.5) | fill("#cbd5e1") | repeat_radial(18, 266, 444)
g3_rim = circle(266, 444, 72)
  | diff(circle(266, 444, 58))
  | fill("url(#titanium_ring)")
  | stroke("#e2e8f0", width=0.9)
g3_cross = rect(263, 384, 6, 120) | fill("#94a3b8") | repeat_radial(2, 266, 444)
# Blued steel concentric hairspring rings
hs1 = circle(266, 444, 44) | fill("none") | stroke("#38bdf8", width=1.6)
hs2 = circle(266, 444, 36) | fill("none") | stroke("#38bdf8", width=1.5)
hs3 = circle(266, 444, 28) | fill("none") | stroke("#38bdf8", width=1.4)
hs4 = circle(266, 444, 20) | fill("none") | stroke("#7dd3fc", width=1.3)

# --- Layer 4: Skeletonized Mainplate Bridge & Ruby Jewels ---
layer("Bridges & Jewels")

# Filleted & chamfered diagonal steel bridge with circular bearing cutouts
main_bridge = polygon([
  (204, 488), (242, 412), (344, 326), (456, 232),
  (530, 254), (496, 326), (394, 404), (272, 504)
])
  | fillet(14)
  | diff(circle(370, 360, 26))
  | diff(circle(484, 278, 16))
  | diff(circle(266, 444, 18))
  | fill("url(#bridge_steel)")
  | stroke("#94a3b8", width=1.6)
  | opacity(0.92)
  | shadow(dx=0, dy=6, blur=12, color="#000000bb")

# Blued steel mounting screws on bridge
screw1 = circle(238, 468, 7) | fill("#2563eb") | stroke("#93c5fd", width=1.2)
screw2 = circle(508, 268, 7) | fill("#2563eb") | stroke("#93c5fd", width=1.2)

# 3 Synthetic Ruby Jewel Bearings with brass chatons and specular highlights
chaton_c = circle(370, 360, 22) | fill("url(#brass_gear)")
ruby_c = circle(370, 360, 16) | fill("url(#ruby_jewel)") | stroke("#fda4af", width=0.9)
glint_c = circle(365, 355, 3.5) | fill("#ffffff") | opacity(0.85)

chaton_1 = circle(484, 278, 14) | fill("url(#brass_gear)")
ruby_1 = circle(484, 278, 10) | fill("url(#ruby_jewel)")
glint_1 = circle(481, 275, 2.2) | fill("#ffffff") | opacity(0.85)

chaton_2 = circle(266, 444, 15) | fill("url(#brass_gear)")
ruby_2 = circle(266, 444, 11) | fill("url(#ruby_jewel)")
glint_2 = circle(263, 441, 2.4) | fill("#ffffff") | opacity(0.85)

# --- Layer 5: Powerstroke Dauphine Hands ---
layer("Hands")

hour_hand = path("M 370 360 L 278 242")
  | stroke("#f8fafc", width=2)
  | powerstroke([(0.0, 14.0), (0.18, 18.0), (0.85, 7.0), (1.0, 1.5)])
  | fill("url(#titanium_ring)")
  | stroke("#f8fafc", width=1.0)
  | shadow(dx=0, dy=5, blur=8, color="#000000aa")

min_hand = path("M 370 360 L 538 228")
  | stroke("#f8fafc", width=2)
  | powerstroke([(0.0, 11.0), (0.14, 14.0), (0.88, 5.0), (1.0, 1.2)])
  | fill("#f8fafc")
  | stroke("#cbd5e1", width=0.8)
  | shadow(dx=0, dy=5, blur=8, color="#000000aa")

sec_hand = line(332, 412, 466, 524) | stroke("$ruby", width=2.4, cap="round")
center_pin = circle(370, 360, 7) | fill("#f8fafc") | stroke("#0f172a", width=1.5)

# --- Layer 6: Engineering Specification Sidebar ---
layer("Technical Specs")

spec_card = rect(704, 62, 286, 596, rx=14)
  | fill("#0f172a")
  | stroke("#1e3a5f", width=1.6)
  | shadow(dx=0, dy=8, blur=16, color="#00000088")

spec_title = text("CAL. INKLESS-01", x=730, y=114, size=24, bold=true) | fill("$ink")
spec_sub = text("SKELETON TOURBILLON", x=730, y=142, size=13) | fill("$cyan")
spec_div1 = line(730, 162, 964, 162) | stroke("#334155", width=1.2)

k1 = text("FREQUENCY", x=730, y=202, size=12) | fill("$steel")
v1 = text("28,800 VPH (4 HZ)", x=730, y=224, size=16, bold=true) | fill("$ink")

k2 = text("GEAR TRAIN", x=730, y=268, size=12) | fill("$steel")
v2 = text("24T / 16T / 18T", x=730, y=290, size=16, bold=true) | fill("$brass")

k3 = text("BEARINGS", x=730, y=334, size=12) | fill("$steel")
v3 = text("SYNTHETIC RUBIES", x=730, y=356, size=16, bold=true) | fill("$ruby")

k4 = text("DIAMETER", x=730, y=400, size=12) | fill("$steel")
v4 = text("42.0 MM  |  R288 PX", x=730, y=422, size=16, bold=true) | fill("$ink")

spec_div2 = line(730, 456, 964, 456) | stroke("#334155", width=1.2)

k5 = text("ENGINE PIPELINE", x=730, y=492, size=12) | fill("$steel")
v5 = text("Booleans + Fillet LPE\nPowerstroke Hands\nRadial Arrays + SSAA", x=730, y=518, size=14) | fill("#cbd5e1")

status_pill = rect(730, 594, 234, 38, rx=19) | fill("#065f46") | stroke("#10b981", width=1.2)
status_lbl = text("TOLERANCE: VERIFIED", x=847, y=618, size=13, anchor="middle", bold=true) | fill("#ecfdf5")

# Strict engineering assertions
assert inside("bezel", canvas), "Watch bezel must fit inside blueprint"
assert inside("spec_card", canvas), "Spec card must fit inside blueprint"
assert no_overlap("bezel", "spec_card"), "Watch caliber must not overlap spec sidebar"
assert inside("spec_title", "spec_card"), "Spec title must stay inside spec card"
assert no_overlap("spec_title", "spec_sub"), "Spec heading and subhead must not collide"
assert contrast("$ink", "#0f172a") >= 12.0, "Spec values must exceed WCAG AAA contrast"
assert contrast("#ecfdf5", "#065f46") >= 6.0, "Status pill must pass WCAG AA contrast"
