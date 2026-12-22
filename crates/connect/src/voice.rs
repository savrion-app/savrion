//! Reads a text aloud with ElevenLabs: https://elevenlabs.io/docs/api-reference/text-to-speech/convert, read on 21 December
//! 2026.

use crate::bytes::{MOST, look};
use crate::{Cost, Kind, Line, Trouble, plain, refusal};
use serde_json::{Value, json};
use std::time::Duration;

/// Their own standard, and what it takes in one go.
const MODEL: &str = "eleven_multilingual_v2";
pub const LONGEST: usize = 10_000;
const PATIENCE: Duration = Duration::from_secs(300);
/// Pages of a hundred voices.
const PAGES: usize = 5;

#[derive(Debug, Clone, PartialEq)]
pub struct Voice {
    pub id: String,
    pub name: String,
    /// A few words, such as "female, British, narration".
    pub about: String,
}

#[derive(Debug)]
pub struct Spoken {
    pub bytes: Vec<u8>,
    pub kind: Kind,
    pub cost: Cost,
}

fn is_voice(id: &str) -> bool {
    (1..=64).contains(&id.len()) && id.bytes().all(|b| b.is_ascii_alphanumeric())
}

/// The voices the user has there, by name.
pub async fn voices(line: &Line) -> Result<Vec<Voice>, Trouble> {
    let (mut all, mut next) = (vec![], String::new());
    for _ in 0..PAGES {
        let path = format!("/v2/voices?page_size=100&include_total_count=false{next}");
        let v = line.json(line.ask(&path), 16 << 20).await?;
        let page = v["voices"]
            .as_array()
            .ok_or(Trouble::Odd("a list of voices"))?;
        all.extend(page.iter().filter_map(|v| {
            let id = v["voice_id"].as_str().filter(|i| is_voice(i))?;
            let label = |k: &str| {
                v["labels"][k]
                    .as_str()
                    .map(|t| plain(t, &line.key).replace('_', " "))
            };
            let about: Vec<String> = ["gender", "accent", "use_case"]
                .iter()
                .filter_map(|k| label(k))
                .collect();
            Some(Voice {
                id: id.into(),
                name: plain(v["name"].as_str()?, &line.key),
                about: about.join(", "),
            })
        }));
        let token = v["next_page_token"].as_str().unwrap_or_default();
        let safe = token
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b"-_.~=".contains(&b));
        if v["has_more"] != Value::Bool(true) || token.is_empty() || !safe || token.len() > 500 {
            break;
        }
        next = format!("&next_page_token={token}");
    }
    all.sort_by_key(|v| v.name.to_lowercase());
    Ok(all)
}

pub async fn speak(line: &Line, text: &str, voice: &str) -> Result<Spoken, Trouble> {
    if !is_voice(voice) {
        return Err(Trouble::Here(
            "Choose a voice in Settings, Connections first.".into(),
        ));
    }
    let long = text.chars().count();
    if long > LONGEST {
        let text = format!(
            "ElevenLabs reads at most 10,000 characters at once, and this has {long}. Split it up."
        );
        return Err(Trouble::Here(text));
    }
    let path = format!("/v1/text-to-speech/{voice}?output_format=mp3_44100_128");
    let mut ask = line.ask(&path);
    ask.accept = "audio/mpeg";
    ask.body = Some(
        json!({ "text": text, "model_id": MODEL })
            .to_string()
            .into_bytes(),
    );
    ask.patience = Some(PATIENCE);
    let answer = crate::web::open(ask).await?;
    let status = answer.status;
    let credits = answer
        .header("character-cost")
        .and_then(|v| v.parse::<f64>().ok());
    let credits = credits.filter(|n| n.is_finite() && (0.0..1e9).contains(n));
    let bytes = answer.all(MOST).await?;
    if status != 200 {
        return Err(refusal(line, status, &bytes));
    }
    let kind = look(&bytes)
        .filter(|k| *k == Kind::Mp3)
        .ok_or(Trouble::Odd("sound"))?;
    Ok(Spoken {
        bytes,
        kind,
        cost: Cost {
            credits,
            ..Cost::default()
        },
    })
}
