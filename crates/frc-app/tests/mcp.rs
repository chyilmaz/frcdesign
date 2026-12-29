//! The connection for MCP clients: the protocol, who may enter, and how changes arrive.

use frc_app::mcp::stdio::Server;
use frc_app::{App, Places, Reply};
use serde_json::{Value, json};
use std::io::{Read, Write};
use std::net::TcpStream;
use std::path::{Path, PathBuf};
use std::sync::Arc;

fn folder() -> PathBuf {
    let dir = std::env::temp_dir().join(format!("frc-mcp-{}", frc_model::Id::new()));
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

fn app_in(data: &Path) -> Arc<App> {
    let geometry = std::env::var_os("FRC_GEOMETRY").expect("FRC_GEOMETRY must be the geometry program");
    Arc::new(App::new(Places { geometry: geometry.into(), data: data.into() }).unwrap())
}

fn call(app: &Arc<App>, name: &str, args: Value) -> Value {
    match app.invoke(name, &args) {
        Ok(Reply::Json(v)) => v,
        Ok(Reply::Bytes(_)) => panic!("{name} gave bytes"),
        Err(e) => panic!("{name}: {e}"),
    }
}

fn switch(app: &Arc<App>, on: bool, ask: bool) {
    let mut settings = call(app, "settings", json!({}))["settings"].clone();
    (settings["mcp"], settings["mcp_ask"]) = (json!(on), json!(ask));
    call(app, "set_settings", json!({ "settings": settings }));
}

/// A client of the earlier protocol
struct Client {
    server: Server,
    id: u64,
}

impl Client {
    fn new(data: &Path, name: &str) -> Self {
        let mut c = Client { server: Server::new(data), id: 0 };
        let r = c.ask("initialize", json!({ "protocolVersion": "2025-11-25", "capabilities": {}, "clientInfo": { "name": name, "version": "1" } }));
        assert_eq!(r["result"]["protocolVersion"], "2025-11-25");
        assert!(c.server.handle(&json!({ "jsonrpc": "2.0", "method": "notifications/initialized" })).is_none());
        c
    }

    fn ask(&mut self, method: &str, params: Value) -> Value {
        self.id += 1;
        let r = self.server.handle(&json!({ "jsonrpc": "2.0", "id": self.id, "method": method, "params": params })).expect("an answer");
        assert_eq!(r["id"], self.id);
        r
    }

    /// All texts of the answer, and true if the tool failed
    fn tool(&mut self, name: &str, args: Value) -> (String, bool) {
        let r = self.ask("tools/call", json!({ "name": name, "arguments": args }));
        let r = &r["result"];
        let texts: Vec<&str> = r["content"].as_array().unwrap_or_else(|| panic!("{r}")).iter().filter_map(|c| c["text"].as_str()).collect();
        (texts.join("\n"), r["isError"] == true)
    }

    fn good(&mut self, name: &str, args: Value) -> String {
        let (text, failed) = self.tool(name, args);
        assert!(!failed, "{name}: {text}");
        text
    }

    fn bad(&mut self, name: &str, args: Value) -> String {
        let (text, failed) = self.tool(name, args);
        assert!(failed, "{name} must fail: {text}");
        text
    }
}

fn plate(name: &str) -> Value {
    json!({ "name": name, "width_mm": 200, "height_mm": 100, "thickness_mm": 5, "holes": [{ "x_mm": 20, "y_mm": 20, "diameter_mm": 5 }] })
}

fn parts(app: &Arc<App>) -> Vec<String> {
    call(app, "state", json!({}))["document"]["parts"].as_array().unwrap().iter().map(|p| p["name"].as_str().unwrap().to_owned()).collect()
}

#[test]
fn the_protocol_without_a_handshake() {
    let mut s = Server::new(&folder());
    let meta = |version: &str| json!({ "io.modelcontextprotocol/protocolVersion": version, "io.modelcontextprotocol/clientCapabilities": {}, "io.modelcontextprotocol/clientInfo": { "name": "test", "version": "1" } });
    let mut ask = |method: &str, mut params: Value, meta: Value| {
        params["_meta"] = meta;
        s.handle(&json!({ "jsonrpc": "2.0", "id": "a", "method": method, "params": params })).unwrap()
    };
    let now = "2026-07-28";
    let r = ask("server/discover", json!({}), meta(now));
    assert!(r["result"]["supportedVersions"].as_array().unwrap().contains(&json!(now)), "{r}");
    assert_eq!((&r["id"], &r["result"]["resultType"], &r["result"]["cacheScope"]), (&json!("a"), &json!("complete"), &json!("public")));
    assert_eq!(r["result"]["_meta"]["io.modelcontextprotocol/serverInfo"]["name"], "frcdesign");
    assert!(r["result"]["instructions"].as_str().unwrap().contains("overview"));

    // The lists work while the application is closed
    let r = ask("tools/list", json!({}), meta(now));
    let tools = r["result"]["tools"].as_array().unwrap();
    assert!(tools.len() > 20 && r["result"]["ttlMs"].as_u64().is_some());
    assert_eq!(tools.iter().find(|t| t["name"] == "overview").unwrap()["annotations"]["readOnlyHint"], true);
    assert_eq!(tools.iter().find(|t| t["name"] == "delete").unwrap()["annotations"]["destructiveHint"], true);
    assert_eq!(ask("resources/list", json!({}), meta(now))["result"]["resources"].as_array().unwrap().len(), 3);
    let r = ask("prompts/get", json!({ "name": "design", "arguments": { "what": "an intake" } }), meta(now));
    assert!(r["result"]["messages"][0]["content"]["text"].as_str().unwrap().contains("an intake"));

    let r = ask("tools/list", json!({}), meta("1900-01-01"));
    assert_eq!((&r["error"]["code"], &r["error"]["data"]["requested"]), (&json!(-32022), &json!("1900-01-01")));
    assert_eq!(ask("tools/list", json!({}), json!({ "io.modelcontextprotocol/protocolVersion": now }))["error"]["code"], -32602, "without the capabilities");
    assert_eq!(ask("tools/list", json!({}), json!({}))["error"]["code"], -32602, "without a version");
    assert_eq!(ask("ping", json!({}), meta(now))["error"]["code"], -32601, "ping is not in this revision");
    for (method, params) in [("tools/call", json!({ "name": "format_disk" })), ("tools/call", json!({ "name": "overview", "arguments": [1] })), ("resources/read", json!({ "uri": "file:///etc/passwd" })), ("prompts/get", json!({ "name": "design" }))] {
        assert_eq!(ask(method, params, meta(now))["error"]["code"], -32602, "{method}");
    }
    let r = ask("subscriptions/listen", json!({ "notifications": { "toolsListChanged": true } }), meta(now));
    assert_eq!((&r["method"], &r["params"]["notifications"]), (&json!("notifications/subscriptions/acknowledged"), &json!({})));
    assert_eq!(r["params"]["_meta"]["io.modelcontextprotocol/subscriptionId"], "a");
}

#[test]
fn the_earlier_protocol() {
    let mut s = Server::new(&folder());
    let mut send = |m: Value| s.handle(&m);
    let code = |r: Option<Value>| r.unwrap()["error"]["code"].clone();
    assert_eq!(code(send(json!({ "jsonrpc": "2.0", "id": 1, "method": "tools/list" }))), -32602, "initialize comes first");
    for (wanted, given) in [("2024-11-05", "2024-11-05"), ("2025-06-18", "2025-06-18"), ("2031-01-01", "2025-11-25")] {
        let r = send(json!({ "jsonrpc": "2.0", "id": 1, "method": "initialize", "params": { "protocolVersion": wanted, "capabilities": {}, "clientInfo": { "name": "x", "version": "1" } } })).unwrap();
        assert_eq!(r["result"]["protocolVersion"], given);
        assert!(r["result"].get("resultType").is_none());
    }
    assert_eq!(send(json!({ "jsonrpc": "2.0", "id": 2, "method": "ping" })).unwrap()["result"], json!({}));
    assert_eq!(code(send(json!({ "jsonrpc": "2.0", "id": 2, "method": "resources/read", "params": { "uri": "x" } }))), -32002);
    assert_eq!(code(send(json!({ "jsonrpc": "2.0", "id": 2, "method": "no/such" }))), -32601);
    assert_eq!(code(send(json!({ "jsonrpc": "2.0", "id": null, "method": "ping" }))), -32600);
    assert_eq!(code(send(json!([1]))), -32600);
    assert!(send(json!({ "jsonrpc": "2.0", "method": "no/such/notification" })).is_none());
}

#[test]
fn a_closed_application_and_a_connection_that_is_off_are_explained() {
    let data = folder();
    let app = app_in(&data);
    let mut c = Client::new(&data, "claude-code");
    assert!(c.bad("overview", json!({})).contains("The connection is off"), "off is the normal state");
    assert!(!data.join("mcp.json").exists());
    switch(&app, true, false);
    c.good("overview", json!({}));
    assert_eq!(call(&app, "mcp", json!({}))["clients"], json!(["Claude Code"]));
    // The file of a run that ended by a crash
    let file = std::fs::read_to_string(data.join("mcp.json")).unwrap();
    app.disconnect();
    assert!(!data.join("mcp.json").exists());
    assert!(c.bad("overview", json!({})).contains("FRCDesign is not open"));
    std::fs::write(data.join("mcp.json"), &file).unwrap();
    assert!(c.bad("overview", json!({})).contains("FRCDesign is not open"));
    switch(&app, false, false);
    assert!(c.bad("overview", json!({})).contains("The connection is off"));
}

/// Sends a request as it is and gives the number of the answer
fn raw(port: u64, text: &str) -> String {
    let mut s = TcpStream::connect(("127.0.0.1", port as u16)).unwrap();
    s.write_all(text.as_bytes()).unwrap();
    let mut out = String::new();
    let _ = s.read_to_string(&mut out);
    out.split(' ').nth(1).unwrap_or("closed").to_owned()
}

#[test]
fn only_the_user_of_this_computer_may_enter() {
    let data = folder();
    let app = app_in(&data);
    switch(&app, true, false);
    let place = data.join("mcp.json");
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        assert_eq!(std::fs::metadata(&place).unwrap().permissions().mode() & 0o777, 0o600);
    }
    let file: Value = serde_json::from_str(&std::fs::read_to_string(&place).unwrap()).unwrap();
    let (port, key) = (file["port"].as_u64().unwrap(), file["key"].as_str().unwrap().to_owned());
    assert!(key.len() >= 40);
    let body = json!({ "client": "x", "tool": "create_plate", "arguments": plate("Intruder") }).to_string();
    let request = |method: &str, host: &str, key: &str, more: &str| {
        raw(port, &format!("{method} /call HTTP/1.1\r\nhost: {host}\r\nauthorization: Bearer {key}\r\n{more}content-length: {}\r\n\r\n{body}", body.len()))
    };
    let here = format!("127.0.0.1:{port}");
    assert_eq!(request("POST", &here, "wrong", ""), "401");
    assert_eq!(request("POST", &here, "", ""), "401");
    assert_eq!(request("POST", "evil.example", &key, ""), "403");
    assert_eq!(request("POST", &format!("evil.example:{port}"), &key, ""), "403", "a name that points to this computer");
    assert_eq!(request("POST", "127.0.0.1", &key, ""), "403", "without the port");
    assert_eq!(request("POST", &here, &key, "origin: https://evil.example\r\n"), "403");
    assert_eq!(request("POST", &here, &key, "origin: null\r\n"), "403");
    assert_eq!(request("GET", &here, &key, ""), "405");
    assert_eq!(request("POST", &here, &key, "host: evil.example\r\n"), "closed", "two hosts");
    assert_eq!(raw(port, &format!("POST /call HTTP/1.1\r\nhost: {here}\r\nauthorization: Bearer {key}\r\ncontent-length: 99999999999\r\n\r\n")), "closed", "too large");
    assert_eq!(raw(port, &format!("POST /call HTTP/1.1\r\nx: {}", "a".repeat(20_000))), "closed", "a head without an end");
    assert!(parts(&app).is_empty(), "nothing came in");
    assert_eq!(request("POST", &here, &key, ""), "200");
    assert_eq!(parts(&app), ["Intruder"], "the same request with the right key works");

    // The next time the key is another one, and the old door is closed
    switch(&app, false, false);
    assert!(TcpStream::connect(("127.0.0.1", port as u16)).is_err());
    switch(&app, true, false);
    let file: Value = serde_json::from_str(&std::fs::read_to_string(&place).unwrap()).unwrap();
    assert_ne!(file["key"], json!(key));
    let log = call(&app, "log", json!({})).to_string();
    assert!(log.contains("a request was refused") && !log.contains(&key));
}

