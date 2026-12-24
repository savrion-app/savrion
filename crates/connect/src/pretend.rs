//! A pretend OpenAI, OpenRouter and ElevenLabs on this computer, for tests: the same paths and shapes as in their official
//! descriptions of 21 December 2026. `/<service>` stands before each path. The tests of the engine use this file too.
//!
//! What the words of a picture or a text say decides what goes wrong: `no credit`, `busy`, `down`, `refused`, `slow`, `svg`,
//! `html`, `huge`, `link`, `cut`, `moved`, `endless`, `no price`, and `late 50`: it stays open so many milliseconds after its last
//! word. And how a picture comes: `whole`, `in steps`, `bad draft`, `breaks`, `half`.

use base64::Engine as _;
use base64::engine::general_purpose::STANDARD;
use serde_json::{Value, json};
use std::io::{BufRead, BufReader, Read, Write};
use std::net::{TcpListener, TcpStream};
use std::sync::{Arc, Mutex};
use std::time::Duration;

/// Not a real key of anybody, and shaped like none.
pub const KEY: &str = "made-up-test-key-0123456789";

#[derive(Debug, Clone)]
pub struct Heard {
    pub path: String,
    pub head: String,
    pub body: Value,
}

pub struct Services {
    pub port: u16,
    heard: Arc<Mutex<Vec<Heard>>>,
}

impl Services {
    pub fn start() -> Self {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let port = listener.local_addr().unwrap().port();
        let heard = Arc::new(Mutex::new(vec![]));
        let all = heard.clone();
        std::thread::spawn(move || {
            for stream in listener.incoming().flatten() {
                let all = all.clone();
                std::thread::spawn(move || serve(stream, &all));
            }
        });
        Self { port, heard }
    }

    pub fn heard(&self) -> Vec<Heard> {
        self.heard.lock().unwrap().clone()
    }
}

/// A picture of one dot, whole.
pub fn picture() -> Vec<u8> {
    STANDARD.decode("iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR42mNkYPhfDwAChwGA60e6kgAAAABJRU5ErkJggg==").unwrap()
}

/// A second of silence, or nearly.
pub fn sound() -> Vec<u8> {
    let mut frame = vec![0xff, 0xfb, 0x90, 0xc4];
    frame.resize(417, 0);
    frame.repeat(38)
}

