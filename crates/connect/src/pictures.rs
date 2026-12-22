//! Makes a picture, or changes one. OpenAI: https://developers.openai.com/api/docs/guides/image-generation. OpenRouter:
//! https://openrouter.ai/docs/guides/overview/multimodal/image-generation. Both read on 21 December 2026.
//!
//! The picture is asked for inside the answer. An address in an answer is never followed.

use crate::bytes::{MOST, look, measure};
use crate::{Cost, Kind, Line, Service, Trouble, is_model, plain};
use base64::Engine as _;
use base64::engine::general_purpose::STANDARD;
use serde_json::{Value, json};
use std::time::Duration;

/// "Complex prompts may take up to 2 minutes." Longer, because an answer that is given up can still cost money.
const PATIENCE: Duration = Duration::from_secs(300);
/// How often OpenAI shows a picture on its way. Each costs 100 tokens of a picture, so 0.3 cents.
const DRAFTS: u32 = 2;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Shape {
    Square,
    Wide,
    Tall,
}

#[derive(Debug, Clone)]
pub struct Draw {
    pub words: String,
    /// The picture to change. Whole, as it is on the disk.
    pub from: Option<Vec<u8>>,
    /// None: the model chooses, and a picture that is changed keeps its own.
    pub shape: Option<Shape>,
    /// "" is the usual one.
    pub model: String,
}

#[derive(Debug)]
pub struct Drawn {
    pub bytes: Vec<u8>,
    pub kind: Kind,
    /// Width and height.
    pub size: [u32; 2],
    pub cost: Cost,
}

#[derive(Debug, Clone, PartialEq)]
pub struct PictureModel {
    pub id: String,
    pub name: String,
    /// It can change a picture too.
    pub changes: bool,
}

/// The first one is what a new connection starts with.
const OPENAI: [(&str, &str); 2] = [
    ("gpt-image-2.6-flare", "GPT Image 2.6 Flare, fast"),
    (
        "gpt-image-2.6-sunburst",
        "GPT Image 2.6 Sunburst, most precise",
    ),
];
const OPENROUTER: &str = "google/gemini-nano-banana-3";

/// US dollars for a million tokens of each of `OPENAI`: words in, picture in, picture out.
const PRICE: [f64; 3] = [5.0, 8.0, 30.0];

pub fn usual(service: Service) -> &'static str {
    match service {
        Service::OpenAi => OPENAI[0].0,
        _ => OPENROUTER,
    }
}

/// What can be chosen. The usual one comes first.
pub async fn picture_models(line: &Line) -> Result<Vec<PictureModel>, Trouble> {
    if line.service == Service::OpenAi {
        let one = |(id, name): (&str, &str)| PictureModel {
            id: id.into(),
            name: name.into(),
            changes: true,
        };
        return Ok(OPENAI.map(one).into());
    }
    let mut all: Vec<PictureModel> = known(line)
        .await?
        .iter()
        .filter_map(|m| {
            let id = m["id"].as_str().filter(|i| is_model(i))?;
            let p = &m["supported_parameters"];
            let (least, most) = references(p);
            // One that only changes pictures, or that draws in SVG: a file that can hold a program.
            let svg = p["output_format"]["values"] == json!(["svg"]);
            (least == 0 && !svg).then(|| PictureModel {
                id: id.into(),
                name: plain(m["name"].as_str().unwrap_or(id), &line.key),
                changes: most > 0,
            })
        })
        .collect();
    all.sort_by_key(|m| m.id != OPENROUTER);
    Ok(all)
}

fn references(p: &Value) -> (u64, u64) {
    let n = |k: &str| p["input_references"][k].as_u64().unwrap_or(0);
    (n("min"), n("max"))
}

async fn known(line: &Line) -> Result<Vec<Value>, Trouble> {
    let mut v = line
        .json(line.ask("/api/v1/images/models"), 16 << 20)
        .await?;
    match v["data"].take() {
        Value::Array(all) => Ok(all),
        _ => Err(Trouble::Odd("a list of models")),
    }
}

/// The picture in base64, when it is one.
pub(crate) fn inside(v: &Value) -> Option<Vec<u8>> {
    let bytes = STANDARD.decode(v.as_str()?).ok()?;
    look(&bytes)?.is_picture().then_some(bytes)
}

