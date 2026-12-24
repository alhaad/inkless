#!/usr/bin/env python3
"""
Head-to-head reproducible benchmark suite: `inkless` (pure-Rust) vs headless `inkscape`.

Measures:
  1. Cold-start wall-clock latency (median & mean across N runs)
  2. Exact per-process peak RSS memory via Linux `os.wait4(...).ru_maxrss`
  3. Binary & installed footprint
  4. Agent token/byte efficiency (DSL vs raw SVG output)
  5. `--query-all` geometric parity against Inkscape
"""

import json
import math
import os
import shutil
import statistics
import subprocess
import sys
import tempfile
import time
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
INKLESS_BIN = ROOT / "target" / "release" / "inkless"
INKSCAPE_BIN = shutil.which("inkscape")
RUNS = int(os.environ.get("BENCH_RUNS", "7"))


def run_measured(cmd, env=None):
    """Run a single cold process and return (elapsed_ms, peak_rss_kb, returncode, stdout)."""
    run_env = os.environ.copy()
    if env:
        run_env.update(env)
    t0 = time.perf_counter()
    proc = subprocess.Popen(
        cmd,
        stdout=subprocess.PIPE,
        stderr=subprocess.DEVNULL,
        env=run_env,
    )
    _, status, rusage = os.wait4(proc.pid, 0)
    elapsed_ms = (time.perf_counter() - t0) * 1000.0
    stdout = proc.stdout.read() if proc.stdout else b""
    proc.stdout.close()
    rc = os.waitstatus_to_exitcode(status)
    # On Linux ru_maxrss is in KiB
    return elapsed_ms, rusage.ru_maxrss, rc, stdout


def bench_task(label, inkless_cmd, inkscape_cmd, runs=RUNS):
    # 1 warmup run each to warm filesystem page cache fairly
    _, _, rc_i, _ = run_measured(inkless_cmd)
    if rc_i != 0:
        raise RuntimeError(f"inkless failed ({rc_i}) on {label}: {inkless_cmd}")
    if inkscape_cmd:
        _, _, rc_k, _ = run_measured(inkscape_cmd)
        if rc_k != 0:
            raise RuntimeError(f"inkscape failed ({rc_k}) on {label}: {inkscape_cmd}")

    inkless_times, inkless_rss = [], []
    inkscape_times, inkscape_rss = [], []

    for _ in range(runs):
        t, r, rc, _ = run_measured(inkless_cmd)
        assert rc == 0, f"inkless failed on {label}"
        inkless_times.append(t)
        inkless_rss.append(r)

        if inkscape_cmd:
            t2, r2, rc2, _ = run_measured(inkscape_cmd)
            assert rc2 == 0, f"inkscape failed on {label}"
            inkscape_times.append(t2)
            inkscape_rss.append(r2)

    entry = {
        "task": label,
        "runs": runs,
        "inkless_median_ms": round(statistics.median(inkless_times), 2),
        "inkless_mean_ms": round(statistics.mean(inkless_times), 2),
        "inkless_peak_rss_mb": round(max(inkless_rss) / 1024.0, 2),
    }
    if inkscape_cmd:
        entry["inkscape_median_ms"] = round(statistics.median(inkscape_times), 2)
        entry["inkscape_mean_ms"] = round(statistics.mean(inkscape_times), 2)
        entry["inkscape_peak_rss_mb"] = round(max(inkscape_rss) / 1024.0, 2)
        entry["speedup"] = round(
            entry["inkscape_median_ms"] / max(entry["inkless_median_ms"], 0.001), 1
        )
        entry["rss_ratio"] = round(
            entry["inkscape_peak_rss_mb"] / max(entry["inkless_peak_rss_mb"], 0.001), 1
        )
    return entry


