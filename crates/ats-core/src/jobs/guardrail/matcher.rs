//! The word-token matcher of the legal guardrail (ADR 0005 §4): no regular expressions, no new
//! dependency.
//!
//! 1. **Normalize** each input character: decompose it (NFD), lowercase it, and drop every
//!    combining mark. Each output character remembers the input character it came from, so a
//!    match maps back to the original text.
//! 2. **Tokenize** into words: maximal runs of alphanumeric output characters. Everything else
//!    separates words.
//! 3. A **phrase** is normalized and tokenized the same way. It matches a run of consecutive
//!    words equal to its words, so matching is whole-word, case-insensitive, accent-insensitive,
//!    and blind to the spaces, hyphens and punctuation between words.
//! 4. The phrase token `{number}` matches any word made only of ASCII decimal digits.

use unicode_normalization::char::{decompose_canonical, is_combining_mark};

/// The version of the matching rules above. Raise it whenever they change: it is part of
/// `rules_version` (ADR 0005 §4).
pub const MATCHER_VERSION: u32 = 1;

/// The placeholder a phrase uses for any whole number.
pub const NUMBER_PLACEHOLDER: &str = "{number}";

/// One word of a checked text, with where it is in the original.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Word {
    /// The normalized word: lowercase, without combining marks.
    pub text: String,
    /// UTF-16 offset of the first input character of the word.
    pub start_utf16: usize,
    /// UTF-16 offset just past the last input character of the word, including any combining
    /// marks that follow it.
    pub end_utf16: usize,
    /// The same range in bytes of the original UTF-8 text.
    pub start_byte: usize,
    pub end_byte: usize,
}

/// One token of a phrase.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum PhraseToken {
    /// A normalized word, compared for equality.
    Word(String),
    /// `{number}`: any word made only of ASCII decimal digits.
    Number,
}

impl PhraseToken {
    fn matches(&self, word: &str) -> bool {
        match self {
            Self::Word(expected) => expected == word,
            Self::Number => !word.is_empty() && word.bytes().all(|b| b.is_ascii_digit()),
        }
    }
}

/// Appends the normalized form of `c` to `out`: its canonical decomposition, lowercased, without
/// combining marks. A combining mark alone produces nothing.
fn normalize_char(c: char, out: &mut Vec<char>) {
    decompose_canonical(c, |d| {
        for lower in d.to_lowercase() {
            if !is_combining_mark(lower) {
                out.push(lower);
            }
        }
    });
}

/// The words of `text`, in order (steps 1 and 2).
pub fn words(text: &str) -> Vec<Word> {
    let mut words: Vec<Word> = Vec::new();
    // The word being built, if the last output character was alphanumeric.
    let mut current: Option<Word> = None;
    let mut utf16 = 0;
    let mut normalized = Vec::with_capacity(4);
    for (byte, c) in text.char_indices() {
        let start_utf16 = utf16;
        utf16 += c.len_utf16();
        let end_byte = byte + c.len_utf8();
        normalized.clear();
        normalize_char(c, &mut normalized);
        if normalized.is_empty() {
            // A combining mark (or another character that normalizes to nothing) belongs to the
            // word before it, and does not split it.
            if let Some(word) = current.as_mut() {
                word.end_utf16 = utf16;
                word.end_byte = end_byte;
            }
            continue;
        }
        for &n in &normalized {
            if n.is_alphanumeric() {
                let word = current.get_or_insert_with(|| Word {
                    text: String::new(),
                    start_utf16,
                    end_utf16: utf16,
                    start_byte: byte,
                    end_byte,
                });
                word.text.push(n);
                word.end_utf16 = utf16;
                word.end_byte = end_byte;
            } else if let Some(word) = current.take() {
                words.push(word);
            }
        }
    }
    words.extend(current);
    words
}

/// The tokens of a phrase (step 3): its words, normalized like a checked text, with
/// `{number}` as [`PhraseToken::Number`]. Empty when the phrase has no word.
pub fn phrase_tokens(phrase: &str) -> Vec<PhraseToken> {
    let mut tokens = Vec::new();
    for (index, part) in phrase.split(NUMBER_PLACEHOLDER).enumerate() {
        if index > 0 {
            tokens.push(PhraseToken::Number);
        }
        tokens.extend(words(part).into_iter().map(|w| PhraseToken::Word(w.text)));
    }
    tokens
}

