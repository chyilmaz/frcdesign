//! The server over real connections on this computer

use base64::Engine;
use base64::engine::general_purpose::STANDARD;
use frc_model::{Command, Document, Id, Instance, Source, Transform};
use frc_server::{Options, Server};
use serde_json::{Value, json};
use std::io::{Read, Write};
use std::net::{SocketAddr, TcpListener, TcpStream};
use std::path::{Path, PathBuf};
use std::sync::Mutex;

static LOG: Mutex<Vec<String>> = Mutex::new(vec![]);

fn log(line: &str) {
    LOG.lock().unwrap().push(line.into());
}

struct Running {
    at: SocketAddr,
    dir: PathBuf,
}

fn start(limit: u64) -> Running {
    let dir = std::env::temp_dir().join(format!("frc-server-{}", Id::new()));
    let server = Server::open(Options { limit_bytes: limit, log, ..Options::new(&dir) }).unwrap();
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let at = listener.local_addr().unwrap();
    std::thread::spawn(move || server.serve(listener));
    Running { at, dir }
}

impl Running {
    /// Sends bytes as they are and gives the complete answer
    fn raw(&self, data: &[u8]) -> String {
        let mut s = TcpStream::connect(self.at).unwrap();
        let _ = s.write_all(data);
        let mut text = String::new();
        let _ = s.read_to_string(&mut text);
        text
    }

    fn from(&self, address: &str, name: &str, token: &str, args: Value) -> (u16, Value) {
        let body = args.to_string();
        let token = if token.is_empty() { String::new() } else { format!("authorization: Bearer {token}\r\n") };
        let text = self.raw(
            format!("POST /api/1/{name} HTTP/1.1\r\nhost: x\r\nx-forwarded-for: 9.9.9.9, {address}\r\n{token}content-type: application/json\r\ncontent-length: {}\r\n\r\n{body}", body.len()).as_bytes(),
        );
        let (head, body) = text.split_once("\r\n\r\n").unwrap_or_else(|| panic!("no answer to {name}: {text:?}"));
        (head.split(' ').nth(1).unwrap().parse().unwrap(), serde_json::from_str(body).unwrap())
    }

    fn call(&self, name: &str, token: &str, args: Value) -> (u16, Value) {
        self.from("10.0.0.1", name, token, args)
    }

    fn ok(&self, name: &str, token: &str, args: Value) -> Value {
        let (status, v) = self.call(name, token, args);
        assert_eq!(status, 200, "{name}: {v}");
        v
    }

    fn code(&self) -> String {
        std::fs::read_to_string(self.dir.join("setup-code.txt")).unwrap().trim().into()
    }

    /// An administrator, and one more account for each name. Gives token and ID.
    fn people(&self, names: &[&str]) -> Vec<(String, Value)> {
        let first = self.ok("register", "", json!({ "code": self.code(), "login": "admin", "name": "Admin", "password": "a long password" }));
        let mut all = vec![(first["token"].as_str().unwrap().to_owned(), first["user"]["id"].clone())];
        for n in names {
            let code = self.ok("invite", &all[0].0, json!({ "note": n }))["code"].clone();
            let r = self.ok("register", "", json!({ "code": code, "login": n, "name": n.to_uppercase(), "password": "a long password" }));
            all.push((r["token"].as_str().unwrap().to_owned(), r["user"]["id"].clone()));
        }
        all
    }
}

fn data(doc: &Document) -> String {
    STANDARD.encode(frc_model::pack(doc).unwrap())
}

fn with(doc: &Document, name: &str) -> (Document, Id) {
    let instance = Instance::new(name, Source::Component { key: "box".into(), length: None }, Transform::default());
    let id = instance.id;
    (Command::PutInstance { assembly: doc.root, instance }.apply(doc).unwrap().0, id)
}

fn files(dir: &Path) -> Vec<PathBuf> {
    let all = std::fs::read_dir(dir).unwrap().flatten().map(|f| f.path());
    all.flat_map(|p| if p.is_dir() { files(&p) } else { vec![p] }).collect()
}