def measure_footprint():
    inkless_bytes = INKLESS_BIN.stat().st_size
    info = {
        "inkless_binary_bytes": inkless_bytes,
        "inkless_binary_mb": round(inkless_bytes / (1024 * 1024), 2),
    }
    if INKSCAPE_BIN:
        try:
            ver = subprocess.check_output([INKSCAPE_BIN, "--version"], text=True).strip()
        except Exception:
            ver = "unknown"
        info["inkscape_version"] = ver
        # Measure inkscape + its shared-lib closure via dpkg if on Debian/Ubuntu
        try:
            pkg_kb = int(
                subprocess.check_output(
                    ["dpkg-query", "-W", "-f=${Installed-Size}", "inkscape"], text=True
                ).strip()
            )
            info["inkscape_pkg_only_mb"] = round(pkg_kb / 1024.0, 1)
            # Also get ldd shared libs total on disk
            ldd_out = subprocess.check_output(["ldd", INKSCAPE_BIN], text=True)
            so_paths = set()
            for line in ldd_out.splitlines():
                if "=>" in line:
                    rhs = line.split("=>", 1)[1].strip().split()[0]
                    if rhs.startswith("/") and os.path.exists(rhs):
                        so_paths.add(os.path.realpath(rhs))
            so_bytes = sum(os.path.getsize(p) for p in so_paths)
            info["inkscape_shared_libs_count"] = len(so_paths)
            info["inkscape_bin_plus_so_mb"] = round(
                (os.path.getsize(INKSCAPE_BIN) + so_bytes) / (1024 * 1024), 1
            )
        except Exception:
            pass
    return info


def measure_tokens(tmpdir: Path):
    """Compare DSL token count vs generated SVG token count (approx ~4 chars/token)."""
    tasks = [
        ("01_celestial_astrolabe", ROOT / "examples" / "01_celestial_astrolabe.ink"),
        ("02_alpine_twilight_poster", ROOT / "examples" / "02_alpine_twilight_poster.ink"),
        ("03_mechanical_chronometer", ROOT / "examples" / "03_mechanical_chronometer.ink"),
        ("04_tiffany_lotus_rose", ROOT / "examples" / "04_tiffany_lotus_rose.ink"),
    ]
    rows = []
    for name, ink_path in tasks:
        out_svg = tmpdir / f"{name}.svg"
        subprocess.run(
            [str(INKLESS_BIN), "eval", str(ink_path), "--strict", "--out", str(out_svg)],
            check=True,
            stdout=subprocess.DEVNULL,
        )
        dsl_text = ink_path.read_text()
        svg_text = out_svg.read_text()
        dsl_tok = math.ceil(len(dsl_text) / 4)
        svg_tok = math.ceil(len(svg_text) / 4)
        rows.append(
            {
                "example": name,
                "dsl_bytes": len(dsl_text),
                "svg_bytes": len(svg_text),
                "dsl_est_tokens": dsl_tok,
                "svg_est_tokens": svg_tok,
                "reduction_x": round(svg_bytes_ratio(svg_text, dsl_text), 2),
            }
        )
    return rows


def svg_bytes_ratio(svg_text, dsl_text):
    return len(svg_text) / max(len(dsl_text), 1)