#[test]
fn direct_changes_are_steps_and_edits_of_the_person_stay() {
    let data = folder();
    let app = app_in(&data);
    switch(&app, true, false);
    let mut c = Client::new(&data, "claude-code");
    let seen = call(&app, "mcp_wait", json!({}))["seq"].as_u64().unwrap();
    c.good("create_plate", plate("Base"));
    let state = call(&app, "state", json!({}));
    assert_eq!(state["undo"][0], "Claude Code: Add Base");
    // The window hears of it at once
    let told = call(&app, "mcp_wait", json!({ "seen": seen }));
    assert_eq!((&told["changes"][0]["who"], &told["changes"][0]["text"], &told["revision"]), (&json!("Claude Code"), &json!("Add Base"), &state["revision"]));

    // The person works between two calls
    call(&app, "run", json!({ "command": { "do": "set_project", "name": "Of the person" } }));
    let text = c.good("create_plate", plate("Second"));
    assert!(text.contains("The project changed after your last call"), "{text}");
    let state = call(&app, "state", json!({}));
    assert_eq!((state["document"]["name"].as_str(), parts(&app).len()), (Some("Of the person"), 2));
    // Undo takes only steps of the client
    assert!(c.good("undo", json!({ "steps": 10 })).contains("Add Second"));
    assert_eq!((call(&app, "state", json!({}))["document"]["name"].as_str(), parts(&app)), (Some("Of the person"), vec!["Base".into()]));
    assert!(c.bad("undo", json!({})).contains("no step of yours"));
    c.good("redo", json!({}));
    assert_eq!(parts(&app), ["Base", "Second"]);
    assert!(c.bad("redo", json!({})).contains("no step of yours"));

    // A tool that fails says why and changes nothing
    let before = call(&app, "state", json!({}))["revision"].clone();
    assert!(c.bad("create_plate", json!({ "name": "X" })).contains("thickness_mm"));
    assert_eq!(call(&app, "state", json!({}))["revision"], before);
    let log = call(&app, "log", json!({})).to_string();
    assert!(log.contains("Claude Code: create_plate Base") && log.contains("the number thickness_mm is missing"), "{log}");
}

