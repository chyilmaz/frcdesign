//! Model providers. Two wire formats cover them all: the Messages API of Anthropic, and Chat Completions, which OpenAI,
//! Gemini, Ollama, LM Studio and others speak.
//!
//! A key is an API key that the person made for this use. A subscription of a chat website is not an API key and is not
//! used.

use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::fmt;
use std::time::Duration;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Kind {
    Anthropic,
    OpenAiCompatible,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Provider {
    pub id: String,
    pub name: String,
    pub kind: Kind,
    /// Without a slash at the end
    pub base_url: String,
    /// Empty until the person chooses one of the models that the provider lists
    #[serde(default)]
    pub model: String,
    #[serde(default)]
    pub enabled: bool,
    /// Runs on this computer or in the own network, so nothing leaves it and no key is needed
    #[serde(default)]
    pub local: bool,
}

/// The providers of a new installation. All are off.
pub fn presets() -> Vec<Provider> {
    let p = |id: &str, name: &str, kind, base_url: &str, model: &str, local| Provider {
        id: id.into(), name: name.into(), kind, base_url: base_url.into(), model: model.into(), enabled: false, local,
    };
    vec![
        p("ollama", "Ollama", Kind::OpenAiCompatible, "http://127.0.0.1:11434/v1", "", true),
        p("anthropic", "Anthropic", Kind::Anthropic, "https://api.anthropic.com/v1", "claude-opus-5-5", false),
        p("openai", "OpenAI", Kind::OpenAiCompatible, "https://api.openai.com/v1", "", false),
        p("gemini", "Google Gemini", Kind::OpenAiCompatible, "https://generativelanguage.googleapis.com/v1beta/openai", "", false),
        p("custom", "Custom", Kind::OpenAiCompatible, "http://127.0.0.1:1234/v1", "", true),
    ]
}

#[derive(Clone, Debug, PartialEq)]
pub struct Call {
    pub id: String,
    pub name: String,
    pub input: Value,
    /// More data of the provider in this call, for example a signature. It goes back with the call.
    pub extra: Value,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Message {
    User(String),
    /// `raw` is the ID of the provider and the content as it came. Thoughts in it must go back unchanged, but only there.
    Assistant { text: String, calls: Vec<Call>, raw: Option<(String, Value)> },
    /// Answers to all calls of the message before: call ID, text, and if it failed
    Results(Vec<(String, String, bool)>),
}

#[derive(Clone, Debug, Serialize)]
pub struct Tool {
    pub name: &'static str,
    pub description: &'static str,
    /// JSON schema of the input
    pub schema: Value,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Reply {
    pub text: String,
    pub calls: Vec<Call>,
    pub raw: Option<(String, Value)>,
    pub input_tokens: u64,
    pub output_tokens: u64,
}

#[derive(Clone, Debug, PartialEq)]
pub enum ChatError {
    /// The key is missing or refused
    Auth,
    RateLimit,
    Unreachable(String),
    /// The provider answered with an error
    Refused(String),
    BadAnswer(String),
}

impl ChatError {
    /// True if another provider may succeed with the same request
    pub fn try_next(&self) -> bool {
        !matches!(self, ChatError::BadAnswer(_))
    }
}

impl fmt::Display for ChatError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            ChatError::Auth => write!(f, "the key is missing or was refused"),
            ChatError::RateLimit => write!(f, "the limit of the provider is reached"),
            ChatError::Unreachable(e) => write!(f, "the provider cannot be reached: {e}"),
            ChatError::Refused(e) => write!(f, "the provider refused the request: {e}"),
            ChatError::BadAnswer(e) => write!(f, "the answer cannot be used: {e}"),
        }
    }
}

const MOST_TOKENS: u32 = 16_000;

fn agent(limit: Duration) -> ureq::Agent {
    ureq::Agent::config_builder().timeout_global(Some(limit)).http_status_as_error(false).build().into()
}