fn serve(stream: TcpStream, all: &Mutex<Vec<Heard>>) {
    let mut read = BufReader::new(stream.try_clone().unwrap());
    let (mut head, mut long) = (String::new(), 0);
    loop {
        let mut line = String::new();
        if read.read_line(&mut line).unwrap_or(0) == 0 {
            return;
        }
        if let Some((k, v)) = line.split_once(':')
            && k.eq_ignore_ascii_case("content-length")
        {
            long = v.trim().parse().unwrap_or(0);
        }
        if line == "\r\n" {
            break;
        }
        head += &line;
    }
    let mut body = vec![0; long];
    if read.read_exact(&mut body).is_err() {
        return;
    }
    let path = head.split(' ').nth(1).unwrap_or_default().to_string();
    let body: Value = serde_json::from_slice(&body).unwrap_or_default();
    all.lock().unwrap().push(Heard {
        path: path.clone(),
        head: head.clone(),
        body: body.clone(),
    });
    let low = head.to_lowercase();
    let known = low.contains(&format!("authorization: bearer {KEY}\r\n"))
        || low.contains(&format!("xi-api-key: {KEY}\r\n"));
    let (service, path) = path[1..].split_once('/').unwrap_or_default();
    let path = path.split('?').next().unwrap_or_default();
    let words = [&body["prompt"], &body["text"], &body["model"]]
        .iter()
        .filter_map(|v| v.as_str())
        .collect::<Vec<_>>()
        .join(" ");
    let mut to = Reply(stream);
    if !known {
        // As the real one, that shows a part of the key it got.
        return match service {
            "elevenlabs" => to.json(401, &json!({ "detail": { "status": "invalid_api_key", "message": "Invalid API key" } })),
            "openai" => to.json(401, &json!({ "error": { "message": format!("Incorrect API key provided: {}.", low.split("bearer ").nth(1).and_then(|k| k.lines().next()).unwrap_or_default()), "type": "invalid_request_error", "code": "invalid_api_key" } })),
            _ => to.json(401, &json!({ "error": { "message": "User not found.", "code": 401 } })),
        };
    }
    let wrong = [
        ("no credit", 402, 429, 401),
        ("busy", 429, 429, 429),
        ("down", 502, 500, 500),
        ("refused", 400, 400, 422),
    ];
    if let Some((what, router, ai, voice)) = wrong.into_iter().find(|w| words.contains(w.0)) {
        let text = "Your request was <b>refused</b>\n\u{202e}by the safety system.";
        let body = match service {
            "elevenlabs" if what == "refused" => {
                json!({ "detail": [{ "loc": ["body"], "msg": text, "type": "value_error" }] })
            }
            "elevenlabs" => {
                json!({ "detail": { "status": if what == "no credit" { "quota_exceeded" } else { "other" }, "message": text } })
            }
            _ => {
                json!({ "error": { "message": text, "code": if what == "no credit" { "insufficient_quota" } else { "x" } } })
            }
        };
        let status = match service {
            "openrouter" => router,
            "openai" => ai,
            _ => voice,
        };
        return to.json(status, &body);
    }
    if words.contains("slow") {
        std::thread::sleep(Duration::from_secs(3));
    }
    if words.contains("moved") {
        return to.raw(
            "302 Found",
            "Location: http://127.0.0.1:9/elsewhere\r\n",
            b"",
        );
    }
    match (service, path) {
        ("openai", "v1/models") => to.json(200, &json!({ "object": "list", "data": [{ "id": "gpt-image-2.6-flare" }] })),
        ("openai", "v1/images/generations" | "v1/images/edits") | ("openrouter", "api/v1/images") => {
            let data = match () {
                () if words.contains("svg") => STANDARD.encode("<svg xmlns='http://www.w3.org/2000/svg' onload='alert(1)'/>"),
                () if words.contains("html") => STANDARD.encode("<!doctype html><script>alert(1)</script>"),
                () if words.contains("huge") => {
                    let mut p = picture();
                    p[16..20].copy_from_slice(&90_000u32.to_be_bytes());
                    p[20..24].copy_from_slice(&90_000u32.to_be_bytes());
                    STANDARD.encode(p)
                }
                () => STANDARD.encode(picture()),
            };
            let data = match words.contains("link") {
                true => json!([{ "url": "http://127.0.0.1:9/secret.png", "media_type": "image/png" }]),
                false => json!([{ "b64_json": data, "media_type": "image/png" }]),
            };
            let usage = match service {
                "openai" => json!({ "input_tokens": 50, "input_tokens_details": { "text_tokens": 50, "image_tokens": 0 }, "output_tokens": 1000, "total_tokens": 1050 }),
                _ => json!({ "prompt_tokens": 0, "completion_tokens": 1000, "total_tokens": 1000, "cost": 0.04 }),
            };
            if body["stream"] == true && !words.contains("cut") && !words.contains("whole") {
                let what = if path.ends_with("edits") { "image_edit" } else { "image_generation" };
                to.head("200 OK", "Content-Type: text/event-stream; charset=utf-8\r\n");
                to.part(": keepalive\n\n");
                let draft = STANDARD.encode(if words.contains("bad draft") { b"<svg onload='alert(1)'/>".to_vec() } else { picture() });
                for n in 0..2 {
                    let one = json!({ "type": format!("{what}.partial_image"), "partial_image_index": n, "b64_json": draft });
                    to.part(&format!("event: {what}.partial_image\ndata: {one}\n\n"));
                    if words.contains("in steps") {
                        std::thread::sleep(Duration::from_millis(1500));
                    }
                }
                if words.contains("breaks") {
                    let one = json!({ "type": "error", "error": { "message": "The picture <b>broke</b> halfway.", "code": "x" } });
                    to.part(&format!("event: error\ndata: {one}\n\n"));
                    return;
                }
                if !words.contains("half") {
                    let mut one = data[0].clone();
                    one["type"] = format!("{what}.completed").into();
                    one["usage"] = usage;
                    to.part(&format!("event: {what}.completed\ndata: {one}\n\ndata: [DONE]\n\n"));
                }
                return;
            }
            let all = json!({ "created": 1, "data": data, "usage": usage });
            match words.contains("cut") {
                true => to.raw("200 OK", "Content-Length: 5000\r\n", all.to_string().as_bytes()),
                false => to.json(200, &all),
            }
        }
        ("openrouter", "api/v1/key") => to.json(200, &json!({ "data": { "label": "sk-…", "limit": 20, "limit_remaining": 12.5, "usage": 7.5, "is_free_tier": false } })),
        ("openrouter", "api/v1/images/models") => {
            let one = |id: &str, name: &str, formats: Value, least: u32, most: u32| {
                let ratios = json!({ "type": "enum", "values": ["1:1", "3:2", "2:3", "16:9"] });
                json!({ "id": id, "name": name, "supports_streaming": id.starts_with("bytedance"), "supported_parameters": { "aspect_ratio": ratios, "output_format": { "type": "enum", "values": formats },
                    "input_references": { "type": "range", "min": least, "max": most } } })
            };
            to.json(200, &json!({ "data": [
                one("bytedance-seed/seedream-5-5", "ByteDance: Seedream 5.5", json!(["png", "jpeg"]), 0, 10),
                one("google/gemini-nano-banana-3", "Google: Nano Banana 3", Value::Null, 0, 14),
                one("recraft/recraft-v4-vector", "Recraft: V4 Vector", json!(["svg"]), 0, 1),
                one("krea/k3-edit", "Krea: K3 Edit", json!(["png"]), 1, 8),
                one("recraft/recraft-v2", "Recraft: V2", Value::Null, 0, 0),
            ] }))
        }
        ("openrouter", "api/v1/models") => {
            let one = |id: &str, name: &str, tools: bool, out: &str| {
                let can = if tools { json!(["tools", "max_tokens"]) } else { json!(["max_tokens"]) };
                json!({ "id": id, "name": name, "supported_parameters": can, "architecture": { "input_modalities": ["text"], "output_modalities": [out] },
                    "reasoning": { "supported_efforts": ["high", "medium", "low"] }, "context_length": 200000 })
            };
            to.json(200, &json!({ "data": [
                one("z-ai/glm-5.4", "Z.ai: GLM 5.4", true, "text"),
                one("qwen/qwen4-max", "Qwen: Qwen4 Max", true, "text"),
                one("qwen/qwen4-max:batch", "Qwen: Qwen4 Max (batch)", true, "text"),
                one("words/only", "Words: Only", false, "text"),
                one("google/gemini-nano-banana-3", "Google: Nano Banana 3", true, "image"),
            ] }))
        }
        ("openrouter", "api/v1/chat/completions" | "api/v1/responses") if body["stream"] == true => {
            to.head("200 OK", "Content-Type: text/event-stream\r\n");
            to.part(": OPENROUTER PROCESSING\n\n");
            if words.contains("endless") {
                while to.part("data: {\"choices\":[{\"delta\":{\"content\":\"…\"}}]}\n\n") {
                    std::thread::sleep(Duration::from_millis(50));
                }
                return;
            }
            if path.ends_with("responses") {
                let done = json!({ "type": "response.completed", "response": { "id": "r", "usage": { "input_tokens": 1, "output_tokens": 1, "total_tokens": 2, "cost": 0.02 } } });
                to.part(&format!("event: response.completed\ndata: {done}\n\n"));
                let late = words.split("late ").nth(1).and_then(|n| n.parse().ok());
                std::thread::sleep(Duration::from_millis(late.unwrap_or(0)));
            } else if words.contains("no price") {
                to.part("data: {\"choices\":[{\"delta\":{\"content\":\"Hello\"}}]}\n\ndata: [DONE]\n\n");
            } else {
                to.part("data: {\"choices\":[{\"delta\":{\"content\":\"Hello\"}}]}\n\n");
                to.part("data: {\"choices\":[],\"usage\":{\"total_tokens\":2,\"cost\":0.01}}\n\ndata: [DONE]\n\n");
            }
        }
        ("openrouter", "api/v1/chat/completions") => to.json(200, &json!({ "choices": [{ "message": { "role": "assistant", "content": "Hello" } }], "usage": { "total_tokens": 2, "cost": 0.03 } })),
        ("elevenlabs", "v2/voices") => {
            let one = |id: &str, name: &str, accent: &str| json!({ "voice_id": id, "name": name, "category": "premade", "labels": { "gender": "female", "accent": accent, "use_case": "narrative_story" } });
            to.json(200, &json!({ "voices": [one("Voice2", "Sarah", "american"), one("Voice1", "Alice", "british"), one("../odd", "Odd", "x")], "has_more": false, "next_page_token": null }))
        }
        ("elevenlabs", "v1/user/subscription") => to.json(200, &json!({ "tier": "starter", "character_count": 2500, "character_limit": 30000 })),
        ("elevenlabs", p) if p.starts_with("v1/text-to-speech/") => match words.contains("html") {
            true => to.raw("200 OK", "Content-Type: audio/mpeg\r\n", b"<!doctype html><script>alert(1)</script>"),
            false => {
                let cost = body["text"].as_str().unwrap_or_default().chars().count();
                to.raw("200 OK", &format!("Content-Type: audio/mpeg\r\ncharacter-cost: {cost}\r\n"), &sound())
            }
        },
        _ => to.json(404, &json!({ "error": { "message": "Not found", "code": 404 } })),
    }
}

