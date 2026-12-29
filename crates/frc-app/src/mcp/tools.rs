//! The calls of MCP clients: all tools of the assistant, and more that need the application.
//!
//! A change goes into the project at once as one step, or into a proposal that the person accepts, as the settings say.

use crate::assistant::Proposal;
use crate::{App, lock, now};
use frc_ai::provider::Tool;
use frc_ai::tools::{self, Bench};
use frc_engine::library::Shape;
use frc_engine::mechanism::Motor;
use frc_model::Document;
use serde_json::{Value, json};
use std::path::PathBuf;
use std::time::Instant;

type Result<T> = std::result::Result<T, String>;

/// Directions to the camera; X is forward, Y is left
const VIEWS: &[(&str, [f64; 3])] = &[
    ("iso", [1.0, -1.2, 0.8]), ("iso_back", [-1.0, 1.2, 0.8]), ("front", [1.0, 0.0, 0.0]), ("back", [-1.0, 0.0, 0.0]), ("left", [0.0, 1.0, 0.0]),
    ("right", [0.0, -1.0, 0.0]), ("top", [0.0, 0.0, 1.0]), ("bottom", [0.0, 0.0, -1.0]),
];

/// Formats of an export and the end of the file name
const FORMATS: &[(&str, &str)] =
    &[("step", "step"), ("stl", "stl"), ("obj", "obj"), ("3mf", "3mf"), ("dxf", "dxf"), ("svg", "svg"), ("html", "html"), ("drawing", "html"), ("guide", "html"), ("csv", "csv")];