#[test]
fn accounts_from_the_first_code_to_the_last_session() {
    let s = start(1 << 30);
    assert_eq!(s.ok("hello", "", json!({}))["ready"], false);
    let account = |code: &str, login: &str, password: &str| s.call("register", "", json!({ "code": code, "login": login, "name": "", "password": password }));
    assert_eq!(account("AAAAA-AAAAA", "admin", "a long password").0, 403);
    let setup = s.code();
    assert_eq!(account(&setup, "admin", "short").0, 400);
    assert_eq!(account(&setup, "bad name!", "a long password").0, 400);
    let (status, first) = account(&setup.to_lowercase(), "Admin", "a long password");
    assert_eq!((status, &first["user"]["admin"], &first["user"]["login"]), (200, &json!(true), &json!("admin")));
    assert_eq!(account(&setup, "second", "a long password").0, 403, "the first code works once");
    assert!(!s.dir.join("setup-code.txt").exists());
    let admin = first["token"].as_str().unwrap();

    // An invitation makes one account that is no administrator
    let code = s.ok("invite", admin, json!({ "note": "for Ada" }))["code"].as_str().unwrap().to_owned();
    assert_eq!(account(&code, "admin", "a long password").0, 409);
    let (_, ada) = account(&code, "ada", "the password of Ada");
    let (ada, ada_id) = (ada["token"].as_str().unwrap(), ada["user"]["id"].clone());
    assert_eq!(account(&code, "eve", "a long password").0, 403);
    for name in ["users", "invite", "invite_reset", "uninvite", "user_set"] {
        assert_eq!(s.call(name, ada, json!({ "user": ada_id, "id": "x" })).0, 403, "{name}");
        assert_eq!(s.call(name, "", json!({})).0, 401, "{name}");
        assert_eq!(s.call(name, "wrong", json!({})).0, 401, "{name}");
    }

    // Password, sign out, sign out everywhere
    let login = |password: &str| s.call("login", "", json!({ "login": " ADA ", "password": password }));
    let second = login("the password of Ada").1["token"].as_str().unwrap().to_owned();
    assert_eq!(s.ok("me", &second, json!({}))["sessions"], 2);
    assert_eq!(s.call("password", &second, json!({ "old": "wrong", "new": "the second password" })).0, 403);
    s.ok("password", &second, json!({ "old": "the password of Ada", "new": "the second password" }));
    assert_eq!(s.call("me", ada, json!({})).0, 401, "a new password ends the other sessions");
    assert_eq!(login("the password of Ada").0, 401);
    let third = login("the second password").1["token"].as_str().unwrap().to_owned();
    s.ok("logout", &third, json!({}));
    assert_eq!((s.call("me", &third, json!({})).0, s.call("me", &second, json!({})).0), (401, 200));
    s.ok("logout_everywhere", &second, json!({}));
    assert_eq!(s.call("me", &second, json!({})).0, 401);

    // A forgotten password, and an account that is switched off
    let reset = s.ok("invite_reset", admin, json!({ "user": ada_id }))["code"].clone();
    let back = s.ok("register", "", json!({ "code": reset, "password": "the third password" }));
    assert_eq!((&back["user"]["login"], &back["user"]["admin"]), (&json!("ada"), &json!(false)));
    s.ok("user_set", admin, json!({ "user": ada_id, "off": true }));
    assert_eq!(s.call("me", back["token"].as_str().unwrap(), json!({})).0, 401);
    assert_eq!(login("the third password").0, 401);
    assert_eq!(s.call("user_set", admin, json!({ "user": first["user"]["id"], "off": true })).0, 400);

    // A code can be taken back
    let code = s.ok("invite", admin, json!({ "note": "" }))["code"].clone();
    let open = s.ok("users", admin, json!({}))["codes"].clone();
    assert_eq!(open.as_array().unwrap().len(), 1);
    s.ok("uninvite", admin, json!({ "id": open[0]["id"] }));
    assert_eq!(account(code.as_str().unwrap(), "eve", "a long password").0, 403);

    // Nothing secret is on the disk or in the log
    let secrets = [admin, &second, "a long password", "the second password", "the third password", code.as_str().unwrap(), &setup];
    for f in files(&s.dir) {
        // Windows lets nobody read the file that keeps a second server away; it is empty
        let data = if cfg!(windows) && f.ends_with("lock") { vec![] } else { std::fs::read(&f).unwrap() };
        let text = String::from_utf8_lossy(&data).into_owned();
        assert!(secrets.iter().all(|x| !text.contains(x)), "{}", f.display());
        #[cfg(unix)]
        assert_eq!(std::os::unix::fs::PermissionsExt::mode(&std::fs::metadata(&f).unwrap().permissions()) & 0o77, 0, "{}", f.display());
    }
    assert!(LOG.lock().unwrap().iter().all(|l| secrets.iter().all(|x| !l.contains(x))));
}