struct Reply(TcpStream);

/// Says that this was all, and waits until the other side has gone. Closing at once is now and then a broken connection on
/// Windows, and an answer without a length has no other end.
impl Drop for Reply {
    fn drop(&mut self) {
        let _ = self.0.shutdown(std::net::Shutdown::Write);
        let _ = self.0.set_read_timeout(Some(Duration::from_secs(5)));
        let _ = std::io::copy(&mut self.0, &mut std::io::sink());
    }
}

impl Reply {
    fn head(&mut self, status: &str, more: &str) {
        let _ = self
            .0
            .write_all(format!("HTTP/1.1 {status}\r\n{more}Connection: close\r\n\r\n").as_bytes());
    }

    fn part(&mut self, text: &str) -> bool {
        self.0
            .write_all(text.as_bytes())
            .and_then(|()| self.0.flush())
            .is_ok()
    }

    fn raw(&mut self, status: &str, more: &str, body: &[u8]) {
        let long = match more.to_lowercase().contains("content-length") {
            true => String::new(),
            false => format!("Content-Length: {}\r\n", body.len()),
        };
        self.head(status, &format!("{more}{long}"));
        let _ = self.0.write_all(body);
    }

    fn json(&mut self, status: u16, body: &Value) {
        self.raw(
            &format!("{status} Answer"),
            "Content-Type: application/json\r\n",
            body.to_string().as_bytes(),
        );
    }
}