fn own() -> Vec<Tool> {
    let names = |list: &[(&'static str, _)]| list.iter().map(|x| x.0).collect::<Vec<_>>();
    let steps = json!({ "type": "object", "properties": { "steps": { "type": "integer", "minimum": 1, "maximum": 50, "description": "default 1" } } });
    let views: Vec<&str> = VIEWS.iter().map(|v| v.0).collect();
    vec![
        Tool {
            name: "picture",
            description: "Gives a picture (PNG) of the 3D view, without a change of what the person sees. Look at it after a change of the shape. It shows your proposal, if one waits for the person.",
            schema: json!({ "type": "object", "properties": {
                "view": { "type": "string", "enum": views, "description": "where the camera is; default iso, which is front, right and above" },
                "direction": { "type": "array", "items": { "type": "number" }, "minItems": 3, "maxItems": 3, "description": "instead of view: direction to the camera [x, y, z]; X forward, Y left, Z up" },
                "item": { "type": "string", "description": "optional: ID or name of a part or an instance that fills the picture" },
                "alone": { "type": "boolean", "description": "with item: hide everything else; default false" },
                "width": { "type": "integer", "minimum": 200, "maximum": 1600, "description": "pixels, default 1024" },
                "height": { "type": "integer", "minimum": 200, "maximum": 1600, "description": "pixels, default 768" }
            } }),
        },
        Tool { name: "selection", description: "What the person has selected in the window: items, faces with place and direction, edges. Use it when the person says \"this part\" or \"this face\".", schema: json!({ "type": "object", "properties": {} }) },
        Tool { name: "analysis", description: "Mass, centre of mass, size, checks that do not pass, the parts list and the wires.", schema: json!({ "type": "object", "properties": {} }) },
        Tool { name: "list_templates", description: "The templates for build_template, with an example for each one and the library keys that fit.", schema: json!({ "type": "object", "properties": {} }) },
        Tool {
            name: "undo",
            description: "Takes back your last changes. It stops before a step that the person made.",
            schema: steps.clone(),
        },
        Tool { name: "redo", description: "Makes the changes again that undo took back.", schema: steps },
        Tool {
            name: "save",
            description: "Saves the project. Without a path it goes to the place where the project was opened or saved. A proposal that waits is not saved.",
            schema: json!({ "type": "object", "properties": {
                "path": { "type": "string", "description": "optional: complete path that ends with .frcdesign" },
                "overwrite": { "type": "boolean", "description": "allows to replace another project at this path; only if the person wants it" }
            } }),
        },
        Tool {
            name: "export",
            description: "Writes a file: step, stl, obj, 3mf (shapes), dxf, svg (outline of one part), html (drill sheet of one part), drawing (three views of one part as html), guide (assembly guide as html), csv (parts list). A proposal that waits is not in it.",
            schema: json!({ "type": "object", "required": ["format", "path"], "properties": {
                "format": { "type": "string", "enum": names(FORMATS) },
                "path": { "type": "string", "description": "complete path with the right end, for example .step; the directory must exist" },
                "part": { "type": "string", "description": "ID or name of one part; dxf, svg, html and drawing need it" },
                "items": { "type": "array", "items": { "type": "string" }, "description": "optional: IDs or names of instances; without it the whole robot" },
                "turkish": { "type": "boolean", "description": "text of the pages in Turkish; default false" },
                "overwrite": { "type": "boolean", "description": "allows to replace a file; only if the person wants it" }
            } }),
        },
    ]
}

/// Every tool. A new tool of the assistant is here without more work.
pub(super) fn all() -> Vec<Tool> {
    tools::all().into_iter().chain(own()).collect()
}

pub(super) fn only_reads(name: &str) -> bool {
    tools::READ.contains(&name) || ["picture", "selection", "analysis", "list_templates"].contains(&name)
}

/// `claude-code` becomes `Claude Code`. The name comes from the client, so it is only for people.
pub(super) fn name_of(client: &str) -> String {
    let clean: String = client.chars().map(|c| if c.is_alphanumeric() || " .()".contains(c) { c } else { ' ' }).take(40).collect();
    let words = clean.split_whitespace().map(|w| {
        if w == "ai" {
            return "AI".into();
        }
        let mut c = w.chars();
        c.next().map_or_else(String::new, |first| first.to_uppercase().chain(c).collect())
    });
    let name = words.collect::<Vec<String>>().join(" ");
    if name.is_empty() { "MCP".into() } else { name }
}

fn text(v: impl Into<String>) -> Value {
    json!({ "type": "text", "text": v.into() })
}

fn round(v: f64) -> f64 {
    (v * 1000.0).round() / 1000.0
}

fn short(text: &str, most: usize) -> String {
    if text.chars().count() > most { text.chars().take(most).chain(['…']).collect() } else { text.into() }
}

/// A place for a new file: complete, with the right end, and not one that exists
fn target(args: &Value, end: &str, own: Option<&PathBuf>) -> Result<PathBuf> {
    let path = PathBuf::from(args["path"].as_str().filter(|p| !p.is_empty()).ok_or("the field path is missing")?);
    if !path.is_absolute() {
        return Err("give the complete path".into());
    }
    if !path.extension().is_some_and(|e| e.eq_ignore_ascii_case(end)) {
        return Err(format!("the path must end with .{end}"));
    }
    if !path.parent().is_some_and(|p| p.is_dir()) {
        return Err("the directory of this path does not exist".into());
    }
    if own != Some(&path) && path.symlink_metadata().is_ok() && args["overwrite"] != true {
        return Err("there is a file at this path already; choose another name, or set overwrite if the person wants to replace it".into());
    }
    Ok(path)
}

impl App {
    pub(super) fn at(&self) -> (u64, u64) {
        let p = self.project();
        (p.number, p.history.revision())
    }

    /// Runs one tool and gives the content for the client, and true if the tool failed
    pub(super) fn mcp_call(&self, client: &str, tool: &str, args: &Value) -> (Vec<Value>, bool) {
        let _alone = lock(&self.mcp.turn);
        let started = Instant::now();
        let before = self.at();
        let known = lock(&self.mcp.inner).known.get(client).copied();
        let decision = lock(&self.assistant).news.take();
        let news = match (decision, known) {
            (Some(d), _) => Some(format!("(The person {d} your proposal.)")),
            (None, Some(k)) if k.0 != before.0 => Some("(Another project is open now. Call overview.)".into()),
            (None, Some(k)) if k != before => Some("(The project changed after your last call. Call overview if it matters.)".into()),
            _ => None,
        };
        let result = self.mcp_tool(client, tool, args);
        let after = self.at();
        let failed = result.is_err();
        let mut content = result.unwrap_or_else(|e| vec![text(e)]);
        content.extend(news.map(text));

        let subject = ["name", "id", "part", "item", "template", "key", "path", "query"].iter().find_map(|k| args[*k].as_str()).unwrap_or_default();
        let reason = if failed { format!(": {}", content[0]["text"].as_str().unwrap_or_default()) } else { String::new() };
        let line = format!("{client}: {tool} {} ({} ms){reason}", short(subject, 80), started.elapsed().as_millis());
        self.note(if failed { "warning" } else { "info" }, short(&line, 400));
        self.mcp.tell(|m| {
            m.last = json!({ "at": now(), "who": client, "tool": tool, "failed": failed });
            m.known.insert(client.into(), after);
        });
        (content, failed)
    }

    fn mcp_tool(&self, client: &str, tool: &str, args: &Value) -> Result<Vec<Value>> {
        let plain = |v: Value| Ok(vec![text(v.to_string())]);
        match tool {
            "picture" => self.mcp_picture(client, args),
            "selection" => plain(self.ask_window(json!({ "kind": "selection" }))?),
            "analysis" => plain(self.short_analysis()?),
            "list_templates" => plain(self.templates()),
            "undo" | "redo" => plain(self.step(client, tool == "undo", args["steps"].as_u64().unwrap_or(1).clamp(1, 50))?),
            "save" => {
                let own = self.project().path.clone();
                let path = if args["path"].is_null() { None } else { Some(target(args, "frcdesign", own.as_ref())?) };
                if path.is_none() && own.is_none() {
                    return Err("the project was never saved; give a path".into());
                }
                self.save(path, false)?;
                let path = self.project().path.clone();
                self.mcp_note(client, &format!("Save {}", path.as_deref().and_then(|p| p.file_name()).unwrap_or_default().to_string_lossy()), "file");
                plain(json!({ "saved": path }))
            }
            "export" => {
                let format = args["format"].as_str().unwrap_or_default();
                let (_, end) = FORMATS.iter().find(|f| f.0 == format).ok_or("this format is not supported; see the schema")?;
                let path = target(args, end, None)?;
                let mut request = json!({ "format": format, "path": path, "turkish": args["turkish"] == true });
                let library = self.library();
                let bench = self.bench(client, &library, self.document());
                if let Some(part) = args["part"].as_str() {
                    request["part"] = json!(bench.part_id(part)?);
                }
                if let Some(items) = args["items"].as_array().filter(|i| !i.is_empty()) {
                    request["items"] = json!(items.iter().filter_map(Value::as_str).map(|i| bench.find(i)).collect::<Result<Vec<_>>>()?);
                }
                let crate::Reply::Json(done) = self.export(&request)? else { return Err("the export gave no answer".into()) };
                self.mcp_note(client, &format!("Export {}", path.file_name().unwrap_or_default().to_string_lossy()), "file");
                plain(done)
            }
            _ => self.mcp_bench(client, tool, args),
        }
    }

    fn bench<'a>(&'a self, client: &str, library: &'a frc_engine::Library, draft: Document) -> Bench<'a> {
        Bench { draft, library, engine: &self.engine, author: client.into(), changes: vec![] }
    }

    /// What the client works on: its proposal, or the project. Also the project number and revision below it.
    fn mcp_draft(&self) -> Result<(Document, (u64, u64), bool)> {
        let mut a = lock(&self.assistant);
        let p = self.project();
        let at = (p.number, p.history.revision());
        match &a.proposal {
            Some(q) if q.by.is_some() && q.base != at.1 => {
                let n = q.changes.len();
                a.proposal = None;
                Err(format!("The person changed the project, so your proposal with {n} changes is gone. Call overview and make the changes again."))
            }
            Some(q) if q.by.is_some() => Ok((q.draft.clone(), at, true)),
            _ => Ok((p.history.doc().clone(), at, false)),
        }
    }

    /// A tool of the assistant
    fn mcp_bench(&self, client: &str, tool: &str, args: &Value) -> Result<Vec<Value>> {
        let library = self.library();
        // The person can work during a call. Then the call runs again on the newer project, so no edit is lost.
        for _ in 0..5 {
            let (document, at, waiting) = self.mcp_draft()?;
            let propose = waiting || lock(&self.settings).mcp_ask;
            if propose && !only_reads(tool) {
                let a = lock(&self.assistant);
                if a.busy || a.proposal.as_ref().is_some_and(|p| p.by.is_none()) {
                    return Err("the assistant in the window works or has a proposal; the person must decide about it first".into());
                }
            }
            let mut bench = self.bench(client, &library, document.clone());
            let (answer, failed) = bench.call(tool, args);
            if failed {
                return Err(answer);
            }
            if bench.draft == document {
                return Ok(vec![text(answer)]);
            }
            let what = short(&bench.changes.join(", "), 160);
            if propose {
                let mut a = lock(&self.assistant);
                let p = self.project();
                if a.busy || (p.number, p.history.revision()) != at {
                    continue;
                }
                let proposal = a.proposal.get_or_insert_with(|| Proposal { draft: document.clone(), base: at.1, changes: vec![], problems: vec![], by: Some(client.into()), before: vec![] });
                proposal.before.push(document);
                proposal.draft = bench.draft;
                proposal.changes.push(what.clone());
                let n = proposal.changes.len();
                drop((p, a));
                self.mcp_note(client, &what, "proposal");
                return Ok(vec![text(answer), text(format!("(This is a proposal with {n} changes now. The person accepts or discards it in the window of FRCDesign.)"))]);
            }
            let mut p = self.project();
            if p.number != at.0 {
                return Err("another project was opened during the call; call overview".into());
            }
            if p.history.revision() != at.1 {
                continue;
            }
            p.history.commit(format!("{client}: {what}"), bench.draft).map_err(crate::text)?;
            drop(p);
            self.mcp_note(client, &what, "change");
            return Ok(vec![text(answer)]);
        }
        Err("the person is changing the project; try again".into())
    }

    /// Undo and redo, but only of steps that this client made
    fn step(&self, client: &str, back: bool, steps: u64) -> Result<Value> {
        let verb = if back { "Undo" } else { "Redo" };
        let (_, _, waiting) = self.mcp_draft()?;
        let mut done: Vec<String> = vec![];
        if waiting {
            if !back {
                return Err("redo does not work in a proposal; make the change again".into());
            }
            let mut a = lock(&self.assistant);
            for _ in 0..steps {
                let Some(p) = &mut a.proposal else { break };
                let Some(before) = p.before.pop() else { break };
                p.draft = before;
                done.extend(p.changes.pop());
                if p.before.is_empty() {
                    a.proposal = None;
                }
            }
            drop(a);
            self.mcp_note(client, &format!("{verb}: {}", short(&done.join(", "), 160)), "proposal");
            return Ok(json!({ "taken_out_of_the_proposal": done }));
        }
        if lock(&self.settings).mcp_ask {
            return Err("only the person can undo accepted changes now; there is no proposal".into());
        }
        let mut p = self.project();
        let mine = format!("{client}: ");
        for _ in 0..steps {
            let (undo, redo) = p.history.labels();
            let next = if back { undo.last() } else { redo.first() };
            if !next.is_some_and(|l| l.starts_with(&mine)) {
                break;
            }
            done.extend(if back { p.history.undo() } else { p.history.redo() });
        }
        drop(p);
        if done.is_empty() {
            return Err(format!("there is no step of yours to {}; the last step is one of the person", verb.to_lowercase()));
        }
        let names: Vec<&str> = done.iter().map(|l| l.strip_prefix(&mine).unwrap_or(l)).collect();
        self.mcp_note(client, &format!("{verb}: {}", short(&names.join(", "), 160)), "change");
        Ok(json!({ if back { "undone" } else { "done_again" }: names }))
    }

    fn mcp_picture(&self, client: &str, args: &Value) -> Result<Vec<Value>> {
        let (document, _, waiting) = self.mcp_draft()?;
        let view = args["view"].as_str().unwrap_or("iso");
        let direction = match args["direction"].as_array() {
            Some(d) => {
                let d: Vec<f64> = d.iter().filter_map(Value::as_f64).collect();
                <[f64; 3]>::try_from(d).ok().filter(|d| d.iter().map(|v| v * v).sum::<f64>() > 1e-12).ok_or("direction must have three numbers that are not all 0")?
            }
            None => VIEWS.iter().find(|v| v.0 == view).ok_or_else(|| format!("the view {view:?} is not known; see the schema"))?.1,
        };
        let library = self.library();
        let bench = self.bench(client, &library, document);
        let item = args["item"].as_str().filter(|i| !i.is_empty()).map(|i| bench.find(i)).transpose()?;
        let size = |key: &str, normal: u64| args[key].as_u64().unwrap_or(normal).clamp(200, 1600);
        let (width, height) = (size("width", 1024), size("height", 768));
        let answer = self.ask_window(json!({ "kind": "picture", "proposal": waiting, "from": direction, "item": item, "alone": args["alone"] == true, "width": width, "height": height }))?;
        let data = answer["png"].as_str().filter(|d| !d.is_empty()).ok_or("the window gave no picture")?;
        Ok(vec![json!({ "type": "image", "data": data, "mimeType": "image/png" })])
    }

    fn short_analysis(&self) -> Result<Value> {
        let (document, _, _) = self.mcp_draft()?;
        let a = self.analysis(&document);
        let names: std::collections::HashMap<String, &String> = document.assemblies.iter().flat_map(|a| a.instances.iter().map(|i| (i.id.to_string(), &i.name))).collect();
        let list = |v: &Value| v.as_array().cloned().unwrap_or_default();
        let near = |v: &Value| json!(list(v).iter().filter_map(Value::as_f64).map(round).collect::<Vec<_>>());
        let one = |v: &Value| v.as_f64().map(round);
        let bom = list(&a["bom"]);
        Ok(json!({
            "mass_kg": one(&a["mass"]["mass_kg"]), "mass_without_battery_kg": one(&a["mass"]["mass_without_battery_kg"]), "center_of_mass_mm": near(&a["mass"]["center"]),
            "without_known_mass": list(&a["mass"]["unknown"]).iter().map(|i| i.as_str().and_then(|i| names.get(i)).map_or_else(|| i.clone(), |n| json!(n))).take(30).collect::<Vec<_>>(),
            "low_mm": near(&a["extent"]["low"]), "high_mm": near(&a["extent"]["high"]), "frame_perimeter_mm": one(&a["extent"]["frame_perimeter"]),
            "checks_that_do_not_pass": list(&a["findings"]).iter().filter(|f| f["level"] != "pass").map(|f| json!({
                "check": f["code"], "result": f["level"], "rule": f["rule"], "value": one(&f["value"]), "limit": one(&f["limit"]), "unit": f["unit"], "detail": f["detail"]
            })).take(40).collect::<Vec<_>>(),
            "parts_list_lines": bom.len(),
            "parts_list": bom.iter().take(60).map(|l| json!({ "name": l["name"], "count": l["count"], "mass_kg_each": one(&l["mass_kg"]), "made_by_the_team": l["made"] })).collect::<Vec<_>>(),
            "wires": list(&a["wires"]).iter().take(40).map(|w| json!({ "wire": w["wire"], "length_mm": one(&w["length_mm"]), "loss_v": one(&w["loss_v"]) })).collect::<Vec<_>>(),
        }))
    }

    /// The names and the fields come from the tool, so a new template is here too
    fn templates(&self) -> Value {
        let tool = tools::all().into_iter().find(|t| t.name == "build_template");
        let library = self.library();
        let modules: Vec<&str> = library.all().filter(|c| matches!(c.shape, Some(Shape::Swerve { .. }))).map(|c| &*c.id).collect();
        let motors: Vec<&str> = library.all().filter(|c| Motor::of(c).is_some()).map(|c| &*c.id).collect();
        json!({
            "templates": tool.as_ref().map(|t| &t.schema["properties"]["template"]["enum"]), "fields": tool.as_ref().map(|t| t.description), "examples": examples(),
            "keys_for_module": modules, "keys_for_motor": motors,
        })
    }

    /// Texts that a client can read without a tool
    pub(super) fn mcp_resource(&self, uri: &str) -> Result<Value> {
        match uri {
            "frcdesign://project/overview" => {
                let library = self.library();
                let (text, failed) = self.bench("", &library, self.mcp_draft()?.0).call("overview", &Value::Null);
                if failed { Err(text) } else { Ok(json!(text)) }
            }
            "frcdesign://project/analysis" => Ok(json!(self.short_analysis()?.to_string())),
            _ => Err("there is no such resource".into()),
        }
    }
}

fn examples() -> Value {
    json!([
        { "template": "swerve_chassis", "length_mm": 700, "width_mm": 650, "module": "sds-mk4i", "motor": "wcp-kraken-x60" },
        { "template": "elevator", "height_mm": 700, "width_mm": 400, "travel_mm": 500, "base_z_mm": 62, "x_mm": 0 },
        { "template": "arm", "length_mm": 500, "pivot_z_mm": 450, "x_mm": 0, "min_deg": -30, "max_deg": 90 },
        { "template": "gearbox", "width_mm": 180, "height_mm": 100, "spacing_mm": 50, "thickness_mm": 6.35 }
    ])
}