/// `drafts` gets how it looks on the way, from a service that shows it.
pub async fn draw(
    line: &Line,
    how: &Draw,
    drafts: &(dyn Fn(Vec<u8>) + Sync),
) -> Result<Drawn, Trouble> {
    let model = if how.model.is_empty() {
        usual(line.service)
    } else {
        &how.model
    };
    if !is_model(model) {
        return Err(Trouble::Here(
            "Choose another model for pictures under Plugins.".into(),
        ));
    }
    let from = match &how.from {
        Some(bytes) => {
            let kind = look(bytes).filter(|k| k.is_picture()).ok_or_else(|| {
                Trouble::Here("Only a PNG, JPEG or WebP picture up to 25 MB can be changed.".into())
            })?;
            Some(format!(
                "data:{};base64,{}",
                kind.mime(),
                STANDARD.encode(bytes)
            ))
        }
        None => None,
    };
    let (path, body) = match line.service {
        Service::OpenAi => {
            let size = match how.shape {
                Some(Shape::Square) => "1024x1024",
                Some(Shape::Wide) => "1536x1024",
                Some(Shape::Tall) => "1024x1536",
                None => "auto",
            };
            let mut body = json!({ "model": model, "prompt": how.words, "n": 1, "size": size, "output_format": "png",
                "stream": true, "partial_images": DRAFTS });
            match from {
                Some(url) => {
                    body["images"] = json!([{ "image_url": url }]);
                    ("/v1/images/edits", body)
                }
                None => ("/v1/images/generations", body),
            }
        }
        Service::OpenRouter => ("/api/v1/images", open_router(line, how, model, from).await?),
        Service::ElevenLabs => return Err(Trouble::Odd("a picture")),
    };
    let mut ask = line.ask(path);
    ask.body = Some(body.to_string().into_bytes());
    ask.patience = Some(PATIENCE);
    // In base64 it is a third larger, and there are words around it.
    let v = line.steps(ask, MOST / 3 * 4 + (1 << 20), drafts).await?;
    let odd = || Trouble::Odd("a picture");
    let bytes = inside(&v["data"][0]["b64_json"]).ok_or_else(odd)?;
    let (kind, size) = measure(&bytes).ok_or_else(odd)?;
    let cost = cost(line.service, model, &v["usage"]);
    Ok(Drawn {
        bytes,
        kind,
        size,
        cost,
    })
}

/// Models differ in what they take, and one that gets more than that refuses.
async fn open_router(
    line: &Line,
    how: &Draw,
    model: &str,
    from: Option<String>,
) -> Result<Value, Trouble> {
    let all = known(line).await?;
    let gone = || {
        Trouble::Here(
            "OpenRouter doesn’t have this picture model anymore. Choose another one under Plugins."
                .into(),
        )
    };
    let m = all.iter().find(|m| m["id"] == model).ok_or_else(gone)?;
    let p = &m["supported_parameters"];
    let takes = |what: &str, value: &str| {
        let values = p[what]["values"].as_array();
        values.is_some_and(|l| l.iter().any(|v| v == value))
    };
    let mut body = json!({ "model": model, "prompt": how.words });
    let shape = how.shape.map(|s| match s {
        Shape::Square => "1:1",
        Shape::Wide => "3:2",
        Shape::Tall => "2:3",
    });
    if let Some(shape) = shape.filter(|s| takes("aspect_ratio", s)) {
        body["aspect_ratio"] = shape.into();
    }
    // It asks for the drafts itself, and they cost nothing there.
    if m["supports_streaming"] == true {
        body["stream"] = true.into();
    }
    if takes("output_format", "png") {
        body["output_format"] = "png".into();
    }
    if let Some(url) = from {
        if references(p).1 == 0 {
            let text =
                "This picture model can only make new pictures. Choose another one under Plugins.";
            return Err(Trouble::Here(text.into()));
        }
        body["input_references"] = json!([{ "type": "image_url", "image_url": { "url": url } }]);
    }
    Ok(body)
}

fn cost(service: Service, model: &str, usage: &Value) -> Cost {
    if service == Service::OpenRouter {
        return Cost {
            usd: amount(&usage["cost"]),
            ..Cost::default()
        };
    }
    let n = |v: &Value| v.as_f64().filter(|n| *n >= 0.0 && *n < 1e9);
    let (came, went) = (&usage["input_tokens_details"], n(&usage["output_tokens"]));
    let usd = OPENAI
        .iter()
        .any(|m| m.0 == model)
        .then_some(())
        .and(went)
        .map(|out| {
            let words = n(&came["text_tokens"]).unwrap_or(0.0);
            let pictures = n(&came["image_tokens"]).unwrap_or(0.0);
            (words * PRICE[0] + pictures * PRICE[1] + out * PRICE[2]) / 1e6
        });
    Cost {
        usd,
        credits: None,
        about: usd.is_some(),
    }
}

/// An amount of a service that can be right.
pub(crate) fn amount(v: &Value) -> Option<f64> {
    v.as_f64()
        .filter(|n| n.is_finite() && (0.0..100_000.0).contains(n))
}