impl Provider {
    fn request(&self, key: Option<&str>, path: &str, body: Option<&Value>, limit: Duration) -> Result<Value, ChatError> {
        if !self.local && key.is_none_or(str::is_empty) {
            return Err(ChatError::Auth);
        }
        let url = format!("{}/{path}", self.base_url.trim_end_matches('/'));
        // A key must not go over an open network
        if key.is_some_and(|k| !k.is_empty()) && !self.local && !url.starts_with("https://") {
            return Err(ChatError::Unreachable("a provider with a key needs https".into()));
        }
        let headers: Vec<(&str, String)> = match (self.kind, key.filter(|k| !k.is_empty())) {
            (Kind::Anthropic, k) => vec![("anthropic-version", "2023-06-01".into()), ("x-api-key", k.unwrap_or_default().into())],
            (Kind::OpenAiCompatible, Some(k)) => vec![("authorization", format!("Bearer {k}"))],
            (Kind::OpenAiCompatible, None) => vec![],
        };
        let agent = agent(limit);
        let sent = match body {
            Some(body) => headers.into_iter().fold(agent.post(&url), |r, (k, v)| r.header(k, v)).send_json(body),
            None => headers.into_iter().fold(agent.get(&url), |r, (k, v)| r.header(k, v)).call(),
        };
        let mut answer = sent.map_err(|e| ChatError::Unreachable(e.to_string()))?;
        let status = answer.status().as_u16();
        let text = answer.body_mut().read_to_string().map_err(|e| ChatError::BadAnswer(e.to_string()))?;
        let value: Value = serde_json::from_str(&text).unwrap_or(Value::Null);
        match status {
            200..=299 if !value.is_null() => Ok(value),
            200..=299 => Err(ChatError::BadAnswer("it is not JSON".into())),
            401 | 403 => Err(ChatError::Auth),
            429 => Err(ChatError::RateLimit),
            _ => {
                let error = value["error"]["message"].as_str().or(value["error"].as_str()).unwrap_or("no text");
                Err(ChatError::Refused(format!("{status}: {}", error.chars().take(300).collect::<String>())))
            }
        }
    }

    /// Names of the models; also the health check
    pub fn models(&self, key: Option<&str>) -> Result<Vec<String>, ChatError> {
        let answer = self.request(key, "models", None, Duration::from_secs(10))?;
        let list = answer["data"].as_array().ok_or_else(|| ChatError::BadAnswer("it has no list of models".into()))?;
        let mut names: Vec<String> = list.iter().filter_map(|m| m["id"].as_str()).map(|n| n.trim_start_matches("models/").to_owned()).collect();
        names.sort();
        Ok(names)
    }

    pub fn chat(&self, key: Option<&str>, system: &str, messages: &[Message], tools: &[Tool]) -> Result<Reply, ChatError> {
        if self.model.is_empty() {
            return Err(ChatError::Refused("no model is chosen".into()));
        }
        // A model on this computer can need minutes for a long prompt
        let limit = Duration::from_secs(if self.local { 600 } else { 300 });
        let reply = match self.kind {
            Kind::Anthropic => read_anthropic(&self.request(key, "messages", Some(&self.anthropic(system, messages, tools)), limit)?),
            Kind::OpenAiCompatible => read_openai(&self.request(key, "chat/completions", Some(&self.openai(system, messages, tools)), limit)?),
        }?;
        if reply.text.trim().is_empty() && reply.calls.is_empty() {
            return Err(ChatError::BadAnswer("it is empty".into()));
        }
        Ok(Reply { raw: reply.raw.map(|(_, v)| (self.id.clone(), v)), ..reply })
    }

    fn anthropic(&self, system: &str, messages: &[Message], tools: &[Tool]) -> Value {
        let messages: Vec<Value> = messages
            .iter()
            .map(|m| match m {
                Message::User(text) => json!({ "role": "user", "content": text }),
                Message::Assistant { raw: Some((id, content)), .. } if *id == self.id => json!({ "role": "assistant", "content": content }),
                Message::Assistant { text, calls, .. } => {
                    let text = (!text.is_empty()).then(|| json!({ "type": "text", "text": text }));
                    let calls = calls.iter().map(|c| json!({ "type": "tool_use", "id": c.id, "name": c.name, "input": c.input }));
                    json!({ "role": "assistant", "content": text.into_iter().chain(calls).collect::<Vec<_>>() })
                }
                Message::Results(results) => {
                    let block = |(id, text, failed): &(String, String, bool)| json!({ "type": "tool_result", "tool_use_id": id, "content": text, "is_error": failed });
                    json!({ "role": "user", "content": results.iter().map(block).collect::<Vec<_>>() })
                }
            })
            .collect();
        let tools: Vec<Value> = tools.iter().map(|t| json!({ "name": t.name, "description": t.description, "input_schema": t.schema })).collect();
        // The instructions and the tools are the same in every step, so the provider may keep them
        let system = json!([{ "type": "text", "text": system, "cache_control": { "type": "ephemeral" } }]);
        json!({ "model": self.model, "max_tokens": MOST_TOKENS, "system": system, "messages": messages, "tools": tools })
    }