#[test]
fn wrong_passwords_are_limited() {
    let s = start(1 << 30);
    s.people(&["ada"]);
    let try_it = |from: &str, password: &str| s.from(from, "login", "", json!({ "login": "ada", "password": password })).0;
    let tries: Vec<u16> = (0..8).map(|_| try_it("10.0.0.7", "wrong password")).collect();
    assert_eq!(tries, [401, 401, 401, 401, 401, 401, 429, 429]);
    assert_eq!(try_it("10.0.0.7", "a long password"), 429, "also the correct one has to wait");
    assert_eq!(try_it("10.0.0.8", "a long password"), 200, "another person is not stopped");
    for _ in 0..10 {
        assert_eq!(try_it("10.0.0.8", "a long password"), 200);
    }
    // Codes are limited by address
    let codes: Vec<u16> = (0..45).map(|_| s.from("10.0.0.9", "register", "", json!({ "code": "X", "password": "a long password" })).0).collect();
    assert_eq!((codes[0], codes[39], codes[40]), (403, 403, 429));
}

#[test]
fn every_request_examines_the_role() {
    let s = start(1 << 30);
    let p = s.people(&["owner", "editor", "reader", "stranger"]);
    let token = |i: usize| p[i].0.as_str();
    let doc = Document::new("Robot");
    let id = s.ok("project_create", token(1), json!({ "data": data(&doc), "note": "first" }))["id"].clone();
    for (i, role) in [(2, "edit"), (3, "read")] {
        s.ok("member_set", token(1), json!({ "project": id, "user": p[i].1, "role": role }));
    }
    let (next, _) = with(&doc, "a");
    let upload = json!({ "project": id, "base": 1, "note": "", "data": data(&next) });
    // Request, its arguments, and the answers to no account, stranger, reader, editor
    let table = [
        ("project", json!({ "project": id }), [401, 404, 200, 200]),
        ("download", json!({ "project": id, "version": 1 }), [401, 404, 200, 200]),
        ("people", json!({ "project": id }), [401, 404, 403, 403]),
        ("member_set", json!({ "project": id, "user": p[4].1, "role": "manage" }), [401, 404, 403, 403]),
        ("member_set", json!({ "project": id, "user": null, "role": "edit" }), [401, 404, 403, 403]),
        ("project_delete", json!({ "project": id }), [401, 404, 403, 403]),
        ("project_restore", json!({ "project": id }), [401, 404, 404, 404]),
        ("upload", upload, [401, 404, 403, 200]),
    ];
    for (name, args, expected) in table {
        let got = ["", token(4), token(3), token(2)].map(|t| s.call(name, t, args.clone()).0);
        assert_eq!(got, expected, "{name} {args}");
    }
    assert_eq!(s.ok("projects", token(4), json!({}))["projects"], json!([]));
    assert_eq!(s.ok("projects", token(0), json!({}))["projects"][0]["role"], "manage", "an administrator can help everywhere");

    assert_eq!(s.call("member_set", token(1), json!({ "project": id, "role": "edit" })).0, 400, "a forgotten value must not mean everyone");
    s.ok("member_set", token(1), json!({ "project": id, "user": null, "role": "read" }));
    assert_eq!(s.ok("projects", token(4), json!({}))["projects"][0]["role"], "read");
    assert_eq!(s.ok("projects", token(2), json!({}))["projects"][0]["role"], "edit", "the larger role counts");
    assert_eq!(s.call("member_set", token(1), json!({ "project": id, "user": null, "role": "manage" })).0, 400);
    s.ok("member_set", token(1), json!({ "project": id, "user": null, "role": null }));
    s.ok("member_set", token(1), json!({ "project": id, "user": p[2].1, "role": null }));
    assert_eq!(s.call("project", token(2), json!({ "project": id })).0, 404);

    // The trash
    s.ok("project_delete", token(1), json!({ "project": id }));
    assert_eq!(s.call("download", token(1), json!({ "project": id, "version": 1 })).0, 404);
    let lists = s.ok("projects", token(1), json!({}));
    assert_eq!((lists["projects"].as_array().unwrap().len(), lists["trash"].as_array().unwrap().len()), (0, 1));
    assert_eq!(s.call("project_restore", token(3), json!({ "project": id })).0, 404);
    s.ok("project_restore", token(1), json!({ "project": id }));
    assert_eq!(s.ok("project", token(1), json!({ "project": id }))["newest"]["n"], 2);
}

