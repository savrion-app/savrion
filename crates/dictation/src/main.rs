//! Listens to one message and writes it down. The window starts it when you press the microphone, and it ends when the words are
//! there. So its memory is given back each time, and neither the window nor the engine gets heavier or slower by it.
//!
//! `--model <file>`: what to listen with. `--language <code>`: for a model that has to be told. `--fake`: for tests, without a
//! model. The sound comes through standard input and stays in memory. Nothing here writes a file or uses the network.
#![cfg_attr(windows, windows_subsystem = "windows")]

mod ear;
mod pauses;
mod wire;

use ear::Ear;
use std::io::{self, Write};
use std::path::PathBuf;
use std::sync::mpsc::{Receiver, RecvTimeoutError, channel};
use std::time::Duration;
use wire::{Heard, Why};

/// The page sends sound all the time, also silence. Without any it's gone, and nobody waits for the words anymore.
const ALONE: Duration = Duration::from_secs(30);

enum Came {
    Sound(Vec<f32>),
    End,
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let after = |name: &str| {
        let at = args.iter().position(|a| a == name)?;
        args.get(at + 1).cloned()
    };
    let (to, from) = channel();
    std::thread::spawn(move || {
        let mut pipe = io::stdin().lock();
        while let Ok(Some((kind, body))) = wire::read(&mut pipe) {
            let _ = to.send(match kind {
                wire::SOUND => Came::Sound(samples(&body)),
                _ => Came::End,
            });
        }
        // The window cancelled or is gone. Also in the middle of writing down.
        std::process::exit(0);
    });
    let model = after("--model").map(PathBuf::from);
    let ear = open(
        args.iter().any(|a| a == "--fake"),
        model,
        after("--language"),
    );
    let said = ear.and_then(|mut ear| {
        say(&Heard::Ready);
        listen(&from, ear.as_mut(), &mut |h| say(&h))
    });
    if let Err(why) = said {
        say(&Heard::Failed { why });
    }
}

#[cfg(feature = "speech")]
fn open(fake: bool, model: Option<PathBuf>, language: Option<String>) -> Result<Box<dyn Ear>, Why> {
    if fake {
        return Ok(Box::new(ear::Pretend));
    }
    let real = ear::open(&model.ok_or(Why::Model)?, language)?;
    Ok(Box::new(real))
}

#[cfg(not(feature = "speech"))]
fn open(fake: bool, _: Option<PathBuf>, _: Option<String>) -> Result<Box<dyn Ear>, Why> {
    if !fake {
        return Err(Why::Model);
    }
    Ok(Box::new(ear::Pretend))
}

fn say(h: &Heard) {
    let mut out = io::stdout().lock();
    let line = serde_json::to_string(h).unwrap_or_default();
    if writeln!(out, "{line}").and_then(|()| out.flush()).is_err() {
        std::process::exit(0);
    }
}

fn samples(bytes: &[u8]) -> Vec<f32> {
    let one = |b: &[u8]| f32::from(i16::from_le_bytes([b[0], b[1]])) / 32768.;
    bytes.chunks_exact(2).map(one).collect()
}

/// Until the end of the sound. A part that is written down leaves the memory.
fn listen(
    from: &Receiver<Came>,
    ear: &mut dyn Ear,
    tell: &mut dyn FnMut(Heard),
) -> Result<(), Why> {
    let mut sound: Vec<f32> = vec![];
    let mut write = |part: &[f32]| -> Result<(), Why> {
        if pauses::speaks(part) {
            let text = ear.write_down(part)?.trim().to_owned();
            if !text.is_empty() {
                tell(Heard::Words { text });
            }
        }
        Ok(())
    };
    let mut ended = false;
    while !ended {
        let mut came = match from.recv_timeout(ALONE) {
            Ok(c) => Some(c),
            Err(RecvTimeoutError::Timeout | RecvTimeoutError::Disconnected) => return Ok(()),
        };
        // While the last part was written down, more came in.
        while let Some(c) = came {
            match c {
                Came::Sound(s) => sound.extend(s),
                Came::End => ended = true,
            }
            came = from.try_recv().ok();
        }
        while let Some(n) = pauses::next(&sound) {
            write(&sound[..n])?;
            sound.drain(..n);
        }
    }
    write(&sound)?;
    tell(Heard::Done);
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tone(seconds: usize, level: f32) -> Vec<f32> {
        let one = |i: usize| level * (i as f32 * 0.2).sin();
        (0..seconds * wire::RATE).map(one).collect()
    }
    fn heard(parts: Vec<Came>, ear: &mut dyn Ear) -> (Vec<Heard>, Result<(), Why>) {
        let (to, from) = channel();
        parts.into_iter().for_each(|p| to.send(p).unwrap());
        let mut all = vec![];
        let end = listen(&from, ear, &mut |h| all.push(h));
        (all, end)
    }
    fn words(text: &str) -> Heard {
        Heard::Words { text: text.into() }
    }

    #[test]
    fn long_speech_comes_in_parts_and_then_the_rest() {
        let parts = vec![
            Came::Sound(tone(10, 0.2)),
            Came::Sound(tone(1, 0.)),
            Came::Sound(tone(4, 0.2)),
            Came::End,
        ];
        let (all, end) = heard(parts, &mut ear::Pretend);
        assert_eq!(end, Ok(()));
        let expected = [
            words("Pretend words of 10 seconds."),
            words("Pretend words of 5 seconds."),
            Heard::Done,
        ];
        assert_eq!(all, expected);
    }

    #[test]
    fn silence_gives_no_words() {
        let parts = vec![Came::Sound(tone(3, 0.)), Came::End];
        assert_eq!(heard(parts, &mut ear::Pretend), (vec![Heard::Done], Ok(())));
    }

    #[test]
    fn a_problem_ends_it() {
        struct Deaf;
        impl Ear for Deaf {
            fn write_down(&mut self, _: &[f32]) -> Result<String, Why> {
                Err(Why::Memory)
            }
        }
        let parts = vec![Came::Sound(tone(3, 0.2)), Came::End];
        assert_eq!(heard(parts, &mut Deaf), (vec![], Err(Why::Memory)));
    }

    #[test]
    fn two_bytes_are_one_sample() {
        assert_eq!(samples(&[0, 0, 0, 64, 0, 128, 7]), [0., 0.5, -1.]);
    }
}
