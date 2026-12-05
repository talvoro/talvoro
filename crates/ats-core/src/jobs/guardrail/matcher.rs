//! The word-token matcher of the legal guardrail (ADR 0005 §4): no regular expressions, no new
//! dependency.
//!
//! 1. **Normalize** each input character: drop it when it is a default-ignorable code point
//!    (a soft hyphen, a zero-width space or joiner, a variation selector, a tag, ...); otherwise
//!    take its compatibility decomposition (NFKD, which also folds fullwidth and mathematical
//!    letters and digits to their plain forms), lowercase it, and drop every combining mark and
//!    default-ignorable code point. Each output character remembers the input character it came
//!    from, so a match maps back to the original text.
//! 2. **Tokenize** into words: maximal runs of alphanumeric output characters. Everything else
//!    separates words. An input character that normalizes to nothing (a combining mark or a
//!    default-ignorable code point) joins the word it is in instead of splitting it, so
//!    `m<U+00AD>en` is the word `men`.
//! 3. A **phrase** is normalized and tokenized the same way. It matches a run of consecutive
//!    words equal to its words, so matching is whole-word, case-insensitive, accent-insensitive,
//!    and blind to the spaces, hyphens and punctuation between words.
//! 4. The phrase token `{number}` matches any word made only of numeric characters after step 1
//!    ([`char::is_numeric`]: the decimal digits of every script, such as Arabic-Indic digits, and the few other
//!    numerals NFKD leaves as they are).

use unicode_normalization::char::{decompose_compatible, is_combining_mark};

/// The version of the matching rules above. Raise it whenever they change: it is part of
/// `rules_version` (ADR 0005 §4).
///
/// - 1: canonical decomposition; `{number}` matches ASCII digits only.
/// - 2: default-ignorable code points join a word; compatibility decomposition; `{number}`
///   matches the digits of every script.
/// - 3: a phrase that starts with `{number}` is also found for a word of non-ASCII digits.
pub const MATCHER_VERSION: u32 = 3;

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
    /// `{number}`: any word made only of numeric characters.
    Number,
}

impl PhraseToken {
    pub(crate) fn matches(&self, word: &str) -> bool {
        match self {
            Self::Word(expected) => expected == word,
            Self::Number => !word.is_empty() && word.chars().all(char::is_numeric),
        }
    }
}

/// Whether `c` is a default-ignorable code point (Unicode `Default_Ignorable_Code_Point`):
/// a character a renderer shows as nothing, such as a soft hyphen, a zero-width space, a
/// zero-width joiner, a bidirectional control, a variation selector, a filler, or a tag.
pub fn is_default_ignorable(c: char) -> bool {
    matches!(
        c,
        '\u{00AD}'
            | '\u{034F}'
            | '\u{061C}'
            | '\u{115F}'..='\u{1160}'
            | '\u{17B4}'..='\u{17B5}'
            | '\u{180B}'..='\u{180F}'
            | '\u{200B}'..='\u{200F}'
            | '\u{202A}'..='\u{202E}'
            | '\u{2060}'..='\u{206F}'
            | '\u{3164}'
            | '\u{FE00}'..='\u{FE0F}'
            | '\u{FEFF}'
            | '\u{FFA0}'
            | '\u{1BCA0}'..='\u{1BCA3}'
            | '\u{1D173}'..='\u{1D17A}'
            | '\u{E0000}'..='\u{E0FFF}'
    )
}

