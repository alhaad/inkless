# inkless Showcase 05: Surgical DOM Upgrade on an Existing Inkscape SVG
# Run: inkless eval examples/05_inkscape_dom_surgery.ink --in examples/05_inkscape_source.svg --strict --out examples/05_inkscape_after.png
# Preserves Inkscape layers, <defs>, <style> CSS, and filters while upgrading draft geometry into flight-ready art!

swatch("gold", "#fbbf24")
swatch("sky", "#38bdf8")
swatch("indigo", "#6366f1")
swatch("ivory", "#f8fafc")
swatch("muted", "#94a3b8")

linear_grad("flight_shield", x1=0, y1=0, x2=1, y2=1, stops=[
  (0.0, "#1e3a8a"),
  (0.5, "#1d4ed8"),
  (1.0, "#4c1d95")
])
linear_grad("gold_trim", x1=0, y1=0, x2=1, y2=1, stops=[
  (0.0, "#fef08a"),
  (0.5, "#f59e0b"),
  (1.0, "#b45309")
])
linear_grad("rocket_grad", x1=0, y1=0, x2=0, y2=1, stops=[
  (0.0, "#ffffff"),
  (0.6, "#e2e8f0"),
  (1.0, "#38bdf8")
])
radial_grad("thruster_glow", cx=0.5, cy=0.5, r=0.5, stops=[
  (0.0, "#fef08a", 0.9),
  (0.45, "#f97316", 0.55),
  (1.0, "#ef4444", 0.0)
])

# 1. Remove WIP draft elements cleanly from the existing Inkscape DOM
delete("#draft_banner")
delete("#draft_watermark")

# 2. Upgrade the raw polygonal shield with Inkscape Fillet LPE + gold trim + drop shadow
select("#shield_base")
  | fillet(14)
  | fill("url(#flight_shield)")
  | stroke("url(#gold_trim)", width=5.0)
  | shadow(dx=0, dy=10, blur=16, color="#000000aa")

# 3. Carve the planet into a luminous golden crescent using boolean diff, then delete the cutter
select("#planet_body")
  | diff("#planet_cut")
  | fill("url(#gold_trim)")
  | stroke("#fef9c3", width=1.2)
delete("#planet_cut")

# 4. Fuse the draft rocket fuselage and fins into one clean spacecraft via boolean union
select("#rocket_body")
  | union("#rocket_fin")
  | fill("url(#rocket_grad)")
  | stroke("#f8fafc", width=1.4)
  | translate(0, -10)
  | shadow(dx=0, dy=4, blur=8, color="#38bdf888")
delete("#rocket_fin")

# 5. Add new flight-ready vector details into a dedicated Inkscape layer
layer("Flight Accents")
orbit_ring = ellipse(220, 246, 98, 34)
  | fill("none")
  | stroke("#38bdf8", width=2.2, dash=[8, 5])
  | rotate(-24, 220, 246)
  | opacity(0.85)

plume_glow = circle(220, 276, 36) | fill("url(#thruster_glow)") | blur(10)
plume = path("M 220 240 C 220 268 220 296 220 326")
  | stroke("#fbbf24", width=2)
  | powerstroke([(0.0, 14.0), (0.35, 11.0), (0.75, 5.0), (1.0, 0.8)])
  | fill("#fef08a")

star_burst = star(220, 152, 6.2, 2.2, points=4) | fill("#fef08a") | repeat_radial(6, 220, 246)

# 6. Upgrade existing typography & status pill in place
select("#mission_title") | fill("$ivory")
delete("#mission_sub")
flight_sub = text("FLIGHT-READY INSIGNIA  |  SURGICAL SVG UPGRADE", x=410, y=218, size=15) | fill("$sky")

select("#cta_pill")
  | fill("#065f46")
  | stroke("#10b981", width=1.8)
  | set(rx="23")
delete("#cta_label")
flight_cta = text("FLIGHT CERTIFIED", x=540, y=293, size=15, anchor="middle", bold=true) | fill("#ecfdf5")

# Add telemetry badge strip below the CTA
meta_row = text("LAYERS PRESERVED  |  BOOLEAN FUSED  |  LPE FILLET", x=410, y=354, size=13) | fill("$muted")
status_badge = rect(670, 74, 152, 34, rx=17) | fill("#1e3a8a") | stroke("#38bdf8", width=1.4)
status_txt = text("APPROVED V2", x=746, y=96, size=13, anchor="middle", bold=true) | fill("$ivory")

# Strict verification on the mutated existing Inkscape document
assert inside("shield_base", "main_card"), "Shield must stay inside main card"
assert inside("mission_title", "main_card"), "Title must stay inside main card"
assert no_overlap("shield_base", "mission_title"), "Emblem must not collide with title"
assert no_overlap("mission_title", "flight_sub"), "Title and subtitle must not collide"
assert contrast("#ecfdf5", "#065f46") >= 6.0, "Flight CTA pill must pass WCAG AA contrast"
assert contrast("$ivory", "#1e3a8a") >= 8.0, "Approval badge must exceed WCAG AAA contrast"