    fn openai(&self, system: &str, messages: &[Message], tools: &[Tool]) -> Value {
        let mut list = vec![json!({ "role": "system", "content": system })];
        for m in messages {
            match m {
                Message::User(text) => list.push(json!({ "role": "user", "content": text })),
                Message::Assistant { text, calls, raw } => {
                    let mut message = json!({ "role": "assistant", "content": text });
                    if !calls.is_empty() {
                        let same = raw.as_ref().is_some_and(|(id, _)| *id == self.id);
                        let call = |c: &Call| {
                            let mut v = json!({ "id": c.id, "type": "function", "function": { "name": c.name, "arguments": c.input.to_string() } });
                            if same && !c.extra.is_null() {
                                v["extra_content"] = c.extra.clone();
                            }
                            v
                        };
                        message["tool_calls"] = calls.iter().map(call).collect();
                    }
                    list.push(message);
                }
                Message::Results(results) => {
                    list.extend(results.iter().map(|(id, text, _)| json!({ "role": "tool", "tool_call_id": id, "content": text })));
                }
            }
        }
        let tools: Vec<Value> =
            tools.iter().map(|t| json!({ "type": "function", "function": { "name": t.name, "description": t.description, "parameters": t.schema } })).collect();
        let mut body = json!({ "model": self.model, "messages": list });
        if !tools.is_empty() {
            body["tools"] = json!(tools);
        }
        body
    }
}

fn read_anthropic(v: &Value) -> Result<Reply, ChatError> {
    let blocks = v["content"].as_array().ok_or_else(|| ChatError::BadAnswer("it has no content".into()))?;
    let mut out = Reply {
        raw: Some((String::new(), v["content"].clone())),
        input_tokens: ["input_tokens", "cache_creation_input_tokens", "cache_read_input_tokens"].iter().filter_map(|k| v["usage"][k].as_u64()).sum(),
        output_tokens: v["usage"]["output_tokens"].as_u64().unwrap_or(0),
        ..Default::default()
    };
    for b in blocks {
        match b["type"].as_str() {
            Some("text") => out.text.push_str(b["text"].as_str().unwrap_or_default()),
            Some("tool_use") => out.calls.push(Call {
                id: b["id"].as_str().unwrap_or_default().into(),
                name: b["name"].as_str().unwrap_or_default().into(),
                input: b["input"].clone(),
                extra: Value::Null,
            }),
            _ => {}
        }
    }
    finished(v["stop_reason"].as_str(), out)
}

/// A part of an answer must not look like a complete one
fn finished(reason: Option<&str>, reply: Reply) -> Result<Reply, ChatError> {
    match reason {
        Some("max_tokens" | "length") => Err(ChatError::BadAnswer("it was cut off, because it is too long".into())),
        Some("refusal" | "content_filter") => Err(ChatError::BadAnswer("the model refused to answer".into())),
        _ => Ok(reply),
    }
}

fn read_openai(v: &Value) -> Result<Reply, ChatError> {
    let message = v["choices"].get(0).map(|c| &c["message"]).ok_or_else(|| ChatError::BadAnswer("it has no message".into()))?;
    let mut out = Reply {
        text: without_thoughts(message["content"].as_str().unwrap_or_default()),
        raw: Some(Default::default()),
        input_tokens: v["usage"]["prompt_tokens"].as_u64().unwrap_or(0),
        output_tokens: v["usage"]["completion_tokens"].as_u64().unwrap_or(0),
        ..Default::default()
    };
    for (i, c) in message["tool_calls"].as_array().into_iter().flatten().enumerate() {
        let arguments = &c["function"]["arguments"];
        let input = match arguments.as_str() {
            Some("") => json!({}),
            // A wrong text goes back to the model as a failed call
            Some(text) => serde_json::from_str(text).unwrap_or_else(|_| json!({ "unreadable_arguments": text })),
            None => arguments.clone(),
        };
        let id = c["id"].as_str().filter(|s| !s.is_empty()).map_or_else(|| format!("call_{i}"), str::to_owned);
        out.calls.push(Call { id, name: c["function"]["name"].as_str().unwrap_or_default().into(), input, extra: c["extra_content"].clone() });
    }
    finished(v["choices"][0]["finish_reason"].as_str(), out)
}