/// Whether `tokens` match the words of `words` starting at `at`.
pub fn matches_at(tokens: &[PhraseToken], words: &[Word], at: usize) -> bool {
    words.get(at..at + tokens.len()).is_some_and(|run| {
        tokens
            .iter()
            .zip(run)
            .all(|(token, word)| token.matches(&word.text))
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn texts(text: &str) -> Vec<String> {
        words(text).into_iter().map(|w| w.text).collect()
    }

    fn find(phrase: &str, text: &str) -> Vec<(usize, usize)> {
        let tokens = phrase_tokens(phrase);
        let words = words(text);
        (0..words.len())
            .filter(|&at| matches_at(&tokens, &words, at))
            .map(|at| {
                (
                    words[at].start_utf16,
                    words[at + tokens.len() - 1].end_utf16,
                )
            })
            .collect()
    }

    #[test]
    fn words_are_lowercase_runs_of_letters_and_digits_without_accents() {
        assert_eq!(texts("Men-only, PLEASE!"), ["men", "only", "please"]);
        assert_eq!(
            texts("Idade máxima: 30 anos"),
            ["idade", "maxima", "30", "anos"]
        );
        assert_eq!(texts("  "), Vec::<String>::new());
        assert_eq!(texts("U.S. citizen"), ["u", "s", "citizen"]);
        assert_eq!(texts("ÉXIGIMOS"), ["exigimos"]);
    }

    #[test]
    fn precomposed_and_decomposed_accents_match_the_same_words() {
        let precomposed = "gestação";
        let decomposed = "gestac\u{327}a\u{303}o";
        assert_eq!(texts(precomposed), texts(decomposed));
        assert_eq!(texts(decomposed), ["gestacao"]);
    }

    #[test]
    fn offsets_are_utf16_and_cover_trailing_combining_marks() {
        let text = "a 😀 cafe\u{301} x";
        let words = words(text);
        assert_eq!(words[0].start_utf16, 0);
        // The emoji takes two UTF-16 code units and is not a word.
        assert_eq!(words[1].text, "cafe");
        assert_eq!(words[1].start_utf16, 5);
        assert_eq!(words[1].end_utf16, 10);
        assert_eq!(&text[words[1].start_byte..words[1].end_byte], "cafe\u{301}");
    }

    #[test]
    fn phrases_match_whole_words_only() {
        assert_eq!(find("men only", "Women only"), []);
        assert_eq!(find("men only", "men-only roles"), [(0, 8)]);
        assert_eq!(find("men only", "For MEN, only."), [(4, 13)]);
        assert_eq!(find("young", "youngest"), []);
    }

    #[test]
    fn the_number_placeholder_matches_any_whole_number() {
        assert_eq!(find("under {number}", "applicants under 35"), [(11, 19)]);
        assert_eq!(find("under {number}", "under 1234"), [(0, 10)]);
        assert_eq!(find("under {number}", "under thirty"), []);
        assert_eq!(find("under {number}", "under 3a"), []);
        assert_eq!(
            phrase_tokens("idade máxima de {number} anos"),
            [
                PhraseToken::Word("idade".into()),
                PhraseToken::Word("maxima".into()),
                PhraseToken::Word("de".into()),
                PhraseToken::Number,
                PhraseToken::Word("anos".into()),
            ]
        );
    }

    #[test]
    fn a_phrase_matches_with_and_without_its_accents() {
        assert_eq!(
            find("teste de gravidez", "Exigimos TESTE de gravidez"),
            [(9, 26)]
        );
        assert_eq!(find("idade máxima", "idade maxima"), [(0, 12)]);
        assert_eq!(find("idade maxima", "idade máxima"), [(0, 12)]);
        assert_eq!(find("naïve", "NAIVE"), [(0, 5)]);
    }

    #[test]
    fn a_phrase_without_words_has_no_tokens() {
        assert!(phrase_tokens(" - , ").is_empty());
        assert_eq!(phrase_tokens("{number}"), [PhraseToken::Number]);
    }
}
