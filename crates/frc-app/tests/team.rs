//! Two people with two applications and a real server on this computer

use frc_app::{App, Places, Reply};
use frc_model::Id;
use frc_server::{Options, Server};
use serde_json::{Value, json};
use std::net::TcpListener;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicU16, Ordering};

fn folder() -> PathBuf {
    let dir = std::env::temp_dir().join(format!("frc-team-{}", Id::new()));
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

/// A server behind a door that the test can close
struct Door {
    port: Arc<AtomicU16>,
    real: u16,
    url: String,
    dir: PathBuf,
}

impl Door {
    fn new() -> Door {
        let dir = folder();
        let server = Server::open(Options { log: |_| (), ..Options::new(&dir) }).unwrap();
        let inside = TcpListener::bind("127.0.0.1:0").unwrap();
        let real = inside.local_addr().unwrap().port();
        std::thread::spawn(move || server.serve(inside));
        let outside = TcpListener::bind("127.0.0.1:0").unwrap();
        let url = format!("http://{}", outside.local_addr().unwrap());
        let port = Arc::new(AtomicU16::new(real));
        let to = port.clone();
        std::thread::spawn(move || {
            for mut a in outside.incoming().flatten() {
                let port = to.load(Ordering::Relaxed);
                // 1: the request arrives, but its answer is lost
                let Ok(mut b) = std::net::TcpStream::connect(("127.0.0.1", if port == 1 { real } else { port })) else { continue };
                std::thread::spawn(move || {
                    let (mut a2, mut b2) = (a.try_clone().unwrap(), b.try_clone().unwrap());
                    std::thread::spawn(move || std::io::copy(&mut a2, &mut b2));
                    if port == 1 {
                        let _ = std::io::copy(&mut b, &mut std::io::sink());
                    } else {
                        let _ = std::io::copy(&mut b, &mut a);
                    }
                    let _ = a.shutdown(std::net::Shutdown::Both);
                });
            }
        });
        Door { port, real, url, dir }
    }

    fn set(&self, to: &str) {
        self.port.store(match to { "open" => self.real, "lost answers" => 1, _ => 9 }, Ordering::Relaxed);
    }

    fn setup_code(&self) -> String {
        std::fs::read_to_string(self.dir.join("setup-code.txt")).unwrap()
    }
}

struct Person {
    app: Arc<App>,
    dir: PathBuf,
}

impl Person {
    fn new() -> Person {
        frc_app::keep_secrets_in_memory();
        let dir = folder();
        Person { app: Arc::new(App::new(Places { geometry: "no-geometry".into(), data: dir.join("data") }).unwrap()), dir }
    }

    fn call(&self, name: &str, args: Value) -> Value {
        match self.app.invoke(name, &args) {
            Ok(Reply::Json(v)) => v,
            Ok(Reply::Bytes(_)) => panic!("{name} gave bytes"),
            Err(e) => panic!("{name}: {e}"),
        }
    }

    fn error(&self, name: &str, args: Value) -> String {
        match self.app.invoke(name, &args) {
            Err(e) => e,
            Ok(_) => panic!("{name} must fail"),
        }
    }

    fn document(&self) -> Value {
        self.call("state", json!({}))["document"].clone()
    }

    fn names(&self) -> Vec<String> {
        let mut names: Vec<String> = self.document()["assemblies"][0]["instances"].as_array().unwrap().iter().map(|i| i["name"].as_str().unwrap().into()).collect();
        names.sort();
        names
    }

    fn add(&self, name: &str) -> Value {
        let instance = json!({ "name": name, "source": { "type": "component", "key": "test-box" }, "transform": { "at": [0, 0, 0] } });
        self.call("run", json!({ "command": { "do": "put_instance", "assembly": self.document()["root"], "instance": instance } }))["touched"][0].clone()
    }

    fn rename(&self, id: &Value, name: &str) {
        self.call("run", json!({ "command": { "do": "rename", "id": id, "name": name } }));
    }

    fn state(&self) -> String {
        self.call("team", json!({}))["state"].as_str().unwrap().into()
    }

    fn check(&self) -> String {
        self.call("team_check", json!({}))["state"].as_str().unwrap().into()
    }

    fn base(&self) -> u64 {
        self.document()["extra"]["team"]["base"].as_u64().unwrap()
    }

    fn save(&self) -> PathBuf {
        let path = self.dir.join("Robot.frcdesign");
        self.call("save", json!({ "path": path }));
        path
    }
}

/// Ada is the administrator, Bora has an invitation. Ada shared a project with the item "arm" and Bora opened it.
fn team(door: &Door) -> (Person, Person, Value) {
    let (ada, bora) = (Person::new(), Person::new());
    let first = ada.call("team_server", json!({ "server": door.url }));
    assert_eq!((&first["ready"], &first["open"]), (&json!(false), &json!(false)));
    ada.call("team_register", json!({ "server": door.url, "code": door.setup_code(), "login": "ada", "name": "Ada", "password": "password of Ada" }));
    let code = ada.call("team_admin", json!({ "name": "invite", "args": { "note": "Bora" } }))["code"].clone();
    bora.call("team_register", json!({ "server": door.url, "code": code, "login": "bora", "name": "Bora", "password": "password of Bora" }));
    let arm = ada.add("arm");
    ada.save();
    ada.call("team_share", json!({ "note": "start", "everyone": "edit" }));
    assert_eq!((ada.state(), ada.base()), ("up_to_date".into(), 1));
    assert_eq!(ada.call("state", json!({}))["dirty"], false, "the link is in the file");
    let list = bora.call("team_projects", json!({}));
    bora.call("team_open", json!({ "project": list["projects"][0]["id"] }));
    assert_eq!((bora.names(), bora.state(), bora.base()), (vec!["arm".into()], "up_to_date".into(), 1));
    assert_eq!(bora.call("state", json!({}))["dirty"], true, "it has no place on this computer yet");
    (ada, bora, arm)
}

#[test]
fn two_people_send_get_and_merge() {
    let door = Door::new();
    let (ada, bora, arm) = team(&door);
    let bora_file = bora.save();

    // Different items merge without a question
    ada.add("claw");
    assert_eq!(ada.state(), "to_send");
    ada.call("team_send", json!({ "note": "new claw" }));
    assert_eq!((ada.state(), ada.base()), ("up_to_date".into(), 2));
    bora.add("light");
    assert_eq!(bora.check(), "both");
    assert!(bora.error("team_send", json!({ "note": "" })).contains("Ada sent version 2 before you"));
    let got = bora.call("team_get", json!({}));
    assert_eq!(got["changes"].as_array().unwrap().len(), 1);
    assert_eq!((bora.names(), bora.state(), bora.base()), (vec!["arm".into(), "claw".into(), "light".into()], "to_send".into(), 2));
    // Undo goes back to the work before, with its version
    bora.call("undo", json!({}));
    assert_eq!((bora.names(), bora.base(), bora.state()), (vec!["arm".into(), "light".into()], 1, "both".into()));
    bora.call("redo", json!({}));
    bora.call("team_send", json!({ "note": "a light" }));
    assert_eq!((bora.state(), bora.base()), ("up_to_date".into(), 3));
    let mut own = Person::new();
    own.app.invoke("open", &json!({ "path": bora_file })).ok().unwrap();
    assert_eq!(own.base(), 3, "sending saves the project");
    own.dir = PathBuf::new();

    // The same item on both sides is a question
    assert_eq!(ada.check(), "newer");
    ada.call("team_get", json!({}));
    assert_eq!((ada.names().len(), ada.state()), (3, "up_to_date".into()));
    ada.rename(&arm, "arm of Ada");
    ada.call("team_send", json!({ "note": "" }));
    bora.rename(&arm, "arm of Bora");
    let r = bora.call("team_get", json!({}))["report"].clone();
    assert_eq!((r["conflicts"].as_array().unwrap().len(), &r["label"]), (1, &json!("Ada (4)")));
    let key = r["conflicts"][0]["key"].as_str().unwrap();
    assert!(bora.error("merge_apply", json!({ "choices": {} })).contains("choose a side"));
    bora.call("merge_apply", json!({ "choices": { key: "ours" } }));
    assert_eq!((bora.state(), bora.base()), ("to_send".into(), 4));
    bora.call("team_send", json!({ "note": "" }));
    ada.call("team_get", json!({}));
    assert_eq!((ada.names(), ada.names() == bora.names()), (vec!["arm of Bora".into(), "claw".into(), "light".into()], true));

    // Who changed what, and the history
    let who = ada.call("team_who", json!({ "ids": [arm] }));
    assert_eq!(who.as_array().unwrap().iter().map(|w| (w["n"].as_u64().unwrap(), w["author"].as_str().unwrap())).collect::<Vec<_>>(), [(5, "Bora"), (4, "Ada"), (1, "Ada")]);
    let t = ada.call("team", json!({}));
    assert_eq!((t["versions"].as_array().unwrap().len(), &t["versions"][3]["note"]), (5, &json!("new claw")));
    let c = ada.call("compare", json!({ "a": { "shared": 1 }, "b": { "shared": 2 } }));
    assert_eq!((&c["changes"][0]["name"], &c["changes"][0]["what"]), (&json!("claw"), &json!("added")));
    ada.call("shared_restore", json!({ "shared": 2 }));
    assert_eq!((ada.names().len(), ada.state(), ada.base()), (2, "to_send".into(), 5));
}

#[test]
fn work_goes_on_without_a_connection() {
    let door = Door::new();
    let (ada, bora, arm) = team(&door);
    door.set("closed");
    ada.add("claw");
    let sent = ada.call("team_send", json!({ "note": "at school without Wi-Fi" }));
    assert_eq!((&sent["team"]["offline"], &sent["team"]["waiting"], &sent["team"]["state"]), (&json!(true), &json!(true), &json!("to_send")));
    assert!(ada.error("team_get", json!({})).contains("cannot be reached"));
    ada.add("later work");
    // Also the next start of the application knows it
    let file = ada.save();
    let again = Person { app: Arc::new(App::new(Places { geometry: "no-geometry".into(), data: ada.dir.join("data") }).unwrap()), dir: ada.dir.clone() };
    again.call("open", json!({ "path": file }));
    assert_eq!(again.call("team", json!({}))["waiting"], true);
    door.set("open");
    assert_eq!((again.check(), again.base()), ("to_send".into(), 2), "the version from the moment of sending is there, the later work is not");
    assert_eq!(again.call("team", json!({}))["waiting"], false);
    bora.call("team_get", json!({}));
    assert_eq!(bora.names(), ["arm", "claw"]);
    assert_eq!(bora.call("team", json!({}))["versions"][0]["note"], "at school without Wi-Fi");

    // The answer is lost: the next check finds that the version is there
    door.set("lost answers");
    bora.rename(&arm, "arm 2");
    assert_eq!(bora.call("team_send", json!({ "note": "" }))["team"]["waiting"], true);
    door.set("open");
    assert_eq!((bora.check(), bora.base()), ("up_to_date".into(), 3));

    // Another person was faster: what waited is not sent, and the work is still here
    assert_eq!(again.check(), "both");
    again.call("team_get", json!({}));
    door.set("closed");
    again.call("team_send", json!({ "note": "too late" }));
    door.set("open");
    bora.add("fast");
    bora.call("team_send", json!({ "note": "" }));
    assert_eq!(again.check(), "both");
    assert_eq!(again.call("team", json!({}))["waiting"], false);
    again.call("team_get", json!({}));
    again.call("team_send", json!({ "note": "" }));
    assert_eq!(again.names(), ["arm 2", "claw", "fast", "later work"]);
}

#[test]
fn accounts_and_rights_in_the_application() {
    let door = Door::new();
    let (ada, bora, _) = team(&door);
    assert!(bora.error("team_admin", json!({ "name": "users", "args": {} })).contains("only an administrator"));
    assert!(bora.error("team_admin", json!({ "name": "logout", "args": {} })).contains("unknown request"));
    let project = ada.document()["extra"]["team"]["project"].clone();
    ada.call("team_admin", json!({ "name": "member_set", "args": { "project": project, "user": null, "role": "read" } }));
    bora.add("x");
    assert!(bora.error("team_send", json!({ "note": "" })).contains("your role"));
    assert_eq!((bora.state(), &bora.call("team", json!({}))["project"]["role"]), ("to_send".into(), &json!("edit")));
    bora.check();
    assert_eq!(bora.call("team", json!({}))["project"]["role"], "read");

    // Sign out here, and everywhere
    assert!(bora.error("team_password", json!({ "old": "wrong", "new": "a longer password" })).contains("the old password"));
    bora.call("team_password", json!({ "old": "password of Bora", "new": "a longer password" }));
    bora.call("team_logout", json!({}));
    assert_eq!(bora.state(), "sign_in");
    assert_eq!(bora.names().len(), 2, "the project stays");
    assert!(bora.error("team_login", json!({ "server": door.url, "login": "bora", "password": "password of Bora" })).contains("wrong"));
    bora.call("team_login", json!({ "server": door.url, "login": "bora", "password": "a longer password" }));
    let second = Person::new();
    second.call("team_login", json!({ "server": door.url, "login": "bora", "password": "a longer password" }));
    second.call("team_logout", json!({ "everywhere": true }));
    assert_eq!(bora.check(), "sign_in");

    // Without the server
    ada.call("team_unlink", json!({}));
    assert_eq!((ada.state(), &ada.document()["extra"]["team"]), ("none".into(), &Value::Null));

    // No password and no token is in a file of the application
    fn files(dir: &Path) -> Vec<PathBuf> {
        std::fs::read_dir(dir).unwrap().flatten().map(|f| f.path()).flat_map(|p| if p.is_dir() { files(&p) } else { vec![p] }).collect()
    }
    for f in [&ada, &bora].iter().flat_map(|p| files(&p.dir)) {
        let t = String::from_utf8_lossy(&std::fs::read(&f).unwrap()).into_owned();
        assert!(!t.contains("password of") && !t.contains("a longer password") && !t.contains("\"token\""), "{}", f.display());
    }
}

#[test]
fn files_stay_here_and_the_teammate_learns_what_is_missing() {
    let door = Door::new();
    let (ada, bora, _) = team(&door);
    let step = b"ISO-10303-21; a file of the team";
    let sha256: String = sha256(step);
    std::fs::write(ada.dir.join("data/assets").join(format!("{sha256}.step")), step).unwrap();
    let part = json!({ "name": "Bracket", "material": "steel", "features": [{ "name": "Bracket", "type": "step", "sha256": sha256, "file_name": "bracket v2.step" }] });
    ada.call("run", json!({ "command": { "do": "put_part", "part": part, "place": { "assembly": ada.document()["root"], "transform": { "at": [0, 0, 0] } } } }));
    let missing = |p: &Person| p.call("team", json!({}))["missing"].as_array().unwrap().iter().filter_map(|m| Some(m["name"].as_str()?.to_owned()).filter(|_| m["sha256"].is_string())).collect::<Vec<_>>();
    ada.call("team_send", json!({ "note": "" }));
    bora.call("team_get", json!({}));
    assert!(missing(&ada).is_empty());
    assert_eq!(missing(&bora), ["bracket v2.step"]);
    let pack = door.dir.join("projects").join(ada.document()["extra"]["team"]["project"].as_str().unwrap()).join("2.pack");
    let sent = json!(frc_model::unpack(&std::fs::read(pack).unwrap()).unwrap()).to_string();
    assert!(sent.contains(&sha256) && !sent.contains("a file of the team"));

    let file = bora.dir.join("from a memory stick.step");
    std::fs::write(&file, b"ISO-10303-21; an older file").unwrap();
    assert!(bora.error("team_file", json!({ "path": file })).contains("another file"));
    std::fs::write(&file, step).unwrap();
    bora.call("team_file", json!({ "path": file }));
    assert!(missing(&bora).is_empty());
}

fn sha256(data: &[u8]) -> String {
    use sha2::Digest;
    sha2::Sha256::digest(data).iter().map(|b| format!("{b:02x}")).collect()
}
