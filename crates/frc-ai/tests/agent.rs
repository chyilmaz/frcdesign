//! The assistant with a model server that has fixed answers. It needs the geometry program, see tools/test.sh.

use frc_ai::agent::{Event, Task, work};
use frc_ai::provider::{Kind, Provider};
use frc_engine::Library;
use frc_geometry::Engine;
use frc_model::Document;
use serde_json::{Value, json};
use std::collections::VecDeque;
use std::io::{BufRead, BufReader, Read, Write};
use std::net::TcpListener;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

type Asked = Arc<Mutex<Vec<Value>>>;

/// Gives the answers in order and keeps the requests
fn model(answers: Vec<(u16, Value)>) -> (Provider, Asked) {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let base_url = format!("http://{}/v1", listener.local_addr().unwrap());
    let asked = Asked::default();
    let keep = asked.clone();
    std::thread::spawn(move || {
        let mut answers = VecDeque::from(answers);
        for mut stream in listener.incoming().flatten() {
            let mut reader = BufReader::new(stream.try_clone().unwrap());
            let mut size = 0;
            loop {
                let mut line = String::new();
                reader.read_line(&mut line).unwrap();
                if let Some(n) = line.to_lowercase().strip_prefix("content-length:") {
                    size = n.trim().parse().unwrap();
                }
                if line.trim().is_empty() {
                    break;
                }
            }
            let mut body = vec![0; size];
            reader.read_exact(&mut body).unwrap();
            keep.lock().unwrap().push(serde_json::from_slice(&body).unwrap());
            let (status, answer) = answers.pop_front().unwrap_or((200, text("done")));
            let answer = answer.to_string();
            write!(stream, "HTTP/1.1 {status} X\r\ncontent-type: application/json\r\ncontent-length: {}\r\nconnection: close\r\n\r\n{answer}", answer.len()).unwrap();
        }
    });
    let name = format!("model {}", base_url.rsplit(':').next().unwrap());
    (Provider { id: name.clone(), name, kind: Kind::OpenAiCompatible, base_url, model: "test".into(), enabled: true, local: true }, asked)
}

fn text(t: &str) -> Value {
    json!({ "choices": [{ "message": { "role": "assistant", "content": t } }], "usage": { "prompt_tokens": 50, "completion_tokens": 10 } })
}

fn calls(list: &[(&str, Value)]) -> (u16, Value) {
    let calls: Vec<Value> = list.iter().enumerate()
        .map(|(i, (name, input))| json!({ "id": format!("c{i}"), "type": "function", "function": { "name": name, "arguments": input.to_string() } }))
        .collect();
    (200, json!({ "choices": [{ "message": { "role": "assistant", "content": null, "tool_calls": calls } }], "usage": { "prompt_tokens": 50, "completion_tokens": 10 } }))
}

fn task(request: &str) -> Task {
    Task { request: request.into(), history: vec![], specialist: None, selection: vec![], memory: String::new(), steps: 10, tokens: 100_000 }
}

fn engine() -> Engine {
    let geometry = std::env::var_os("FRC_GEOMETRY").expect("FRC_GEOMETRY must be the geometry program");
    let assets = std::env::temp_dir().join(format!("frc-ai-{}", std::process::id()));
    std::fs::create_dir_all(&assets).unwrap();
    Engine::new(geometry.into(), assets, 1, Duration::from_secs(60))
}

fn robot() -> Document {
    let mut d = Document::new("Test");
    d.season = Some(2026);
    d
}

/// Everything that the model got as results of its tools
fn results(asked: &Asked) -> String {
    let last = asked.lock().unwrap().last().unwrap().clone();
    last["messages"].as_array().unwrap().iter().filter(|m| m["role"] == "tool").map(|m| m["content"].as_str().unwrap().to_owned()).collect::<Vec<_>>().join("\n")
}

const PLATE: &str = r#"{ "name": "Plate", "width_mm": 100, "height_mm": 50, "thickness_mm": 5 }"#;

fn plate() -> (&'static str, Value) {
    ("create_plate", serde_json::from_str(PLATE).unwrap())
}

#[test]
fn a_change_is_a_proposal_and_the_project_stays() {
    let (provider, asked) = model(vec![calls(&[plate()]), (200, text("I made a plate."))]);
    let (project, library) = (robot(), Library::builtin());
    let o = work(&task("a plate"), &project, &library, &engine(), &[(provider, None)], &AtomicBool::new(false), &|_| {}).unwrap();
    assert_eq!((project.parts.len(), o.draft.unwrap().parts.len()), (0, 1));
    assert_eq!((o.text.as_str(), o.tokens, o.changes.len(), o.new_problems.len()), ("I made a plate.", 120, 1, 0));
    assert_eq!(asked.lock().unwrap().len(), 2);
}

#[test]
fn a_wrong_call_goes_back_to_the_model() {
    let wrong = [("create_plate", json!({ "name": "X", "width_mm": -5, "height_mm": 50, "thickness_mm": 5 })), ("format_disk", json!({})), ("inspect", json!({ "id": "nothing" }))];
    let (provider, asked) = model(vec![calls(&wrong), (200, text("sorry"))]);
    let failed = Mutex::new(0);
    let tell = |e: Event| if let Event::Tool { failed: true, .. } = e { *failed.lock().unwrap() += 1 };
    let o = work(&task("x"), &robot(), &Library::builtin(), &engine(), &[(provider, None)], &AtomicBool::new(false), &tell).unwrap();
    assert!(o.draft.is_none() && *failed.lock().unwrap() == 3, "{}", results(&asked));
    assert!(results(&asked).contains("there is no tool \"format_disk\""));
}