/// Appends the normalized form of `c` to `out` (step 1): nothing for a default-ignorable code
/// point, otherwise its compatibility decomposition, lowercased, without combining marks and
/// default-ignorable code points. A combining mark alone produces nothing.
fn normalize_char(c: char, out: &mut Vec<char>) {
    if is_default_ignorable(c) {
        return;
    }
    decompose_compatible(c, |d| {
        for lower in d.to_lowercase() {
            if !is_combining_mark(lower) && !is_default_ignorable(lower) {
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
            // A combining mark or a default-ignorable code point belongs to the word it is in,
            // and does not split it.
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
            texts("Crème brûlée: 30 orders"),
            ["creme", "brulee", "30", "orders"]
        );
        assert_eq!(texts("  "), Vec::<String>::new());
        assert_eq!(texts("U.S. citizen"), ["u", "s", "citizen"]);
        assert_eq!(texts("ÉCLAIR"), ["eclair"]);
    }

    #[test]
    fn precomposed_and_decomposed_accents_match_the_same_words() {
        let precomposed = "façade piñata";
        let decomposed = "fac\u{327}ade pin\u{303}ata";
        assert_eq!(texts(precomposed), texts(decomposed));
        assert_eq!(texts(decomposed), ["facade", "pinata"]);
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
            phrase_tokens("naïve café of {number} years"),
            [
                PhraseToken::Word("naive".into()),
                PhraseToken::Word("cafe".into()),
                PhraseToken::Word("of".into()),
                PhraseToken::Number,
                PhraseToken::Word("years".into()),
            ]
        );
    }

    #[test]
    fn a_phrase_matches_with_and_without_its_accents() {
        assert_eq!(find("crème brûlée", "Order a CREME brulee"), [(8, 20)]);
        assert_eq!(find("résumé review", "resume review"), [(0, 13)]);
        assert_eq!(find("resume review", "résumé review"), [(0, 13)]);
        assert_eq!(find("naïve", "NAIVE"), [(0, 5)]);
    }

    /// Every default-ignorable code point named in [`is_default_ignorable`], one per range end.
    const IGNORABLES: [char; 30] = [
        '\u{00AD}',
        '\u{034F}',
        '\u{061C}',
        '\u{115F}',
        '\u{1160}',
        '\u{17B4}',
        '\u{17B5}',
        '\u{180B}',
        '\u{180F}',
        '\u{200B}',
        '\u{200C}',
        '\u{200D}',
        '\u{200F}',
        '\u{202A}',
        '\u{202E}',
        '\u{2060}',
        '\u{206F}',
        '\u{3164}',
        '\u{FE00}',
        '\u{FE0F}',
        '\u{FEFF}',
        '\u{FFA0}',
        '\u{1BCA0}',
        '\u{1BCA3}',
        '\u{1D173}',
        '\u{1D17A}',
        '\u{E0000}',
        '\u{E0001}',
        '\u{E007F}',
        '\u{E0FFF}',
    ];

    #[test]
    fn default_ignorable_code_points_join_the_word_they_are_in() {
        for c in IGNORABLES {
            assert!(is_default_ignorable(c), "{c:?}");
            assert_eq!(texts(&format!("m{c}en only")), ["men", "only"], "{c:?}");
            let end = 8 + 2 * c.len_utf16();
            assert_eq!(
                find("men only", &format!("m{c}en o{c}nly")),
                [(0, end)],
                "{c:?}"
            );
            assert_eq!(texts(&format!("{c}")), Vec::<String>::new(), "{c:?}");
        }
        for c in ['a', ' ', '-', '\u{301}', '\u{2028}', '\u{205F}'] {
            assert!(!is_default_ignorable(c), "{c:?}");
        }
    }

    #[test]
    fn offsets_cover_the_invisible_characters_inside_a_match() {
        // U+00AD is one UTF-16 code unit; U+E0041 (a tag) is two.
        let text = "x m\u{AD}en o\u{E0041}nly y";
        let words = words(text);
        assert_eq!(words[1].text, "men");
        assert_eq!((words[1].start_utf16, words[1].end_utf16), (2, 6));
        assert_eq!(&text[words[1].start_byte..words[1].end_byte], "m\u{AD}en");
        assert_eq!(words[2].text, "only");
        assert_eq!((words[2].start_utf16, words[2].end_utf16), (7, 13));
        assert_eq!(
            &text[words[2].start_byte..words[2].end_byte],
            "o\u{E0041}nly"
        );
        assert_eq!(find("men only", text), [(2, 13)]);
    }

    #[test]
    fn a_space_still_separates_words() {
        for space in [
            " ",
            "\u{A0}",
            "\u{2003}",
            "\u{3000}",
            "\n",
            "\t",
            "\u{200B} ",
        ] {
            assert_eq!(
                texts(&format!("men{space}only")),
                ["men", "only"],
                "{space:?}"
            );
        }
        assert_eq!(find("men only", "menonly"), []);
        assert_eq!(find("men only", "men\u{200B}only"), []);
    }

    #[test]
    fn compatibility_forms_fold_to_their_plain_letters_and_digits() {
        // Fullwidth, mathematical bold, and a ligature.
        assert_eq!(texts("\u{FF2D}\u{FF45}\u{FF4E}"), ["men"]);
        assert_eq!(texts("\u{1D426}\u{1D41E}\u{1D427}"), ["men"]);
        assert_eq!(texts("\u{FB01}ne"), ["fine"]);
        assert_eq!(find("under {number}", "UNDER \u{FF13}\u{FF15}"), [(0, 8)]);
    }

    #[test]
    fn the_number_placeholder_matches_the_digits_of_every_script() {
        // Arabic-Indic, extended Arabic-Indic, Devanagari, and mathematical digits.
        for number in [
            "\u{663}\u{665}",
            "\u{6F3}\u{6F5}",
            "\u{969}\u{96B}",
            "\u{1D7D1}\u{1D7D3}",
        ] {
            assert_eq!(
                find("under {number}", &format!("under {number}")).len(),
                1,
                "{number:?}"
            );
        }
        assert_eq!(find("under {number}", "under \u{663}a"), []);
    }

    #[test]
    fn a_phrase_without_words_has_no_tokens() {
        assert!(phrase_tokens(" - , ").is_empty());
        assert_eq!(phrase_tokens("{number}"), [PhraseToken::Number]);
    }
}
