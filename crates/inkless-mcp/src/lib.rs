//! Pure-Rust stdio JSON-RPC 2.0 MCP server, path sandboxing, and shared export executor
//! for `inkless` (zero external crates).

pub mod export;
pub mod json;
pub mod sandbox;
pub mod server;

pub use export::{execute_export, export_audit, infer_export_format};
pub use json::{base64_encode, parse_json, JsonValue};
pub use sandbox::PathPolicy;
pub use server::{run_io, run_stdio, tools_schema_json, McpServer, McpServerConfig};

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;
    use std::path::PathBuf;
    use std::sync::atomic::{AtomicU64, Ordering};

    static TEST_COUNTER: AtomicU64 = AtomicU64::new(0);

    fn temp_dir(prefix: &str) -> PathBuf {
        let id = TEST_COUNTER.fetch_add(1, Ordering::Relaxed);
        let dir = std::env::temp_dir().join(format!(
            "inkless_mcp_test_{prefix}_{}_{}",
            std::process::id(),
            id
        ));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn json_parse_serialize_roundtrip_and_base64() {
        let raw = r#"{"str":"hello\n\"world\"\u0021\uD83D\uDE00","num":-12.5e2,"int":42,"bools":[true,false,null],"nested":{"empty":[],"obj":{}}}"#;
        let val = parse_json(raw).unwrap();
        assert_eq!(
            val.get("str").and_then(JsonValue::as_str),
            Some("hello\n\"world\"!😀")
        );
        assert_eq!(val.get("num").and_then(JsonValue::as_f64), Some(-1250.0));
        assert_eq!(val.get("int").and_then(JsonValue::as_u32), Some(42));
        assert_eq!(
            val.get("bools")
                .and_then(JsonValue::as_array)
                .map(|a| a.len()),
            Some(3)
        );
        assert_eq!(
            val.get("bools")
                .and_then(JsonValue::as_array)
                .and_then(|a| a[0].as_bool()),
            Some(true)
        );

        let serialized = val.to_json_string();
        let reparsed = parse_json(&serialized).unwrap();
        assert_eq!(val, reparsed);

        // Invalid JSON checks
        assert!(parse_json("{\"a\":1} trailing").is_err());
        assert!(parse_json("\"\\uD800\"").is_err());
        assert!(parse_json("01").is_err());

        // RFC 4648 base64 vectors
        assert_eq!(base64_encode(b""), "");
        assert_eq!(base64_encode(b"f"), "Zg==");
        assert_eq!(base64_encode(b"fo"), "Zm8=");
        assert_eq!(base64_encode(b"foo"), "Zm9v");
        assert_eq!(base64_encode(b"foobar"), "Zm9vYmFy");
    }

    #[test]
    fn path_sandbox_allows_inside_and_rejects_traversal_escape() {
        let root = temp_dir("sandbox");
        let sub = root.join("nested");
        fs::create_dir_all(&sub).unwrap();
        let policy = PathPolicy {
            roots: vec![root.clone()],
        };

        // Allowed inside root (existing and non-existent subdirectories)
        assert!(policy.resolve_write(root.join("ok.svg")).is_ok());
        assert!(policy.resolve_write(root.join("new/dir/ok.png")).is_ok());
        assert!(policy.resolve_write("relative_ok.svg").is_ok());

        // Rejected traversal escapes
        assert!(policy.resolve_write(root.join("../escape.svg")).is_err());
        assert!(policy.resolve_write(sub.join("../../escape.svg")).is_err());
        assert!(policy.resolve_read("/etc/passwd").is_err());
        assert!(policy.resolve_write("../escape_rel.svg").is_err());

        // Unrestricted policy permits any path
        let open = PathPolicy::unrestricted();
        assert!(open.resolve_read("/etc/passwd").is_ok());

        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn mcp_full_protocol_lifecycle_and_schema_budget() {
        let root = temp_dir("lifecycle");
        let mut srv = McpServer::with_policy(PathPolicy {
            roots: vec![root.clone()],
        });

        // 1. initialize
        let init_resp = srv
            .handle_message(r#"{"jsonrpc":"2.0","id":1,"method":"initialize","params":{}}"#)
            .unwrap();
        let init_json = parse_json(&init_resp).unwrap();
        assert_eq!(
            init_json
                .get("result")
                .and_then(|r| r.get("protocolVersion"))
                .and_then(JsonValue::as_str),
            Some("2024-11-05")
        );
        assert_eq!(
            init_json
                .get("result")
                .and_then(|r| r.get("serverInfo"))
                .and_then(|s| s.get("name"))
                .and_then(JsonValue::as_str),
            Some("inkless-mcp")
        );

        // 2. notifications/initialized -> None
        assert!(srv
            .handle_message(r#"{"jsonrpc":"2.0","method":"notifications/initialized"}"#)
            .is_none());

        // 3. ping
        let ping_resp = srv
            .handle_message(r#"{"jsonrpc":"2.0","id":2,"method":"ping"}"#)
            .unwrap();
        assert!(parse_json(&ping_resp).unwrap().get("result").is_some());

        // 4. tools/list — verify exactly 4 tools and compact schema budget (< 4,000 B!)
        let list_resp = srv
            .handle_message(r#"{"jsonrpc":"2.0","id":3,"method":"tools/list"}"#)
            .unwrap();
        let list_json = parse_json(&list_resp).unwrap();
        let tools = list_json
            .get("result")
            .and_then(|r| r.get("tools"))
            .and_then(JsonValue::as_array)
            .unwrap();
        assert_eq!(tools.len(), 4);
        let schema_bytes = tools_schema_json().to_json_string().len();
        assert!(
            schema_bytes < 3_500,
            "MCP tool schema too large: {schema_bytes} bytes"
        );

        // 5. eval DSL + preview + audit
        let eval_req = JsonValue::object(vec![
            ("jsonrpc", JsonValue::from("2.0")),
            ("id", JsonValue::from(4i64)),
            ("method", JsonValue::from("tools/call")),
            (
                "params",
                JsonValue::object(vec![
                    ("name", JsonValue::from("eval")),
                    (
                        "arguments",
                        JsonValue::object(vec![
                            (
                                "code",
                                JsonValue::from(
                                    r##"
                                    canvas(400, 240, bg="#ffffff")
                                    card = rect(20, 20, 360, 200, rx=12) | fill("#2563eb")
                                    title = text("Hello", x=200, y=130, size=24, anchor="middle") | fill("#ffffff")
                                    assert inside("card", canvas)
                                    assert contrast("#ffffff", "#2563eb") >= 4.5
                                    "##,
                                ),
                            ),
                            ("preview", JsonValue::Bool(true)),
                            ("audit", JsonValue::Bool(true)),
                        ]),
                    ),
                ]),
            ),
        ]);
        let eval_resp = srv.handle_message(&eval_req.to_json_string()).unwrap();
        let eval_json = parse_json(&eval_resp).unwrap();
        let content = eval_json
            .get("result")
            .and_then(|r| r.get("content"))
            .and_then(JsonValue::as_array)
            .unwrap();
        // Text summary + preview PNG + audit PNG
        assert_eq!(content.len(), 3);
        let summary = parse_json(content[0].get("text").unwrap().as_str().unwrap()).unwrap();
        assert_eq!(
            summary.get("assertions_passed").and_then(JsonValue::as_u32),
            Some(2)
        );
        // Clean doc omits lint field (0 extra tokens!)
        assert!(summary.get("lint").is_none());
        assert_eq!(
            content[1].get("mimeType").and_then(JsonValue::as_str),
            Some("image/png")
        );
        assert_eq!(
            content[2].get("mimeType").and_then(JsonValue::as_str),
            Some("image/png")
        );

        // 6. tx checkpoint -> mutate -> inspect -> rollback
        let cp_resp = srv
            .handle_message(
                r#"{"jsonrpc":"2.0","id":5,"method":"tools/call","params":{"name":"tx","arguments":{"op":"checkpoint","name":"v1"}}}"#,
            )
            .unwrap();
        assert!(parse_json(&cp_resp)
            .unwrap()
            .get("result")
            .and_then(|r| r.get("isError"))
            .is_none());

        srv.handle_message(
            r##"{"jsonrpc":"2.0","id":6,"method":"tools/call","params":{"name":"eval","arguments":{"actions":"select-by-id:card; object-set-property:fill,#ef4444"}}}"##,
        )
        .unwrap();

        let insp_resp = srv
            .handle_message(
                r#"{"jsonrpc":"2.0","id":7,"method":"tools/call","params":{"name":"inspect","arguments":{"mode":"summary","id":"card"}}}"#,
            )
            .unwrap();
        let insp_txt = parse_json(&insp_resp)
            .unwrap()
            .get("result")
            .and_then(|r| r.get("content"))
            .and_then(JsonValue::as_array)
            .unwrap()[0]
            .get("text")
            .unwrap()
            .as_str()
            .unwrap()
            .to_string();
        assert!(insp_txt.contains("#ef4444"));

        // Rollback to v1 restores #2563eb
        srv.handle_message(
            r#"{"jsonrpc":"2.0","id":8,"method":"tools/call","params":{"name":"tx","arguments":{"op":"rollback","name":"v1"}}}"#,
        )
        .unwrap();
        assert_eq!(
            srv.session()
                .document()
                .find_by_id("card")
                .unwrap()
                .get_style_prop("fill")
                .as_deref(),
            Some("#2563eb")
        );

        // 7. export PNG, PDF, Plain SVG (with text_to_path preserving live <text>!)
        let out_svg = root.join("out/design.svg");
        let out_png = root.join("out/design.png");
        let out_pdf = root.join("out/design.pdf");
        let export_req = JsonValue::object(vec![
            ("jsonrpc", JsonValue::from("2.0")),
            ("id", JsonValue::from(9i64)),
            ("method", JsonValue::from("tools/call")),
            (
                "params",
                JsonValue::object(vec![
                    ("name", JsonValue::from("export")),
                    (
                        "arguments",
                        JsonValue::object(vec![
                            (
                                "paths",
                                JsonValue::Array(vec![
                                    JsonValue::from(out_svg.to_string_lossy().as_ref()),
                                    JsonValue::from(out_png.to_string_lossy().as_ref()),
                                    JsonValue::from(out_pdf.to_string_lossy().as_ref()),
                                ]),
                            ),
                            ("plain", JsonValue::Bool(true)),
                            ("text_to_path", JsonValue::Bool(true)),
                        ]),
                    ),
                ]),
            ),
        ]);
        let exp_resp = srv.handle_message(&export_req.to_json_string()).unwrap();
        let exp_json = parse_json(&exp_resp).unwrap();
        assert!(exp_json
            .get("result")
            .and_then(|r| r.get("isError"))
            .is_none());

        let svg_bytes = fs::read_to_string(&out_svg).unwrap();
        assert!(!svg_bytes.contains("xmlns:inkscape"));
        assert!(!svg_bytes.contains("<text"));
        // Live document MUST still have <text id="title">!
        assert_eq!(
            srv.session().document().find_by_id("title").unwrap().tag,
            "text"
        );

        let png_bytes = fs::read(&out_png).unwrap();
        assert!(png_bytes.starts_with(&[137, 80, 78, 71, 13, 10, 26, 10]));
        let pdf_bytes = fs::read(&out_pdf).unwrap();
        assert!(pdf_bytes.starts_with(b"%PDF-1.4\n"));

        // 8. Export escape attempt rejected by sandbox
        let bad_export = JsonValue::object(vec![
            ("jsonrpc", JsonValue::from("2.0")),
            ("id", JsonValue::from(10i64)),
            ("method", JsonValue::from("tools/call")),
            (
                "params",
                JsonValue::object(vec![
                    ("name", JsonValue::from("export")),
                    (
                        "arguments",
                        JsonValue::object(vec![(
                            "paths",
                            JsonValue::Array(vec![JsonValue::from("../evil.svg")]),
                        )]),
                    ),
                ]),
            ),
        ]);
        let bad_resp = srv.handle_message(&bad_export.to_json_string()).unwrap();
        let bad_json = parse_json(&bad_resp).unwrap();
        assert_eq!(
            bad_json
                .get("result")
                .and_then(|r| r.get("isError"))
                .and_then(JsonValue::as_bool),
            Some(true)
        );

        // 9. Test LSP Content-Length framing through run_io
        let ping_body = r#"{"jsonrpc":"2.0","id":11,"method":"ping"}"#;
        let framed = format!("Content-Length: {}\r\n\r\n{ping_body}", ping_body.len());
        let mut cursor = std::io::Cursor::new(framed.into_bytes());
        let mut out_buf = Vec::new();
        run_io(&mut srv, &mut cursor, &mut out_buf).unwrap();
        let out_str = String::from_utf8(out_buf).unwrap();
        assert!(out_str.starts_with("Content-Length: "));
        assert!(out_str.contains(r#""id":11"#));

        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn mcp_inspect_modes_tx_ops_inline_export_and_strict_rollback() {
        let mut srv = McpServer::with_policy(PathPolicy::unrestricted());

        // tx load inline SVG
        let load_req = JsonValue::object(vec![
            ("jsonrpc", JsonValue::from("2.0")),
            ("id", JsonValue::from(1i64)),
            ("method", JsonValue::from("tools/call")),
            (
                "params",
                JsonValue::object(vec![
                    ("name", JsonValue::from("tx")),
                    (
                        "arguments",
                        JsonValue::object(vec![
                            ("op", JsonValue::from("load")),
                            (
                                "svg",
                                JsonValue::from(
                                    r##"<svg xmlns="http://www.w3.org/2000/svg" xmlns:inkscape="http://www.inkscape.org/namespaces/inkscape" width="200" height="100" viewBox="0 0 200 100"><g id="l1" inkscape:groupmode="layer" inkscape:label="Base"><rect id="r1" x="10" y="10" width="50" height="40" fill="#111111"/></g></svg>"##,
                                ),
                            ),
                        ]),
                    ),
                ]),
            ),
        ]);
        let resp = parse_json(&srv.handle_message(&load_req.to_json_string()).unwrap()).unwrap();
        assert!(resp.get("result").and_then(|r| r.get("isError")).is_none());

        // inspect query / lint / layers / svg(optimized)
        for (id, mode, fmt) in [
            (2i64, "query", None),
            (3, "lint", None),
            (4, "layers", None),
            (5, "svg", Some("optimized")),
        ] {
            let mut a = vec![("mode", JsonValue::from(mode))];
            if let Some(f) = fmt {
                a.push(("format", JsonValue::from(f)));
            }
            let req = JsonValue::object(vec![
                ("jsonrpc", JsonValue::from("2.0")),
                ("id", JsonValue::from(id)),
                ("method", JsonValue::from("tools/call")),
                (
                    "params",
                    JsonValue::object(vec![
                        ("name", JsonValue::from("inspect")),
                        ("arguments", JsonValue::object(a)),
                    ]),
                ),
            ]);
            let r = parse_json(&srv.handle_message(&req.to_json_string()).unwrap()).unwrap();
            let txt = r
                .get("result")
                .and_then(|res| res.get("content"))
                .and_then(JsonValue::as_array)
                .unwrap()[0]
                .get("text")
                .and_then(JsonValue::as_str)
                .unwrap();
            match mode {
                "query" => assert!(txt.contains("r1,10,10,50,40")),
                "lint" => assert!(txt.contains(r#""clean":true"#)),
                "layers" => assert!(txt.contains("Base")),
                "svg" => assert!(!txt.contains("xmlns:inkscape")),
                _ => {}
            }
        }

        // Strict eval failure returns isError: true and does not mutate doc
        let bad_eval = srv
            .handle_message(
                r##"{"jsonrpc":"2.0","id":6,"method":"tools/call","params":{"name":"eval","arguments":{"code":"extra = rect(180,10,50,50)\nassert inside(\"extra\", canvas)"}}}"##,
            )
            .unwrap();
        assert_eq!(
            parse_json(&bad_eval)
                .unwrap()
                .get("result")
                .and_then(|r| r.get("isError"))
                .and_then(JsonValue::as_bool),
            Some(true)
        );
        assert!(srv.session().document().find_by_id("extra").is_none());

        // Valid eval -> tx undo -> tx redo -> tx reset
        srv.handle_message(
            r##"{"jsonrpc":"2.0","id":7,"method":"tools/call","params":{"name":"eval","arguments":{"code":"dot = circle(120, 50, 15) | fill(\"#2563eb\")"}}}"##,
        )
        .unwrap();
        assert!(srv.session().document().find_by_id("dot").is_some());

        srv.handle_message(
            r#"{"jsonrpc":"2.0","id":8,"method":"tools/call","params":{"name":"tx","arguments":{"op":"undo"}}}"#,
        )
        .unwrap();
        assert!(srv.session().document().find_by_id("dot").is_none());

        srv.handle_message(
            r#"{"jsonrpc":"2.0","id":9,"method":"tools/call","params":{"name":"tx","arguments":{"op":"redo"}}}"#,
        )
        .unwrap();
        assert!(srv.session().document().find_by_id("dot").is_some());

        // export inline_png + audit_size with drawing area & background
        let exp = srv
            .handle_message(
                r##"{"jsonrpc":"2.0","id":10,"method":"tools/call","params":{"name":"export","arguments":{"area":"drawing","background":"#ffffff","inline_png":true,"audit_size":300}}}"##,
            )
            .unwrap();
        let exp_content = parse_json(&exp)
            .unwrap()
            .get("result")
            .and_then(|r| r.get("content"))
            .and_then(JsonValue::as_array)
            .unwrap()
            .to_vec();
        assert_eq!(exp_content.len(), 3);
        assert_eq!(
            exp_content[1].get("mimeType").and_then(JsonValue::as_str),
            Some("image/png")
        );
        assert_eq!(
            exp_content[2].get("mimeType").and_then(JsonValue::as_str),
            Some("image/png")
        );

        // tx reset
        srv.handle_message(
            r#"{"jsonrpc":"2.0","id":11,"method":"tools/call","params":{"name":"tx","arguments":{"op":"reset","width":640,"height":480}}}"#,
        )
        .unwrap();
        assert_eq!(srv.session().document().width(), 640.0);
        assert_eq!(srv.session().document().height(), 480.0);
    }
}
