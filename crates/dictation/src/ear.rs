//! What makes words of sound.

use crate::wire::Why;

pub trait Ear {
    fn write_down(&mut self, sound: &[f32]) -> Result<String, Why>;
}

/// For tests: no model, and it says how long each part was.
pub struct Pretend;
impl Ear for Pretend {
    fn write_down(&mut self, sound: &[f32]) -> Result<String, Why> {
        let seconds = sound.len() as f32 / crate::wire::RATE as f32;
        Ok(format!("Pretend words of {seconds:.0} seconds."))
    }
}

#[cfg(feature = "speech")]
mod real {
    use super::{Ear, Why};
    use std::path::Path;
    use transcribe_cpp::{Error, Model, RunOptions, Session, SessionOptions, TimestampKind};

    pub struct Real {
        session: Session,
        how: RunOptions,
    }

    /// `language`: only for a model that has to be told, such as Whisper. Parakeet hears it by itself.
    pub fn open(model: &Path, language: Option<String>) -> Result<Real, Why> {
        // It would tell about itself on standard error, and nobody reads that.
        transcribe_cpp::disable_logging();
        let options = SessionOptions {
            n_threads: threads(),
            ..Default::default()
        };
        let session = Model::load(model)
            .and_then(|m| m.session_with(&options))
            .map_err(why)?;
        let how = RunOptions {
            language,
            timestamps: TimestampKind::None,
            ..Default::default()
        };
        Ok(Real { session, how })
    }

    /// Half of what the processor can do at once: usually its real cores, and the rest stays free for the window and the agents.
    fn threads() -> i32 {
        let all = std::thread::available_parallelism().map_or(4, |n| n.get());
        (all / 2).clamp(1, 8) as i32
    }

    fn why(e: Error) -> Why {
        match e {
            Error::OutOfMemory(_) => Why::Memory,
            Error::ModelLoad(_) | Error::ModelFileNotFound(_) => Why::Model,
            _ => Why::Broken,
        }
    }

    impl Ear for Real {
        fn write_down(&mut self, sound: &[f32]) -> Result<String, Why> {
            match self.session.run(sound, &self.how) {
                Ok(t) => Ok(t.text),
                // It began to repeat itself, or it had more to say than fits. What it has is still right.
                Err(e @ (Error::OutputTruncated { .. } | Error::OutputRepetition { .. })) => {
                    Ok(e.partial().map(|t| t.text.clone()).unwrap_or_default())
                }
                Err(Error::InputTooShort(_)) => Ok(String::new()),
                Err(e) => Err(why(e)),
            }
        }
    }
}
#[cfg(feature = "speech")]
pub use real::open;
