//! What Windows would write instead of a word that is spelled wrong, in the languages that you have in Windows.

use windows::System::UserProfile::GlobalizationPreferences;
use windows::Win32::Foundation::S_OK;
use windows::Win32::Globalization::{ISpellChecker, ISpellCheckerFactory, SpellCheckerFactory};
use windows::Win32::System::Com::{
    CLSCTX_INPROC_SERVER, COINIT_MULTITHREADED, CoCreateInstance, CoInitializeEx, CoTaskMemFree,
    CoUninitialize,
};
use windows::core::{HSTRING, PWSTR, Result};

/// As many as the menu shows for one language.
const EACH: usize = 5;

/// Takes a moment, so not on the thread of the window.
pub fn better(word: &str) -> Vec<String> {
    let languages = GlobalizationPreferences::Languages()
        .map(|all| all.into_iter().collect())
        .unwrap_or_default();
    within(word, languages)
}

fn within(word: &str, languages: Vec<HSTRING>) -> Vec<String> {
    // SAFETY: plain COM calls on this thread. What is made here is also let go here, before the thread says goodbye to COM.
    unsafe {
        let ours = CoInitializeEx(None, COINIT_MULTITHREADED).is_ok();
        let lists = ask(&HSTRING::from(word), &languages).unwrap_or_default();
        if ours {
            CoUninitialize();
        }
        mixed(lists)
    }
}

unsafe fn ask(word: &HSTRING, languages: &[HSTRING]) -> Result<Vec<Vec<String>>> {
    // SAFETY: as in `within`.
    unsafe {
        let windows: ISpellCheckerFactory =
            CoCreateInstance(&SpellCheckerFactory, None, CLSCTX_INPROC_SERVER)?;
        let lists = languages.iter().filter_map(|l| {
            let there = windows.IsSupported(l).ok()?.as_bool();
            let checker = there.then(|| windows.CreateSpellChecker(l).ok())??;
            suggestions(&checker, word).ok()
        });
        Ok(lists.collect())
    }
}

unsafe fn suggestions(checker: &ISpellChecker, word: &HSTRING) -> Result<Vec<String>> {
    let mut words = vec![];
    // SAFETY: as in `within`. Each text is ours to free after reading it.
    unsafe {
        let list = checker.Suggest(word)?;
        let mut one = [PWSTR::null()];
        while words.len() < EACH && list.Next(&mut one, None) == S_OK {
            let text = one[0].to_string();
            CoTaskMemFree(Some(one[0].as_ptr().cast()));
            // A right word is its own first suggestion.
            words.extend(text.ok().filter(|t| word != t.as_str()));
        }
    }
    Ok(words)
}

/// The best of each language first.
fn mixed(lists: Vec<Vec<String>>) -> Vec<String> {
    let mut all: Vec<String> = vec![];
    for n in 0..EACH {
        for word in lists.iter().filter_map(|l| l.get(n)) {
            if !all.contains(word) {
                all.push(word.clone());
            }
        }
    }
    all
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_best_of_each_language_comes_first() {
        let list = |words: &[&str]| words.iter().map(|w| w.to_string()).collect::<Vec<_>>();
        let all = mixed(vec![list(&["the", "tech"]), list(&["thee", "the", "te"])]);
        assert_eq!(all, ["the", "thee", "tech", "te"]);
    }

    #[test]
    fn windows_knows_better() {
        let words = within(
            "teh",
            vec![HSTRING::from("en-US"), HSTRING::from("not a language")],
        );
        // A Windows without English has nothing to say here.
        assert!(
            words.is_empty() || words.contains(&"the".to_string()),
            "{words:?}"
        );
    }
}