/// Some local models write their thoughts into the answer
fn without_thoughts(text: &str) -> String {
    let mut out = text.to_owned();
    while let (Some(a), Some(b)) = (out.find("<think>"), out.find("</think>")) {
        if b < a {
            break;
        }
        out.replace_range(a..b + "</think>".len(), "");
    }
    out.trim().to_owned()
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::{BufRead, BufReader, Read, Write};
    use std::net::TcpListener;

    /// Answers one request and gives back what it got: head and body
    fn server(status: u16, answer: Value) -> (String, std::thread::JoinHandle<(String, Value)>) {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let url = format!("http://{}/v1", listener.local_addr().unwrap());
        let thread = std::thread::spawn(move || {
            let (mut stream, _) = listener.accept().unwrap();
            let mut reader = BufReader::new(stream.try_clone().unwrap());
            let (mut head, mut size) = (String::new(), 0);
            loop {
                let mut line = String::new();
                reader.read_line(&mut line).unwrap();
                if let Some(n) = line.to_lowercase().strip_prefix("content-length:") {
                    size = n.trim().parse().unwrap();
                }
                if line == "\r\n" {
                    break;
                }
                head.push_str(&line);
            }
            let mut body = vec![0; size];
            reader.read_exact(&mut body).unwrap();
            let text = answer.to_string();
            write!(stream, "HTTP/1.1 {status} X\r\ncontent-type: application/json\r\ncontent-length: {}\r\nconnection: close\r\n\r\n{text}", text.len()).unwrap();
            (head.to_lowercase(), serde_json::from_slice(&body).unwrap_or(Value::Null))
        });
        (url, thread)
    }

    fn provider(kind: Kind, base_url: String) -> Provider {
        Provider { id: "t".into(), name: "T".into(), kind, base_url, model: "m".into(), enabled: true, local: true }
    }

    fn talk() -> Vec<Message> {
        vec![
            Message::User("hello".into()),
            Message::Assistant { text: "I look".into(), calls: vec![Call { id: "a1".into(), name: "overview".into(), input: json!({ "x": 1 }), extra: Value::Null }], raw: None },
            Message::Results(vec![("a1".into(), "nothing".into(), false)]),
        ]
    }

    fn tool() -> Tool {
        Tool { name: "overview", description: "d", schema: json!({ "type": "object", "properties": {} }) }
    }

    #[test]
    fn anthropic_format() {
        let answer = json!({ "content": [{ "type": "text", "text": "ok" }, { "type": "tool_use", "id": "t2", "name": "move", "input": { "dx": 5 } }],
            "stop_reason": "tool_use", "usage": { "input_tokens": 10, "cache_read_input_tokens": 5, "output_tokens": 7 } });
        let (url, thread) = server(200, answer);
        let reply = provider(Kind::Anthropic, url).chat(Some("secret"), "sys", &talk(), &[tool()]).unwrap();
        assert_eq!((reply.text.as_str(), reply.input_tokens, reply.output_tokens), ("ok", 15, 7));
        assert_eq!(reply.calls, [Call { id: "t2".into(), name: "move".into(), input: json!({ "dx": 5 }), extra: Value::Null }]);
        assert_eq!(reply.raw.unwrap().0, "t");
        let (head, body) = thread.join().unwrap();
        assert!(head.starts_with("post /v1/messages ") && head.contains("x-api-key: secret") && head.contains("anthropic-version: 2023-06-01"));
        assert_eq!(body["messages"][1]["content"][1]["type"], "tool_use");
        assert_eq!(body["messages"][2]["content"][0]["tool_use_id"], "a1");
        assert!(body["tools"][0]["input_schema"].is_object());
    }

    #[test]
    fn chat_completions_format() {
        let answer = json!({ "choices": [{ "message": { "content": "<think>hm</think>fine", "tool_calls": [
            { "id": "", "function": { "name": "move", "arguments": "{\"dx\": 5}" } }, { "id": "c2", "function": { "name": "bad", "arguments": "{" } }] } }],
            "usage": { "prompt_tokens": 3, "completion_tokens": 4 } });
        let (url, thread) = server(200, answer);
        let reply = provider(Kind::OpenAiCompatible, url).chat(None, "sys", &talk(), &[tool()]).unwrap();
        assert_eq!(reply.text, "fine");
        assert_eq!((reply.calls[0].id.as_str(), &reply.calls[0].input), ("call_0", &json!({ "dx": 5 })));
        assert_eq!(reply.calls[1].input["unreadable_arguments"], "{");
        let (head, body) = thread.join().unwrap();
        assert!(head.starts_with("post /v1/chat/completions ") && !head.contains("authorization"));
        assert_eq!(body["messages"][0]["role"], "system");
        assert_eq!(body["messages"][2]["tool_calls"][0]["function"]["arguments"], "{\"x\":1}");
        assert_eq!(body["messages"][3]["tool_call_id"], "a1");
    }

    #[test]
    fn data_of_the_provider_goes_back_to_it_only() {
        let signed = json!({ "google": { "thought_signature": "s" } });
        let answer = json!({ "choices": [{ "finish_reason": "tool_calls", "message": { "tool_calls": [{ "id": "c", "extra_content": signed, "function": { "name": "overview", "arguments": "" } }] } }] });
        let (url, _t) = server(200, answer);
        let p = provider(Kind::OpenAiCompatible, url);
        let r = p.chat(None, "", &talk(), &[]).unwrap();
        let next = [Message::Assistant { text: r.text, calls: r.calls, raw: r.raw }];
        assert_eq!(p.openai("", &next, &[])["messages"][1]["tool_calls"][0]["extra_content"], signed);
        let other = Provider { id: "other".into(), ..p };
        assert!(other.openai("", &next, &[])["messages"][1]["tool_calls"][0].get("extra_content").is_none());
        // Thoughts of Anthropic stay in their place
        let content = json!([{ "type": "thinking", "thinking": "hm", "signature": "s" }, { "type": "tool_use", "id": "t", "name": "overview", "input": {} }]);
        let (url, _t) = server(200, json!({ "content": content, "stop_reason": "tool_use" }));
        let p = provider(Kind::Anthropic, url);
        let r = p.chat(None, "", &talk(), &[]).unwrap();
        let next = [Message::Assistant { text: r.text, calls: r.calls, raw: r.raw }];
        assert_eq!(p.anthropic("", &next, &[])["messages"][0]["content"], content);
        assert_eq!(Provider { id: "other".into(), ..p }.anthropic("", &next, &[])["messages"][0]["content"][0]["type"], "tool_use");
    }

    #[test]
    fn a_part_of_an_answer_is_an_error() {
        let text = json!([{ "type": "text", "text": "The robot is" }]);
        for (kind, answer) in [
            (Kind::Anthropic, json!({ "content": text, "stop_reason": "max_tokens" })),
            (Kind::Anthropic, json!({ "content": [], "stop_reason": "refusal" })),
            (Kind::Anthropic, json!({ "content": [], "stop_reason": "end_turn" })),
            (Kind::OpenAiCompatible, json!({ "choices": [{ "finish_reason": "length", "message": { "content": "The robot is" } }] })),
        ] {
            let (url, _t) = server(200, answer);
            assert!(matches!(provider(kind, url).chat(None, "", &[], &[]), Err(ChatError::BadAnswer(_))));
        }
    }

    #[test]
    fn errors_are_told_apart() {
        for (status, want) in [(401, ChatError::Auth), (429, ChatError::RateLimit), (500, ChatError::Refused("500: broken".into()))] {
            let (url, _t) = server(status, json!({ "error": { "message": "broken" } }));
            assert_eq!(provider(Kind::Anthropic, url).chat(Some("k"), "", &[], &[]).unwrap_err(), want);
        }
        let closed = provider(Kind::OpenAiCompatible, "http://127.0.0.1:9/v1".into());
        assert!(matches!(closed.models(None), Err(ChatError::Unreachable(_))));
    }

    #[test]
    fn a_key_never_goes_over_plain_http_and_a_cloud_needs_a_key() {
        let cloud = Provider { local: false, ..provider(Kind::Anthropic, "http://example.invalid/v1".into()) };
        assert_eq!(cloud.models(None), Err(ChatError::Auth));
        assert!(matches!(cloud.models(Some("k")), Err(ChatError::Unreachable(e)) if e.contains("https")));
    }

    #[test]
    fn presets_are_off() {
        assert!(presets().iter().all(|p| !p.enabled));
    }
}