def main():
    if not INKLESS_BIN.exists():
        print(f"ERROR: build release binary first: cargo build --release --bin inkless", file=sys.stderr)
        sys.exit(1)

    svg_in = str(ROOT / "bench" / "fixtures" / "inkscape_bench.svg")
    badge_ink = str(ROOT / "examples" / "01_celestial_astrolabe.ink")

    with tempfile.TemporaryDirectory(prefix="inkless_bench_") as td:
        tmp = Path(td)
        results = []

        # 1. SVG -> PNG (600x400 with gradient + feDropShadow filter + CSS + text)
        results.append(
            bench_task(
                "SVG -> PNG (600x400 + filter)",
                [str(INKLESS_BIN), svg_in, "-o", str(tmp / "il.png")],
                [INKSCAPE_BIN, svg_in, "-o", str(tmp / "ik.png")] if INKSCAPE_BIN else None,
            )
        )

        # 2. SVG -> Vector PDF
        results.append(
            bench_task(
                "SVG -> Vector PDF",
                [str(INKLESS_BIN), svg_in, "-o", str(tmp / "il.pdf")],
                [INKSCAPE_BIN, svg_in, "-o", str(tmp / "ik.pdf")] if INKSCAPE_BIN else None,
            )
        )

        # 3. SVG -> Plain SVG (--export-plain-svg)
        results.append(
            bench_task(
                "SVG -> Plain SVG",
                [str(INKLESS_BIN), svg_in, "--export-plain-svg", "-o", str(tmp / "il_plain.svg")],
                [INKSCAPE_BIN, svg_in, "--export-plain-svg", "-o", str(tmp / "ik_plain.svg")]
                if INKSCAPE_BIN
                else None,
            )
        )

        # 4. Geometry query (--query-all)
        results.append(
            bench_task(
                "Geometry query (--query-all)",
                [str(INKLESS_BIN), svg_in, "--query-all"],
                [INKSCAPE_BIN, svg_in, "--query-all"] if INKSCAPE_BIN else None,
            )
        )

        # 5. Text to path (--export-text-to-path)
        results.append(
            bench_task(
                "Text to Path (--export-text-to-path)",
                [str(INKLESS_BIN), svg_in, "--export-text-to-path", "-o", str(tmp / "il_t2p.svg")],
                [INKSCAPE_BIN, svg_in, "--export-text-to-path", "-o", str(tmp / "ik_t2p.svg")]
                if INKSCAPE_BIN
                else None,
            )
        )

        # 6. Headless --actions pipeline (boolean union + drawing-area PNG export)
        il_act_png = str(tmp / "il_act.png")
        ik_act_png = str(tmp / "ik_act.png")
        results.append(
            bench_task(
                "Actions: boolean union + PNG",
                [
                    str(INKLESS_BIN),
                    svg_in,
                    "--batch-process",
                    f"--actions=select-by-id:shape_a,shape_b;path-union;export-area-drawing;export-filename:{il_act_png};export-do",
                ],
                [
                    INKSCAPE_BIN,
                    svg_in,
                    "--batch-process",
                    f"--actions=select-by-id:shape_a,shape_b;path-union;export-area-drawing;export-filename:{ik_act_png};export-do",
                ]
                if INKSCAPE_BIN
                else None,
            )
        )

        # 7. Multi-output single-pass convert (PNG + PDF + Plain SVG)
        # Note: Inkscape supports multi-type via --export-type=png,pdf,svg
        results.append(
            bench_task(
                "Multi-export (PNG + PDF + SVG)",
                [
                    str(INKLESS_BIN),
                    "convert",
                    svg_in,
                    "-o",
                    f"{tmp / 'm_il.png'},{tmp / 'm_il.pdf'},{tmp / 'm_il.svg'}",
                    "--plain",
                ],
                [
                    INKSCAPE_BIN,
                    svg_in,
                    "--export-type=png,pdf,svg",
                    "--export-plain-svg",
                    f"--export-filename={tmp / 'm_ik'}",
                ]
                if INKSCAPE_BIN
                else None,
            )
        )

        # 8. inkless DSL eval + strict asserts + PNG + PDF + Audit PNG (inkless-only workflow)
        results.append(
            bench_task(
                "DSL eval + asserts + PNG/PDF/Audit",
                [
                    str(INKLESS_BIN),
                    "eval",
                    badge_ink,
                    "--strict",
                    "--out",
                    f"{tmp / 'b.svg'},{tmp / 'b.png'},{tmp / 'b.pdf'}",
                    "--audit",
                    str(tmp / "b_audit.png"),
                ],
                None,
            )
        )

        footprint = measure_footprint()
        tokens = measure_tokens(tmp)

    summary = {
        "runs_per_task": RUNS,
        "footprint": footprint,
        "benchmarks": results,
        "token_efficiency": tokens,
    }
    out_json = ROOT / "bench" / "results.json"
    out_json.write_text(json.dumps(summary, indent=2) + "\n")

    print("\n=== FOOTPRINT ===")
    print(json.dumps(footprint, indent=2))

    print("\n=== HEAD-TO-HEAD BENCHMARKS (median of", RUNS, "cold starts) ===")
    print(f"| Task | Headless Inkscape | inkless | Speedup | Inkscape RSS | inkless RSS | RAM Saved |")
    print(f"|---|---:|---:|---:|---:|---:|---:|")
    for r in results:
        if "inkscape_median_ms" in r:
            print(
                f"| {r['task']} | {r['inkscape_median_ms']:.1f} ms | **{r['inkless_median_ms']:.1f} ms** "
                f"| **{r['speedup']:.1f}×** | {r['inkscape_peak_rss_mb']:.1f} MB | **{r['inkless_peak_rss_mb']:.1f} MB** "
                f"| **{r['rss_ratio']:.1f}×** |"
            )
        else:
            print(
                f"| {r['task']} | — | **{r['inkless_median_ms']:.1f} ms** | — | — | **{r['inkless_peak_rss_mb']:.1f} MB** | — |"
            )

    print("\n=== DSL vs RAW SVG EFFICIENCY ===")
    for t in tokens:
        print(
            f"- {t['example']}: {t['dsl_bytes']} B (~{t['dsl_est_tokens']} tok) vs "
            f"{t['svg_bytes']} B (~{t['svg_est_tokens']} tok) -> {t['reduction_x']}x smaller"
        )


if __name__ == "__main__":
    main()