#[test]
fn versions_follow_each_other_and_stay_after_a_restart() {
    let s = start(1 << 30);
    let p = s.people(&["ada"]);
    let (admin, ada) = (p[0].0.as_str(), p[1].0.as_str());
    let doc = Document::new("Robot");
    let id = s.ok("project_create", ada, json!({ "data": data(&doc), "note": "" }))["id"].clone();
    let (two, item) = with(&doc, "arm");
    let send = |token: &str, base: u32, d: &Document, note: &str| s.call("upload", token, json!({ "project": id, "base": base, "note": note, "data": data(d) }));
    assert_eq!(send(ada, 1, &two, "an arm\nwith a new line").0, 200);
    let (status, late) = send(admin, 1, &with(&doc, "other").0, "");
    assert_eq!((status, &late["error"]), (409, &json!("not_newest")));
    assert!(late["text"].as_str().unwrap().contains("ADA sent version 2"), "{late}");
    assert_eq!(send(ada, 2, &Document::new("Other"), "").0, 400);
    let gone = Command::Delete { ids: vec![item] }.apply(&two).unwrap().0;
    assert_eq!(send(admin, 2, &gone, "").0, 200);

    let h = s.ok("project", ada, json!({ "project": id, "after": 1 }));
    assert_eq!(h["versions"].as_array().unwrap().len(), 2);
    assert_eq!((&h["versions"][0]["author"], &h["versions"][0]["note"], &h["versions"][0]["changed"]), (&json!("ADA"), &json!("an arm with a new line"), &json!([item])));
    assert_eq!((&h["versions"][1]["author"], &h["versions"][1]["removed"]), (&json!("Admin"), &json!([item])));
    let back = s.ok("download", ada, json!({ "project": id, "version": 2 }));
    assert_eq!(frc_model::unpack(&STANDARD.decode(back["data"].as_str().unwrap()).unwrap()).unwrap(), two);
    for n in [json!(0), json!(4), json!(-1), json!("1"), json!("../1")] {
        assert_ne!(s.call("download", ada, json!({ "project": id, "version": n })).0, 200, "{n}");
    }

    // Many at the same time: one of them is first
    let results: Vec<u16> = std::thread::scope(|scope| {
        let send = &send;
        let work: Vec<_> = (0..8).map(|i| (i, with(&gone, &format!("item {i}")).0)).map(|(_, d)| scope.spawn(move || send(ada, 3, &d, "").0)).collect();
        work.into_iter().map(|w| w.join().unwrap()).collect()
    });
    assert_eq!((results.iter().filter(|r| **r == 200).count(), results.iter().filter(|r| **r == 409).count()), (1, 7), "{results:?}");

    // The same directory cannot be used twice, and a copy of it is a complete backup
    assert!(Server::open(Options::new(&s.dir)).err().unwrap().contains("another server"));
    let copy = s.dir.with_extension("copy");
    for f in files(&s.dir) {
        let to = copy.join(f.strip_prefix(&s.dir).unwrap());
        std::fs::create_dir_all(to.parent().unwrap()).unwrap();
        std::fs::copy(&f, to).unwrap();
    }
    // A save that was interrupted: a pack without its description
    std::fs::write(copy.join(format!("projects/{}/5.pack", id.as_str().unwrap())), "half").unwrap();
    let server = Server::open(Options { log, ..Options::new(&copy) }).unwrap();
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let again = Running { at: listener.local_addr().unwrap(), dir: copy };
    std::thread::spawn(move || server.serve(listener));
    assert_eq!(again.ok("project", ada, json!({ "project": id }))["newest"]["n"], 4);
    assert_eq!(again.call("upload", ada, json!({ "project": id, "base": 4, "note": "", "data": data(&two) })).0, 200);

    // Damage is noticed and not given to a person
    std::fs::write(again.dir.join(format!("projects/{}/2.pack", id.as_str().unwrap())), "damaged").unwrap();
    assert_eq!(again.call("download", ada, json!({ "project": id, "version": 2 })).0, 500);
}

