use std::fs;
use std::io::Write;
use std::path::PathBuf;
use std::process::{Command, Stdio};

fn bin() -> PathBuf {
    PathBuf::from(env!("CARGO_BIN_EXE_inkless"))
}

fn workspace_root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .unwrap()
        .parent()
        .unwrap()
        .to_path_buf()
}

fn temp_dir(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("inkless_it_{}_{}", name, std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();
    dir
}

#[test]
fn showcase_examples_eval_and_export() {
    let out = temp_dir("showcase");
    let root = workspace_root();

    // 1. Celestial Astrolabe -> SVG + PNG + PDF + Audit PNG
    let status = Command::new(bin())
        .args([
            "eval",
            root.join("examples/01_celestial_astrolabe.ink")
                .to_str()
                .unwrap(),
            "--strict",
            "--out",
            &format!(
                "{},{},{}",
                out.join("astrolabe.svg").display(),
                out.join("astrolabe.png").display(),
                out.join("astrolabe.pdf").display()
            ),
            "--audit",
            out.join("audit.png").to_str().unwrap(),
        ])
        .status()
        .unwrap();
    assert!(status.success());

    let svg = fs::read_to_string(out.join("astrolabe.svg")).unwrap();
    assert!(svg.contains("inkscape:groupmode=\"layer\""));
    assert!(svg.contains("<clipPath"));
    let png = fs::read(out.join("astrolabe.png")).unwrap();
    assert_eq!(&png[0..8], b"\x89PNG\r\n\x1a\n");
    let pdf = fs::read(out.join("astrolabe.pdf")).unwrap();
    assert!(pdf.starts_with(b"%PDF-1.4"));
    let audit = fs::read(out.join("audit.png")).unwrap();
    assert_eq!(&audit[0..8], b"\x89PNG\r\n\x1a\n");

    // 2. Alpine Twilight Poster
    let status = Command::new(bin())
        .args([
            "eval",
            root.join("examples/02_alpine_twilight_poster.ink")
                .to_str()
                .unwrap(),
            "--strict",
            "--out",
            out.join("poster.svg").to_str().unwrap(),
        ])
        .status()
        .unwrap();
    assert!(status.success());

    // 3. Mechanical Chronometer Caliber
    let status = Command::new(bin())
        .args([
            "eval",
            root.join("examples/03_mechanical_chronometer.ink")
                .to_str()
                .unwrap(),
            "--strict",
            "--out",
            out.join("chrono.svg").to_str().unwrap(),
        ])
        .status()
        .unwrap();
    assert!(status.success());

    // 4. Tiffany Lotus Rose Stained-Glass Medallion
    let status = Command::new(bin())
        .args([
            "eval",
            root.join("examples/04_tiffany_lotus_rose.ink")
                .to_str()
                .unwrap(),
            "--strict",
            "--out",
            out.join("lotus.svg").to_str().unwrap(),
        ])
        .status()
        .unwrap();
    assert!(status.success());

    // 5. Surgical DOM upgrade on existing Inkscape document
    let status = Command::new(bin())
        .args([
            "eval",
            root.join("examples/05_inkscape_dom_surgery.ink")
                .to_str()
                .unwrap(),
            "--in",
            root.join("examples/05_inkscape_source.svg")
                .to_str()
                .unwrap(),
            "--strict",
            "--out",
            out.join("surgery.svg").to_str().unwrap(),
        ])
        .status()
        .unwrap();
    assert!(status.success());
    let surgery_svg = fs::read_to_string(out.join("surgery.svg")).unwrap();
    assert!(surgery_svg.contains("id=\"shield_base\""));
    assert!(!surgery_svg.contains("id=\"draft_watermark\""));
    assert!(!surgery_svg.contains("id=\"planet_cut\""));

    let _ = fs::remove_dir_all(&out);
}

#[test]
fn drop_in_inkscape_flags_and_queries() {
    let out = temp_dir("inkscape_flags");
    let svg_in = workspace_root().join("bench/fixtures/inkscape_bench.svg");

    // --query-all
    let q = Command::new(bin())
        .args([svg_in.to_str().unwrap(), "--query-all"])
        .output()
        .unwrap();
    assert!(q.status.success());
    let stdout = String::from_utf8(q.stdout).unwrap();
    assert!(stdout.contains("panel,50,50,500,300"));
    assert!(stdout.contains("shape_a,98.5,118.5,143,143"));
    assert!(stdout.contains("accent_star,372,115,116,105"));

    // --query-id + -X/-Y/-W/-H
    let qid = Command::new(bin())
        .args([
            svg_in.to_str().unwrap(),
            "--query-id=panel",
            "-X",
            "-Y",
            "-W",
            "-H",
        ])
        .output()
        .unwrap();
    assert!(qid.status.success());
    let lines: Vec<String> = String::from_utf8(qid.stdout)
        .unwrap()
        .lines()
        .map(|s| s.trim().to_string())
        .collect();
    assert_eq!(lines, vec!["50", "50", "500", "300"]);

    // --export-plain-svg strips Inkscape & Sodipodi namespaces
    let plain_path = out.join("plain.svg");
    let s = Command::new(bin())
        .args([
            svg_in.to_str().unwrap(),
            "--export-plain-svg",
            "-o",
            plain_path.to_str().unwrap(),
        ])
        .status()
        .unwrap();
    assert!(s.success());
    let plain_svg = fs::read_to_string(&plain_path).unwrap();
    assert!(!plain_svg.contains("sodipodi:"));
    assert!(!plain_svg.contains("inkscape:"));

    // --export-text-to-path converts <text> to <path>
    let t2p_path = out.join("text2path.svg");
    let s = Command::new(bin())
        .args([
            svg_in.to_str().unwrap(),
            "--export-text-to-path",
            "-o",
            t2p_path.to_str().unwrap(),
        ])
        .status()
        .unwrap();
    assert!(s.success());
    let t2p_svg = fs::read_to_string(&t2p_path).unwrap();
    assert!(!t2p_svg.contains("<text"));
    assert!(t2p_svg.contains("id=\"headline\""));

    // --actions boolean union + export PNG
    let act_png = out.join("act.png");
    let actions = format!(
        "select-by-id:shape_a,shape_b;path-union;export-area-drawing;export-filename:{};export-do",
        act_png.display()
    );
    let s = Command::new(bin())
        .args([
            svg_in.to_str().unwrap(),
            "--batch-process",
            &format!("--actions={actions}"),
        ])
        .status()
        .unwrap();
    assert!(s.success());
    let png = fs::read(&act_png).unwrap();
    assert_eq!(&png[0..8], b"\x89PNG\r\n\x1a\n");

    let _ = fs::remove_dir_all(&out);
}

#[test]
fn strict_assert_and_lint_exit_codes() {
    let out = temp_dir("exit_codes");

    // Failing strict assertion exits with code 3 and writes no file
    let bad_out = out.join("should_not_exist.svg");
    let mut child = Command::new(bin())
        .args(["eval", "--strict", "--out", bad_out.to_str().unwrap()])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    child
        .stdin
        .as_mut()
        .unwrap()
        .write_all(b"canvas(w=100, h=100)\na = rect(10, 10, 50, 50)\nassert bbox(\"a\").w == 999, \"wrong width\"\n")
        .unwrap();
    let res = child.wait_with_output().unwrap();
    assert_eq!(res.status.code(), Some(3));
    assert!(!bad_out.exists());

    // Strict lint on broken SVG (dangling ref + duplicate ID) exits with code 2
    let broken_svg = out.join("broken.svg");
    fs::write(
        &broken_svg,
        r##"<svg xmlns="http://www.w3.org/2000/svg" width="100" height="100" viewBox="0 0 100 100">
            <rect id="dup" x="10" y="10" width="20" height="20" fill="url(#missing_grad)"/>
            <circle id="dup" cx="50" cy="50" r="10" fill="#000"/>
        </svg>"##,
    )
    .unwrap();
    let res = Command::new(bin())
        .args(["lint", broken_svg.to_str().unwrap(), "--strict", "--json"])
        .output()
        .unwrap();
    assert_eq!(res.status.code(), Some(2));
    let stdout = String::from_utf8(res.stdout).unwrap();
    assert!(stdout.contains("BROKEN_REF"));
    assert!(stdout.contains("DUPLICATE_ID"));

    let _ = fs::remove_dir_all(&out);
}

#[test]
fn mcp_stdio_end_to_end_session() {
    let out = temp_dir("mcp_e2e");
    let out_png = out.join("mcp_out.png");

    let mut child = Command::new(bin())
        .args(["mcp", "--root", out.to_str().unwrap()])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();

    let out_png_json = out_png
        .to_string_lossy()
        .replace('\\', "\\\\")
        .replace('"', "\\\"");
    let requests = format!(
        concat!(
            "{{\"jsonrpc\":\"2.0\",\"id\":1,\"method\":\"initialize\",\"params\":{{}}}}\n",
            "{{\"jsonrpc\":\"2.0\",\"id\":2,\"method\":\"tools/list\",\"params\":{{}}}}\n",
            "{{\"jsonrpc\":\"2.0\",\"id\":3,\"method\":\"tools/call\",\"params\":{{\"name\":\"eval\",\"arguments\":{{\"code\":\"canvas(w=200,h=100,bg=\\\"#ffffff\\\")\\nbox = rect(20,20,160,60,rx=10) | fill(\\\"#2563eb\\\")\\nassert inside(\\\"box\\\", canvas)\",\"out\":[\"{}\"]}}}}}}\n",
            "{{\"jsonrpc\":\"2.0\",\"id\":4,\"method\":\"tools/call\",\"params\":{{\"name\":\"inspect\",\"arguments\":{{\"mode\":\"query\"}}}}}}\n"
        ),
        out_png_json
    );

    child
        .stdin
        .as_mut()
        .unwrap()
        .write_all(requests.as_bytes())
        .unwrap();
    drop(child.stdin.take());

    let res = child.wait_with_output().unwrap();
    assert!(res.status.success());
    let stdout = String::from_utf8(res.stdout).unwrap();
    let lines: Vec<&str> = stdout.lines().collect();
    assert_eq!(lines.len(), 4);
    assert!(lines[0].contains("inkless-mcp"));
    assert!(lines[1].contains("\"eval\"") && lines[1].contains("\"export\""));
    assert!(lines[2].contains("assertions_passed") && lines[2].contains(":1"));
    assert!(!lines[2].contains("\"isError\":true"));
    assert!(lines[3].contains("box,20,20,160,60"));
    assert!(out_png.exists());
    assert_eq!(&fs::read(&out_png).unwrap()[0..8], b"\x89PNG\r\n\x1a\n");

    let _ = fs::remove_dir_all(&out);
}

#[test]
fn base_svg_library_end_to_end() {
    let out = temp_dir("library_e2e");
    let root = workspace_root();

    // 1. `inkless library list --json` and `inkless library info maps/india_political`
    let ls = Command::new(bin())
        .args(["library", "list", "--json"])
        .output()
        .unwrap();
    assert!(ls.status.success());
    let ls_out = String::from_utf8(ls.stdout).unwrap();
    assert!(ls_out.contains("maps/india_political"));
    assert!(ls_out.contains("\"regions\":36"));

    let info = Command::new(bin())
        .args(["library", "info", "maps/india_political"])
        .output()
        .unwrap();
    assert!(info.status.success());
    let info_out = String::from_utf8(info.stdout).unwrap();
    assert!(info_out.contains("use_base(\"maps/india_political\")"));
    assert!(info_out.contains("library:maps/india_political"));

    // 2. Drop-in query via `library:maps/india_political`
    let q = Command::new(bin())
        .args([
            "library:maps/india_political",
            "--query-id=IN-MH",
            "-W",
            "-H",
        ])
        .output()
        .unwrap();
    assert!(q.status.success());
    let q_lines: Vec<String> = String::from_utf8(q.stdout)
        .unwrap()
        .lines()
        .map(|s| s.trim().to_string())
        .collect();
    assert_eq!(q_lines.len(), 2);
    assert!(q_lines[0].parse::<f64>().unwrap() > 100.0);

    // 3. `inkless eval examples/06_india_political_map.ink --strict` (uses `use_base(...)`)
    let map_svg = out.join("india_map.svg");
    let map_png = out.join("india_map.png");
    let eval_out = Command::new(bin())
        .args([
            "eval",
            root.join("examples/06_india_political_map.ink")
                .to_str()
                .unwrap(),
            "--strict",
            "--out",
            &format!("{},{}", map_svg.display(), map_png.display()),
        ])
        .output()
        .unwrap();
    assert!(
        eval_out.status.success(),
        "stderr={}",
        String::from_utf8_lossy(&eval_out.stderr)
    );
    let svg_str = fs::read_to_string(&map_svg).unwrap();
    assert!(svg_str.contains("id=\"IN-LA\""));
    assert!(svg_str.contains("id=\"IN-AN\""));
    assert!(svg_str.contains("POLITICAL MAP OF INDIA"));
    assert_eq!(&fs::read(&map_png).unwrap()[0..8], b"\x89PNG\r\n\x1a\n");

    // 4. Sandboxed MCP session can still load `library:maps/india_political` safely
    let mut child = Command::new(bin())
        .args(["mcp", "--root", out.to_str().unwrap()])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    let reqs = concat!(
        "{\"jsonrpc\":\"2.0\",\"id\":1,\"method\":\"initialize\",\"params\":{}}\n",
        "{\"jsonrpc\":\"2.0\",\"id\":2,\"method\":\"tools/call\",\"params\":{\"name\":\"tx\",\"arguments\":{\"op\":\"load\",\"path\":\"library:maps/india_political\"}}}\n",
        "{\"jsonrpc\":\"2.0\",\"id\":3,\"method\":\"tools/call\",\"params\":{\"name\":\"inspect\",\"arguments\":{\"mode\":\"summary\",\"id\":\"IN-DL\"}}}\n"
    );
    child
        .stdin
        .as_mut()
        .unwrap()
        .write_all(reqs.as_bytes())
        .unwrap();
    drop(child.stdin.take());
    let mcp_res = child.wait_with_output().unwrap();
    assert!(mcp_res.status.success());
    let mcp_out = String::from_utf8(mcp_res.stdout).unwrap();
    assert!(!mcp_out.contains("\"isError\":true"), "mcp_out={mcp_out}");
    assert!(
        mcp_out.contains("ok") && mcp_out.contains("true"),
        "mcp_out={mcp_out}"
    );
    assert!(mcp_out.contains("IN-DL"), "mcp_out={mcp_out}");

    let _ = fs::remove_dir_all(&out);
}