#[test]
fn many_edits_at_the_same_time_are_all_there() {
    let data = folder();
    let app = app_in(&data);
    switch(&app, true, false);
    std::thread::scope(|s| {
        for name in ["one", "two"] {
            let data = &data;
            s.spawn(move || {
                let mut c = Client::new(data, name);
                for i in 0..8 {
                    c.good("create_plate", plate(&format!("{name} {i}")));
                }
            });
        }
        for i in 0..40 {
            let note = json!({ "do": "put_note", "note": { "id": frc_model::Id::new(), "name": format!("note {i}"), "text": "", "source": "person" } });
            call(&app, "run", json!({ "command": note }));
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
    });
    let d = call(&app, "state", json!({}))["document"].clone();
    assert_eq!((d["parts"].as_array().unwrap().len(), d["notes"].as_array().unwrap().len()), (16, 40));
}

#[test]
fn in_the_mode_ask_me_the_person_decides() {
    let data = folder();
    let app = app_in(&data);
    switch(&app, true, true);
    let mut c = Client::new(&data, "claude-code");
    assert!(c.good("create_plate", plate("Base")).contains("proposal with 1 changes"));
    c.good("create_plate", plate("Wrong"));
    assert!(parts(&app).is_empty(), "the project does not change before the decision");
    // The client sees its own draft
    assert!(c.good("overview", json!({})).contains("Wrong"));
    assert!(c.good("undo", json!({})).contains("Add Wrong"));
    assert!(!c.good("overview", json!({})).contains("Wrong"));
    c.good("place_component", json!({ "key": "wcp-kraken-x60", "z_mm": 5 }));
    let a = call(&app, "assistant", json!({}));
    assert_eq!((&a["proposal"]["by"], a["proposal"]["changes"].as_array().unwrap().len()), (&json!("Claude Code"), 2));
    call(&app, "accept", json!({}));
    assert_eq!(parts(&app), ["Base"]);
    let state = call(&app, "state", json!({}));
    assert_eq!((state["undo"].as_array().unwrap().len(), &state["undo"][0]), (1, &json!("Claude Code: 2 changes")));
    assert!(c.good("overview", json!({})).contains("The person accepted your proposal"));
    assert!(c.bad("undo", json!({})).contains("only the person"));

    c.good("create_plate", plate("No"));
    call(&app, "reject", json!({}));
    assert!(c.good("overview", json!({})).contains("The person rejected your proposal"));
    assert_eq!(parts(&app), ["Base"]);

    // The person changes the project while a proposal waits: the edit stays and the client hears of it
    c.good("create_plate", plate("Late"));
    call(&app, "run", json!({ "command": { "do": "set_project", "name": "Mine" } }));
    assert!(c.bad("create_plate", plate("Later")).contains("your proposal with 1 changes is gone"));
    assert_eq!((call(&app, "state", json!({}))["document"]["name"].as_str(), parts(&app).len()), (Some("Mine"), 1));

    // A proposal that waits stays one when the mode changes
    c.good("create_plate", plate("Waiting"));
    switch(&app, true, false);
    c.good("create_plate", plate("Also waiting"));
    assert_eq!(parts(&app), ["Base"]);
    call(&app, "accept", json!({}));
    c.good("create_plate", plate("Direct"));
    assert_eq!(parts(&app), ["Base", "Waiting", "Also waiting", "Direct"]);
}

#[test]
fn files_go_only_to_complete_paths_and_replace_nothing() {
    let data = folder();
    let out = folder();
    let app = app_in(&data);
    switch(&app, true, false);
    let mut c = Client::new(&data, "test");
    c.good("create_plate", plate("Base"));
    assert!(c.bad("save", json!({})).contains("never saved"));
    let path = |name: &str| out.join(name).to_string_lossy().into_owned();
    c.good("save", json!({ "path": path("a.frcdesign") }));
    assert!(out.join("a.frcdesign").is_dir());
    c.good("create_plate", plate("Lid"));
    c.good("save", json!({}));
    assert_eq!(call(&app, "state", json!({}))["dirty"], false);
    for (format, name, more) in [("step", "a.step", json!({})), ("dxf", "a.dxf", json!({ "part": "Base" })), ("stl", "a.stl", json!({ "items": ["Lid"] })), ("csv", "a.csv", json!({}))] {
        let mut args = json!({ "format": format, "path": path(name) });
        args.as_object_mut().unwrap().extend(more.as_object().unwrap().clone());
        c.good("export", args.clone());
        assert!(std::fs::metadata(out.join(name)).unwrap().len() > 50);
        assert!(c.bad("export", args.clone()).contains("already"));
        args["overwrite"] = json!(true);
        c.good("export", args);
    }
    std::fs::write(out.join("keys"), "secret").unwrap();
    for (args, why) in [
        (json!({ "format": "csv", "path": "a.csv" }), "complete path"), (json!({ "format": "csv", "path": path("keys"), "overwrite": true }), "must end with .csv"),
        (json!({ "format": "csv", "path": path("no/a.csv") }), "does not exist"), (json!({ "format": "exe", "path": path("a.exe") }), "not supported"),
    ] {
        assert!(c.bad("export", args).contains(why));
    }
    assert!(c.bad("save", json!({ "path": path("keys") })).contains("must end with"));
    assert_eq!(std::fs::read_to_string(out.join("keys")).unwrap(), "secret");
}

#[test]
fn the_window_makes_pictures_and_tells_the_selection() {
    let data = folder();
    let app = app_in(&data);
    switch(&app, true, false);
    let window = app.clone();
    // A window that answers four questions
    let page = std::thread::spawn(move || {
        let (mut seen, mut done) = (Value::Null, vec![]);
        while done.len() < 4 {
            let m = call(&window, "mcp_wait", json!({ "seen": seen }));
            seen = m["seq"].clone();
            for job in m["jobs"].as_array().unwrap() {
                let answer = match (job["kind"].as_str().unwrap(), done.len()) {
                    ("selection", _) => json!({ "id": job["id"], "answer": { "items": [{ "name": "Base" }] } }),
                    (_, 2) => json!({ "id": job["id"], "error": "this item has nothing to show" }),
                    _ => json!({ "id": job["id"], "answer": { "png": "iVBORw0KGgo=" } }),
                };
                call(&window, "mcp_answer", answer);
                done.push(job.clone());
            }
        }
        done
    });
    let mut c = Client::new(&data, "test");
    c.good("create_plate", plate("Base"));
    let r = c.ask("tools/call", json!({ "name": "picture", "arguments": { "view": "front", "item": "Base", "width": 9000 } }));
    assert_eq!(r["result"]["content"][0], json!({ "type": "image", "data": "iVBORw0KGgo=", "mimeType": "image/png" }));
    assert!(c.good("selection", json!({})).contains("Base"));
    assert!(c.bad("picture", json!({ "direction": [0, 0, 1] })).contains("nothing to show"));
    switch(&app, true, true);
    c.good("create_plate", plate("Draft"));
    c.good("picture", json!({}));
    assert!(c.bad("picture", json!({ "view": "inside" })).contains("not known"));
    assert!(c.bad("picture", json!({ "direction": [0, 0, 0] })).contains("direction"));
    assert!(c.bad("picture", json!({ "item": "Nothing" })).contains("no item"));
    let jobs = page.join().unwrap();
    assert_eq!((&jobs[0]["from"], &jobs[0]["width"], &jobs[0]["proposal"]), (&json!([1.0, 0.0, 0.0]), &json!(1600), &json!(false)));
    assert_eq!(jobs[3]["proposal"], true, "the draft of the client");
}

#[test]
fn templates_and_analysis_are_short_and_right() {
    let data = folder();
    let app = app_in(&data);
    switch(&app, true, false);
    let mut c = Client::new(&data, "test");
    let list: Value = serde_json::from_str(&c.good("list_templates", json!({}))).unwrap();
    for example in list["examples"].as_array().unwrap() {
        assert!(list["templates"].as_array().unwrap().contains(&example["template"]));
        c.good("build_template", example.clone());
    }
    assert!(list["keys_for_module"].as_array().unwrap().contains(&json!("sds-mk4i")));
    let text = c.good("analysis", json!({}));
    assert!(text.len() < 20_000, "{}", text.len());
    let a: Value = serde_json::from_str(text.lines().next().unwrap()).unwrap();
    assert!(a["mass_kg"].as_f64().unwrap() > 5.0 && !a["parts_list"].as_array().unwrap().is_empty(), "{a}");
    let r = c.ask("resources/read", json!({ "uri": "frcdesign://project/overview" }));
    assert!(r["result"]["contents"][0]["text"].as_str().unwrap().contains("Chassis"), "{r}");
    let setup = call(&app, "mcp_setup", json!({}));
    assert!(setup["command"].as_str().unwrap().starts_with("claude mcp add --scope user frcdesign -- "));
    let desktop: Value = serde_json::from_str(setup["desktop"].as_str().unwrap()).unwrap();
    assert_eq!(desktop["mcpServers"]["frcdesign"]["args"][1], json!(data));
}

#[test]
fn many_calls_are_one_step() {
    let data = folder();
    let app = app_in(&data);
    switch(&app, true, false);
    let mut c = Client::new(&data, "claude-code");
    let map = c.good("guide", json!({}));
    assert!(["`robot_frc`", "wcp-kraken-x60", "$1.instance"].iter().all(|w| map.contains(w)), "{map}");
    assert_eq!(std::fs::read_to_string(data.join("claude-guide.md")).unwrap(), map, "the file is the same map");
    let calls = json!([
        { "tool": "create_plate", "arguments": { "name": "Side", "width_mm": 300, "height_mm": 200, "thickness_mm": 6.35 } },
        { "tool": "place_component", "arguments": { "key": "wcp-kraken-x60", "z_mm": 90 } },
        { "tool": "run_command", "arguments": { "command": { "do": "rename", "id": "$2.instance", "name": "Roller motor" } } },
        { "tool": "lighten", "arguments": { "part": "$1.part", "shape": "honeycomb" } }
    ]);
    let done: Value = serde_json::from_str(&c.good("batch", json!({ "label": "Intake side", "calls": calls }))).unwrap();
    assert!(done[3]["lighter_percent"].as_f64().unwrap() > 20.0, "{done}");
    let state = call(&app, "state", json!({}));
    assert_eq!((state["undo"].as_array().unwrap().len(), &state["undo"][0]), (1, &json!("Claude Code: Intake side")));
    assert!(state["document"].to_string().contains("Roller motor"));
    // The second time the same pockets get another shape
    let round: Value = serde_json::from_str(&c.good("lighten", json!({ "part": "Side", "shape": "round" }))).unwrap();
    assert_eq!(round["step"], done[3]["step"]);
    let before = call(&app, "state", json!({}))["revision"].clone();
    let wrong = c.bad("batch", json!({ "calls": [{ "tool": "create_plate", "arguments": { "name": "X", "width_mm": 10, "height_mm": 10, "thickness_mm": 3 } }, { "tool": "delete", "arguments": { "ids": ["$3.part"] } }] }));
    assert!(wrong.contains("call 2 (delete)") && wrong.contains("Nothing was changed"), "{wrong}");
    assert!(c.bad("batch", json!({ "calls": [{ "tool": "save" }] })).contains("cannot be in a batch"));
    assert_eq!(call(&app, "state", json!({}))["revision"], before);
    assert!(c.good("wire_robot", json!({})).contains("missing"));
}