#[test]
fn wrong_and_large_requests_are_refused() {
    let s = start(2000);
    let p = s.people(&[]);
    let admin = p[0].0.as_str();
    let status = |text: String| text.split(' ').nth(1).unwrap_or("none").to_owned();
    let json_head = "content-type: application/json\r\n";
    for (request, expected) in [
        ("GET / HTTP/1.1\r\n\r\n".to_owned(), "404"),
        ("GET /api/1/hello HTTP/1.1\r\n\r\n".into(), "405"),
        ("POST /api/1/../../etc/passwd HTTP/1.1\r\ncontent-length: 0\r\n\r\n".into(), "404"),
        ("POST /api/1/hello%00 HTTP/1.1\r\ncontent-length: 0\r\n\r\n".into(), "404"),
        ("not http\r\n\r\n".into(), "400"),
        (format!("POST /api/1/hello HTTP/1.1\r\n{json_head}\r\n{{}}"), "400"),
        (format!("POST /api/1/hello HTTP/1.1\r\n{json_head}content-length: 2\r\ncontent-length: 3\r\n\r\n{{}}"), "400"),
        (format!("POST /api/1/hello HTTP/1.1\r\n{json_head}content-length: 2\r\ntransfer-encoding: chunked\r\n\r\n{{}}"), "400"),
        (format!("POST /api/1/hello HTTP/1.1\r\n{json_head}content-length: +2\r\n\r\n{{}}"), "400"),
        ("POST /api/1/hello HTTP/1.1\r\ncontent-type: text/plain\r\ncontent-length: 2\r\n\r\n{}".into(), "415"),
        (format!("POST /api/1/hello HTTP/1.1\r\n{json_head}content-length: 3\r\n\r\n{{a}}"), "400"),
        (format!("POST /api/1/hello HTTP/1.1\r\n{json_head}content-length: 999999999\r\n\r\n"), "413"),
        (format!("POST /api/1/me HTTP/1.1\r\n{json_head}authorization: Bearer {admin}\r\ncontent-length: 999999999\r\n\r\n"), "413"),
        (format!("POST /api/1/hello HTTP/1.1\r\nx: {}\r\n\r\n", "a".repeat(40_000)), "431"),
        (format!("POST /api/1/hello HTTP/1.1\r\n{json_head}content-length: 2\r\n\r\n{{}}"), "200"),
    ] {
        assert_eq!(status(s.raw(request.as_bytes())), expected, "{}", &request[..request.len().min(120)]);
    }
    assert_eq!(s.call("nothing", admin, json!({})).0, 404);

    // Projects that are no projects
    let create = |data: String| s.call("project_create", admin, json!({ "data": data, "note": "" }));
    assert_eq!(create("%%%".into()).0, 400);
    assert_eq!(create(STANDARD.encode("text")).0, 400);
    // The space of the server is limited
    let mut doc = Document::new("Large");
    let mut codes = vec![];
    for n in 0..60 {
        doc = with(&doc, &format!("item {n} {}", Id::new())).0;
        if n % 20 == 19 {
            codes.push(create(data(&doc)).0);
        }
    }
    assert_eq!(codes.last(), Some(&507), "{codes:?}");
}
