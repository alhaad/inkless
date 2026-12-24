//! `inkless` binary — drop-in headless Inkscape CLI and AI-agent vector toolkit.

mod commands;
mod inkscape;
mod spec;

use std::io::{self, Write};

use commands::{
    run_actions_cmd, run_convert, run_eval, run_inspect, run_library, run_lint, run_mcp,
};
use inkscape::run_inkscape_mode;
use spec::{HELP_TEXT, SPEC_TEXT};

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let stdout = io::stdout();
    let stderr = io::stderr();
    let mut out = stdout.lock();
    let mut err = stderr.lock();
    let code = run_cli(&args, None, &mut out, &mut err);
    drop(out);
    drop(err);
    if code != 0 {
        std::process::exit(code);
    }
}

/// Top-level CLI dispatcher supporting both modern agent subcommands and drop-in Inkscape flags.
pub fn run_cli(
    args: &[String],
    stdin_bytes: Option<&[u8]>,
    out: &mut dyn Write,
    err: &mut dyn Write,
) -> i32 {
    let Some(first) = args.first() else {
        let _ = writeln!(out, "{HELP_TEXT}");
        return 0;
    };

    match first.as_str() {
        "eval" => run_eval(&args[1..], stdin_bytes, out, err),
        "actions" => run_actions_cmd(&args[1..], stdin_bytes, out, err),
        "inspect" => run_inspect(&args[1..], stdin_bytes, out, err),
        "lint" => run_lint(&args[1..], stdin_bytes, out, err),
        "convert" => run_convert(&args[1..], stdin_bytes, out, err),
        "library" => run_library(&args[1..], out, err),
        "spec" => {
            let _ = write!(out, "{SPEC_TEXT}");
            0
        }
        "mcp" => run_mcp(&args[1..], err),
        _ => run_inkscape_mode(args, stdin_bytes, out, err),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;
    use std::path::PathBuf;
    use std::sync::atomic::{AtomicU64, Ordering};

    use inkless_mcp::{parse_json, JsonValue};

    static CLI_TEST_ID: AtomicU64 = AtomicU64::new(0);

    fn temp_dir(name: &str) -> PathBuf {
        let n = CLI_TEST_ID.fetch_add(1, Ordering::Relaxed);
        let dir = std::env::temp_dir().join(format!(
            "inkless_cli_test_{name}_{}_{}",
            std::process::id(),
            n
        ));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    fn sv(items: &[&str]) -> Vec<String> {
        items.iter().map(|s| s.to_string()).collect()
    }

    fn sample_svg() -> &'static str {
        r##"<svg xmlns="http://www.w3.org/2000/svg"
            xmlns:inkscape="http://www.inkscape.org/namespaces/inkscape"
            xmlns:sodipodi="http://sodipodi.sourceforge.net/DTD/sodipodi-0.dtd"
            width="300" height="200" viewBox="0 0 300 200">
            <sodipodi:namedview id="nv1"/>
            <g id="layer1" inkscape:groupmode="layer" inkscape:label="Art">
                <rect id="box1" x="20" y="30" width="80" height="60" fill="#2563eb"/>
                <text id="lbl1" x="30" y="150" font-size="20" fill="#111111">Hello</text>
            </g>
        </svg>"##
    }

    fn run_capture(args: &[&str], stdin: Option<&[u8]>) -> (i32, String, String) {
        let mut out = Vec::new();
        let mut err = Vec::new();
        let code = run_cli(&sv(args), stdin, &mut out, &mut err);
        (
            code,
            String::from_utf8_lossy(&out).into_owned(),
            String::from_utf8_lossy(&err).into_owned(),
        )
    }

    #[test]
    fn inkscape_dropin_query_all_and_query_id() {
        let dir = temp_dir("query");
        let svg_path = dir.join("in.svg");
        fs::write(&svg_path, sample_svg()).unwrap();
        let p = svg_path.to_str().unwrap();

        let (code, stdout, stderr) = run_capture(&[p, "--query-all"], None);
        assert_eq!(code, 0, "stderr={stderr}");
        assert!(stdout.contains("box1,20,30,80,60"), "stdout={stdout}");

        let (code, stdout, stderr) =
            run_capture(&[p, "--query-id=box1", "-X", "-Y", "-W", "-H"], None);
        assert_eq!(code, 0, "stderr={stderr}");
        assert_eq!(
            stdout.lines().collect::<Vec<_>>(),
            vec!["20", "30", "80", "60"]
        );

        // Stdin `--pipe` support
        let (code, stdout, _) = run_capture(&["--pipe", "-S"], Some(sample_svg().as_bytes()));
        assert_eq!(code, 0);
        assert!(stdout.contains("box1,20,30,80,60"));

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn inkscape_dropin_plain_svg_multi_export_and_actions() {
        let dir = temp_dir("inkscape_export");
        let svg_path = dir.join("logo.svg");
        fs::write(&svg_path, sample_svg()).unwrap();
        let p = svg_path.to_str().unwrap();

        // 1. --export-plain-svg + --export-text-to-path
        let plain_out = dir.join("plain.svg");
        let (code, _, stderr) = run_capture(
            &[
                p,
                "--export-plain-svg",
                "--export-text-to-path",
                "-o",
                plain_out.to_str().unwrap(),
            ],
            None,
        );
        assert_eq!(code, 0, "stderr={stderr}");
        let plain_str = fs::read_to_string(&plain_out).unwrap();
        assert!(!plain_str.contains("xmlns:inkscape"));
        assert!(!plain_str.contains("sodipodi:namedview"));
        assert!(!plain_str.contains("<text"));

        // 2. --export-type=png,pdf (multi-format in one invocation!)
        let (code, _, stderr) = run_capture(
            &[
                p,
                "--export-type=png,pdf",
                "--export-dpi=96",
                "--export-background=#ffffff",
                "--export-background-opacity=1",
                "--batch-process",
            ],
            None,
        );
        assert_eq!(code, 0, "stderr={stderr}");
        let png = fs::read(dir.join("logo.png")).unwrap();
        let pdf = fs::read(dir.join("logo.pdf")).unwrap();
        assert!(png.starts_with(&[137, 80, 78, 71, 13, 10, 26, 10]));
        assert!(pdf.starts_with(b"%PDF-1.4\n"));

        // 3. --actions with DOM mutation and -o export
        let act_out = dir.join("mutated.svg");
        let (code, _, stderr) = run_capture(
            &[
                p,
                "--actions=select-by-id:box1; object-set-property:fill,#ff0000",
                "--export-filename",
                act_out.to_str().unwrap(),
            ],
            None,
        );
        assert_eq!(code, 0, "stderr={stderr}");
        let mutated = fs::read_to_string(&act_out).unwrap();
        assert!(mutated.contains("#ff0000"));

        // 4. -V / --version
        let (code, stdout, _) = run_capture(&["-V"], None);
        assert_eq!(code, 0);
        assert!(stdout.contains("inkless"));

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn subcommand_eval_strict_pass_fail_and_exports() {
        let dir = temp_dir("eval");
        let out_svg = dir.join("card.svg");
        let out_png = dir.join("card.png");
        let audit_png = dir.join("audit.png");

        let ok_script = r##"
            canvas(320, 180, bg="#ffffff")
            card = rect(20, 20, 280, 140, rx=10) | fill("#2563eb")
            assert inside("card", canvas)
            assert contrast("#ffffff", "#2563eb") >= 4.5
        "##;

        let out_arg = format!("{},{}", out_svg.display(), out_png.display());
        let (code, stdout, stderr) = run_capture(
            &[
                "eval",
                "--out",
                &out_arg,
                "--audit",
                audit_png.to_str().unwrap(),
                "--json",
            ],
            Some(ok_script.as_bytes()),
        );
        assert_eq!(code, 0, "stderr={stderr}");
        let json = parse_json(&stdout).unwrap();
        assert_eq!(json.get("ok").and_then(JsonValue::as_bool), Some(true));
        assert_eq!(
            json.get("assertions_passed").and_then(JsonValue::as_u32),
            Some(2)
        );
        assert!(out_svg.exists());
        assert!(fs::read(&out_png)
            .unwrap()
            .starts_with(&[137, 80, 78, 71, 13, 10, 26, 10]));
        assert!(fs::read(&audit_png)
            .unwrap()
            .starts_with(&[137, 80, 78, 71, 13, 10, 26, 10]));

        // Strict assertion failure MUST exit with code 3!
        let bad_script = r##"
            canvas(200, 200)
            bad = rect(180, 10, 80, 40) | fill("#ef4444")
            assert inside("bad", canvas), "overflows right edge"
        "##;
        let (code, _, stderr) = run_capture(&["eval"], Some(bad_script.as_bytes()));
        assert_eq!(code, 3, "stderr={stderr}");
        assert!(stderr.contains("overflows right edge"), "stderr={stderr}");

        // --no-strict succeeds with warning
        let (code, _, stderr) = run_capture(&["eval", "--no-strict"], Some(bad_script.as_bytes()));
        assert_eq!(code, 0, "stderr={stderr}");
        assert!(stderr.contains("warn:"), "stderr={stderr}");

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn subcommands_actions_inspect_lint_convert_and_spec() {
        let dir = temp_dir("subcmds");
        let good_svg = dir.join("good.svg");
        fs::write(&good_svg, sample_svg()).unwrap();
        let gp = good_svg.to_str().unwrap();

        // actions
        let act_out = dir.join("act.svg");
        let (code, stdout, stderr) = run_capture(
            &[
                "actions",
                gp,
                "--actions",
                "select-by-id:box1; query-width; object-set-property:fill,#10b981",
                "-o",
                act_out.to_str().unwrap(),
            ],
            None,
        );
        assert_eq!(code, 0, "stderr={stderr}");
        assert_eq!(stdout.trim(), "80");
        assert!(fs::read_to_string(&act_out).unwrap().contains("#10b981"));

        // inspect
        let (code, stdout, stderr) = run_capture(&["inspect", gp, "--layers", "--json"], None);
        assert_eq!(code, 0, "stderr={stderr}");
        let layers = parse_json(&stdout).unwrap();
        assert_eq!(layers.as_array().unwrap().len(), 1);

        let (code, stdout, stderr) = run_capture(&["inspect", gp, "--id", "box1", "--json"], None);
        assert_eq!(code, 0, "stderr={stderr}");
        assert_eq!(
            parse_json(&stdout)
                .unwrap()
                .get("tag")
                .and_then(JsonValue::as_str),
            Some("rect")
        );

        // lint clean
        let (code, stdout, _) = run_capture(&["lint", gp, "--strict"], None);
        assert_eq!(code, 0);
        assert_eq!(stdout.trim(), "clean");

        // lint --strict with Error (BROKEN_REF / DUPLICATE_ID) -> exit code 2!
        let bad_svg = dir.join("bad.svg");
        fs::write(
            &bad_svg,
            r##"<svg xmlns="http://www.w3.org/2000/svg" width="100" height="100">
                <rect id="dup" x="0" y="0" width="20" height="20" fill="url(#missing)"/>
                <rect id="dup" x="30" y="0" width="20" height="20"/>
            </svg>"##,
        )
        .unwrap();
        let (code, stdout, _) = run_capture(
            &["lint", bad_svg.to_str().unwrap(), "--strict", "--json"],
            None,
        );
        assert_eq!(code, 2, "stdout={stdout}");
        let lint_json = parse_json(&stdout).unwrap();
        assert_eq!(
            lint_json.get("clean").and_then(JsonValue::as_bool),
            Some(false)
        );
        assert!(lint_json.get("errors").and_then(JsonValue::as_u32).unwrap() >= 1);

        // convert multi-output + audit
        let c_png = dir.join("c.png");
        let c_pdf = dir.join("c.pdf");
        let c_svg = dir.join("c.svg");
        let c_aud = dir.join("c_audit.png");
        let multi = format!(
            "{},{},{}",
            c_png.display(),
            c_pdf.display(),
            c_svg.display()
        );
        let (code, _, stderr) = run_capture(
            &[
                "convert",
                gp,
                "-o",
                &multi,
                "--optimized",
                "--area",
                "drawing",
                "--bg",
                "#ffffff",
                "--audit",
                c_aud.to_str().unwrap(),
            ],
            None,
        );
        assert_eq!(code, 0, "stderr={stderr}");
        assert!(fs::read(&c_png)
            .unwrap()
            .starts_with(&[137, 80, 78, 71, 13, 10, 26, 10]));
        assert!(fs::read(&c_pdf).unwrap().starts_with(b"%PDF-1.4\n"));
        assert!(!fs::read_to_string(&c_svg)
            .unwrap()
            .contains("xmlns:inkscape"));
        assert!(fs::read(&c_aud)
            .unwrap()
            .starts_with(&[137, 80, 78, 71, 13, 10, 26, 10]));

        // spec
        let (code, stdout, _) = run_capture(&["spec"], None);
        assert_eq!(code, 0);
        assert!(stdout.contains("inkless spec"));
        assert!(stdout.contains("assert inside"));
        assert!(stdout.contains("MCP (4 tools)"));

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn inkscape_flag_parsing_both_forms_and_file_eval() {
        // Test both `--flag=val` and `--flag val` forms
        let parsed = inkscape::parse_inkscape_args(&sv(&[
            "input.svg",
            "-o",
            "out.png",
            "--export-area=10:20:110:120",
            "--export-id",
            "hero",
            "--export-id-only",
            "-d",
            "192",
            "-w",
            "640",
            "-h",
            "480",
            "-b",
            "#ffffff",
            "-y",
            "0.5",
            "-T",
            "--batch-process",
        ]))
        .unwrap();
        assert_eq!(parsed.input.as_deref(), Some("input.svg"));
        assert_eq!(parsed.export_filename.as_deref(), Some("out.png"));
        assert_eq!(parsed.export_id.as_deref(), Some("hero"));
        assert!(parsed.export_id_only);
        assert_eq!(parsed.export_dpi, 192.0);
        assert_eq!(parsed.export_width, Some(640));
        assert_eq!(parsed.export_height, Some(480));
        assert!(parsed.export_text_to_path);
        assert_eq!(parsed.export_background_opacity, Some(0.5));

        // Bare -h shows help
        let help_parsed = inkscape::parse_inkscape_args(&sv(&["-h"])).unwrap();
        assert!(help_parsed.show_help);

        // File-based eval with `--in` existing SVG
        let dir = temp_dir("file_eval");
        let in_svg = dir.join("base.svg");
        let script_file = dir.join("edit.ink");
        let out_svg = dir.join("edited.svg");
        fs::write(&in_svg, sample_svg()).unwrap();
        fs::write(
            &script_file,
            r##"select("#box1") | fill("#7c3aed")
assert bbox("box1").w == 80"##,
        )
        .unwrap();

        let (code, stdout, stderr) = run_capture(
            &[
                "eval",
                script_file.to_str().unwrap(),
                "--in",
                in_svg.to_str().unwrap(),
                "--out",
                out_svg.to_str().unwrap(),
                "--plain",
            ],
            None,
        );
        assert_eq!(code, 0, "stderr={stderr}");
        assert!(stdout.contains("assertions=1"), "stdout={stdout}");
        let edited = fs::read_to_string(&out_svg).unwrap();
        assert!(edited.contains("#7c3aed"));
        assert!(!edited.contains("xmlns:inkscape"));

        let _ = fs::remove_dir_all(&dir);
    }
}
