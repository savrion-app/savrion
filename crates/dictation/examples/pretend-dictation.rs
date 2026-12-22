//! `savrion-dictation` without the recogniser, for the tests of the real window (`ui/test/e2e/speak.mjs`): with `--fake` it hears
//! the sound and says how long it was. Without `--fake` it says that there is no model.

fn main() {
    dictation::run();
}