#[test]
fn the_next_provider_takes_over() {
    let (broken, _) = model(vec![(503, json!({ "error": { "message": "overloaded" } }))]);
    let (good, _) = model(vec![(200, text("here"))]);
    let events = Mutex::new(vec![]);
    let o = work(&task("x"), &robot(), &Library::builtin(), &engine(), &[(broken, None), (good, None)], &AtomicBool::new(false), &|e| events.lock().unwrap().push(e)).unwrap();
    assert_eq!(o.text, "here");
    assert!(events.lock().unwrap().iter().any(|e| matches!(e, Event::Fallback { .. })));
}

#[test]
fn the_limits_and_stop_end_a_task() {
    let forever = || model((0..20).map(|_| calls(&[("overview", json!({}))])).collect());
    let run = |t: Task, stop: bool| {
        let (provider, asked) = forever();
        let e = work(&t, &robot(), &Library::builtin(), &engine(), &[(provider, None)], &AtomicBool::new(stop), &|_| {}).unwrap_err();
        (e, asked.lock().unwrap().len())
    };
    assert_eq!(run(Task { steps: 3, ..task("x") }, false), ("the limit of steps for one task is reached".into(), 3));
    assert_eq!(run(Task { tokens: 100, ..task("x") }, false), ("the limit of tokens for one task is reached".into(), 2));
    assert_eq!(run(task("x"), true), ("stopped".into(), 0));
}

#[test]
fn a_specialist_works_on_the_same_draft_with_its_own_tools() {
    let (provider, asked) = model(vec![
        calls(&[("ask_specialist", json!({ "specialist": "mechanical", "task": "make a plate" }))]),
        calls(&[plate(), ("remember", json!({ "title": "x", "text": "y" }))]),
        (200, text("plate made")),
        (200, text("The specialist made it.")),
    ]);
    let who = Mutex::new(vec![]);
    let tell = |e: Event| if let Event::Tool { who: w, name, failed, .. } = e { who.lock().unwrap().push((w, name, failed)) };
    let o = work(&task("x"), &robot(), &Library::builtin(), &engine(), &[(provider, None)], &AtomicBool::new(false), &tell).unwrap();
    assert_eq!(o.draft.unwrap().parts.len(), 1);
    let expected = [("mechanical", "create_plate", false), ("mechanical", "remember", true), ("lead", "ask_specialist", false)];
    assert_eq!(*who.lock().unwrap(), expected.map(|(a, b, c)| (a.to_owned(), b.to_owned(), c)));
    let names = |n: usize| asked.lock().unwrap()[n]["tools"].as_array().unwrap().iter().map(|t| t["function"]["name"].as_str().unwrap().to_owned()).collect::<Vec<_>>();
    assert!(names(0).contains(&"ask_specialist".to_owned()) && !names(1).contains(&"ask_specialist".to_owned()));
}

#[test]
fn a_rule_that_breaks_is_told_to_the_model_and_the_person() {
    // A tube of 3 m is higher than the season allows
    let tube = ("create_tube", json!({ "name": "Mast", "width_mm": 25.4, "height_mm": 50.8, "wall_mm": 3.175, "length_mm": 3000, "axis": "z" }));
    let (provider, asked) = model(vec![calls(&[tube]), (200, text("a mast")), (200, text("It is too high."))]);
    let stop = AtomicBool::new(false);
    let o = work(&task("a mast"), &robot(), &Library::builtin(), &engine(), &[(provider, None)], &stop, &|_| {}).unwrap();
    assert!(!o.new_problems.is_empty() && o.text == "It is too high.", "{o:?}");
    assert!(asked.lock().unwrap()[2].to_string().contains("Automatic check of your draft"));
    assert!(!stop.load(Ordering::Relaxed));
}

#[test]
fn the_assistant_makes_a_template_and_changes_its_numbers() {
    let (provider, asked) = model(vec![
        calls(&[("list_makers", json!({})), ("list_makers", json!({ "id": "gear" }))]),
        calls(&[("make", json!({ "id": "gear", "fields": { "teeth": 40 }, "z_mm": 100 })), ("make", json!({ "id": "gear", "fields": { "teeth": 2 } }))]),
        calls(&[("make", json!({ "id": "gear", "fields": { "teeth": 60 }, "old": "Gear" }))]),
        (200, text("made")),
    ]);
    let o = work(&task("a gear"), &robot(), &Library::builtin(), &engine(), &[(provider, None)], &AtomicBool::new(false), &|_| {}).unwrap();
    let all = results(&asked);
    assert!(all.contains("robot_frc") && all.contains("Number of teeth: it must be from 8 to 300"), "{all}");
    let draft = o.draft.unwrap();
    assert_eq!(draft.parts.len(), 1, "{all}");
    assert!(matches!(draft.parts[0].features[0].kind, frc_model::FeatureKind::Gear { teeth: 60, .. }), "{all}");
}
