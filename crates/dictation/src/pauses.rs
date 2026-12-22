//! Where the sound can be cut. Each part is written down while you go on speaking, so that after Stop only the last one is
//! left, and long speech doesn't fill the memory. A cut in the middle of a word costs that word, so it's made in a pause.

use crate::wire::RATE;

/// One step: 20 ms.
const STEP: usize = RATE / 50;
const SECOND: usize = 50;
/// Short parts are written down worse: the model has less to go by.
const SHORTEST: usize = 8 * SECOND;
/// Both models take 30 seconds in one go.
const LONGEST: usize = 28 * SECOND;
/// This long without a voice is a pause.
const PAUSE: usize = SECOND / 2;
/// Quieter than this is silence in any room.
const SILENCE: f32 = 0.002;
/// A voice is at least this loud. The browser already turns up a quiet microphone.
const VOICE: f32 = 0.006;

fn loudness(sound: &[f32]) -> Vec<f32> {
    let of = |s: &[f32]| (s.iter().map(|x| x * x).sum::<f32>() / s.len() as f32).sqrt();
    sound.chunks_exact(STEP).map(of).collect()
}

/// How many samples the next part has. None: go on listening.
pub fn next(sound: &[f32]) -> Option<usize> {
    if sound.len() < (SHORTEST + PAUSE) * STEP {
        return None;
    }
    let loud = loudness(sound);
    // A fan or a street makes every pause louder, so "quiet" depends on how loud the rest is.
    let mut sorted = loud.clone();
    sorted.sort_by(f32::total_cmp);
    let quiet = (sorted[sorted.len() * 9 / 10] * 0.15).max(SILENCE);
    let mut since = 0;
    for (i, l) in loud.iter().enumerate() {
        if *l > quiet {
            since = i + 1;
        } else if i + 1 - since >= PAUSE && i + 1 - PAUSE / 2 >= SHORTEST {
            return Some((i + 1 - PAUSE / 2) * STEP);
        }
    }
    if loud.len() < LONGEST {
        return None;
    }
    // Nobody pauses this long. The quietest fifth of a second in the second half is most likely between two words.
    let width = SECOND / 5;
    let sum = |at: usize| loud[at..at + width].iter().sum::<f32>();
    (LONGEST / 2..LONGEST - width)
        .min_by(|a, b| sum(*a).total_cmp(&sum(*b)))
        .map(|at| (at + width / 2) * STEP)
}

/// Whether somebody spoke. A model that gets silence makes up words.
pub fn speaks(sound: &[f32]) -> bool {
    loudness(sound).iter().filter(|l| **l > VOICE).count() >= SECOND / 10
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A tone as loud as `level`, or a little noise of a room.
    fn sound(parts: &[(f32, f32)]) -> Vec<f32> {
        let mut all = vec![];
        for (seconds, level) in parts {
            let n = (seconds * RATE as f32) as usize;
            all.extend((0..n).map(|i| level * (i as f32 * 0.2).sin()));
        }
        all
    }
    fn seconds(n: Option<usize>) -> Option<f32> {
        n.map(|n| n as f32 / RATE as f32)
    }

    #[test]
    fn it_waits_for_enough_speech_and_then_for_a_pause() {
        assert_eq!(next(&sound(&[(3., 0.2), (1., 0.)])), None);
        assert_eq!(next(&sound(&[(12., 0.2)])), None);
        let at = seconds(next(&sound(&[(9., 0.2), (0.8, 0.), (1., 0.2)]))).unwrap();
        assert!((9.0..9.8).contains(&at), "{at}");
    }

    #[test]
    fn a_noisy_room_has_pauses_too() {
        let at = seconds(next(&sound(&[(10., 0.2), (0.7, 0.02), (1., 0.2)]))).unwrap();
        assert!((10.0..10.7).contains(&at), "{at}");
    }

    #[test]
    fn without_a_pause_it_cuts_at_the_quietest_place() {
        let at = seconds(next(&sound(&[(20., 0.2), (0.2, 0.08), (9., 0.2)]))).unwrap();
        assert!((19.9..20.3).contains(&at), "{at}");
    }

    #[test]
    fn silence_is_not_speech() {
        assert!(!speaks(&sound(&[(5., 0.001)])));
        assert!(!speaks(&[]));
        // A click of the mouse.
        assert!(!speaks(&sound(&[(2., 0.), (0.04, 0.5), (2., 0.)])));
        assert!(speaks(&sound(&[(1., 0.), (0.5, 0.05), (1., 0.)])));
    }
}
