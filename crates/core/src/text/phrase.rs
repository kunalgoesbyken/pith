use unicode_segmentation::UnicodeSegmentation;

use super::suffix::{TERMINAL, is_closer};
use super::{SPACED_SENTENCE_ENDS, ends_with_initialism, is_name_prefix, is_title, is_word_like};
use crate::style::spaces_words;

fn clause_mark(segment: &str) -> Option<char> {
    segment
        .chars()
        .next()
        .filter(|c| TERMINAL.contains(*c) || SPACED_SENTENCE_ENDS.contains(c))
}

fn is_number(word: &str) -> bool {
    word.chars().all(char::is_numeric)
}

fn is_initial(word: &str) -> bool {
    word.chars().count() == 1 && word.chars().all(char::is_uppercase)
}

fn period_continues(rest: &str, last_word: &str) -> bool {
    match rest.trim_start().chars().next() {
        None => false,
        Some(next) if next.is_lowercase() => true,
        Some(next) if next.is_numeric() => is_number(last_word),
        Some(next) => {
            next.is_uppercase()
                && (is_title(last_word) || is_name_prefix(last_word) || is_initial(last_word))
        }
    }
}

fn closers_end(text: &str, from: usize) -> usize {
    text[from..]
        .grapheme_indices(true)
        .find(|(_, grapheme)| !grapheme.chars().next().is_some_and(is_closer))
        .map_or(text.len(), |(offset, _)| from + offset)
}

fn is_unspaced(text: &str) -> bool {
    !spaces_words(text)
}

fn closes_clause(rest: &str, last_word: &str, mark: char) -> bool {
    match rest.chars().next() {
        None => true,
        Some(next) if next.is_whitespace() => true,
        Some(_) if mark.is_ascii() => false,
        Some(next) => is_unspaced(last_word) || is_unspaced(next.encode_utf8(&mut [0; 4])),
    }
}

pub fn next_phrase(suggestion: &str) -> &str {
    let mut last_word = "";
    for (start, segment) in suggestion.split_word_bound_indices() {
        if is_word_like(segment) {
            last_word = segment;
            continue;
        }
        let Some(mark) = clause_mark(segment).filter(|_| !last_word.is_empty()) else {
            continue;
        };
        let mark_end = start + segment.len();
        if segment == "." && ends_with_initialism(&suggestion[..mark_end]) {
            continue;
        }
        let end = closers_end(suggestion, mark_end);
        let rest = &suggestion[end..];
        let lone_period = segment == "." && !suggestion[mark_end..end].contains('.');
        if lone_period && period_continues(rest, last_word) {
            continue;
        }
        if closes_clause(rest, last_word, mark) {
            return &suggestion[..end];
        }
    }
    suggestion
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::next_word;

    #[test]
    fn phrase_boundary_matrix() {
        let cases = [
            (" contract, please send", " contract,"),
            (" by Friday; then ok", " by Friday;"),
            (" note: the plan", " note:"),
            (" is it ready? yes", " is it ready?"),
            (" great! thanks", " great!"),
            (" done. next", " done. next"),
            (" costs 3.5 dollars, ok", " costs 3.5 dollars,"),
            (" 1,250 units, ok", " 1,250 units,"),
            (
                " see https://example.com/docs, then",
                " see https://example.com/docs,",
            ),
            (
                " visit www.example.com now, ok",
                " visit www.example.com now,",
            ),
            (" at 9:30 sharp, ok", " at 9:30 sharp,"),
            (" use e.g. the form, ok", " use e.g. the form,"),
            (" the U.S. office, ok", " the U.S. office,"),
            (" at 9 a.m. sharp, ok", " at 9 a.m. sharp,"),
            (" or e.g., this", " or e.g.,"),
            (" he said \"stop,\" then left", " he said \"stop,\""),
            (" (yes), and so", " (yes),"),
            (" great \u{1F44D}, thanks", " great \u{1F44D},"),
            (
                " family \u{1F468}\u{200D}\u{1F469}\u{200D}\u{1F467}, ok",
                " family \u{1F468}\u{200D}\u{1F469}\u{200D}\u{1F467},",
            ),
            (" thanks! \u{1F60A} see you", " thanks!"),
            (" wait... really? ok", " wait..."),
            (
                "\u{597D}\u{3002}\u{201D}\u{0301}\u{6211}",
                "\u{597D}\u{3002}\u{201D}\u{0301}",
            ),
            (" well\u{2026} I think so", " well\u{2026}"),
            (" am 3. Mai, ok", " am 3."),
            (" see you at 5. Thanks, bye", " see you at 5."),
            (" took 5 ms. Then we left", " took 5 ms."),
            (" 1. buy milk, 2. eggs", " 1. buy milk,"),
            (" and then 3.5. ok", " and then 3.5. ok"),
            (
                " \u{7F16}\u{8F91}.gitignore \u{6587}\u{4EF6}\u{FF0C}\u{7136}\u{540E}",
                " \u{7F16}\u{8F91}.gitignore \u{6587}\u{4EF6}\u{FF0C}",
            ),
            (
                "\u{4F60}\u{597D},\u{6211}\u{4EEC}\u{FF0C}\u{4E16}",
                "\u{4F60}\u{597D},\u{6211}\u{4EEC}\u{FF0C}",
            ),
            (" well-known fact, ok", " well-known fact,"),
            (" a,b c, d", " a,b c,"),
            (
                "\u{4F60}\u{597D}\u{FF0C}\u{6211}\u{4EEC}\u{90FD}\u{5728}",
                "\u{4F60}\u{597D}\u{FF0C}",
            ),
            (
                " \u{4F60}\u{597D}\u{3002}\u{6211}\u{4EEC}",
                " \u{4F60}\u{597D}\u{3002}",
            ),
            (
                "\u{304A}\u{75B2}\u{308C}\u{69D8}\u{3067}\u{3059}\u{3002}\u{3088}\u{308D}\u{3057}\u{304F}",
                "\u{304A}\u{75B2}\u{308C}\u{69D8}\u{3067}\u{3059}\u{3002}",
            ),
            ("2024\u{FF0C}\u{6211}\u{4EEC}", "2024\u{FF0C}"),
            (
                " \u{928}\u{92E}\u{938}\u{94D}\u{924}\u{947} \u{926}\u{94B}\u{938}\u{94D}\u{924}\u{964} \u{915}\u{932}",
                " \u{928}\u{92E}\u{938}\u{94D}\u{924}\u{947} \u{926}\u{94B}\u{938}\u{94D}\u{924}\u{964}",
            ),
            (", and then", ", and then"),
            (" one two three", " one two three"),
            (" ends here.", " ends here."),
            ("", ""),
            ("   ", "   "),
            ("...", "..."),
        ];
        for (input, expected) in cases {
            assert_eq!(next_phrase(input), expected, "{input:?}");
        }
    }

    #[test]
    fn a_phrase_holds_a_whole_word_and_never_splits_one() {
        let texts = [
            " contract, please send it by Friday; thanks.",
            " costs 3.5 dollars, e.g. www.example.com/docs, ok",
            "\u{4F60}\u{597D}\u{FF0C}\u{6211}\u{4EEC}\u{FF0C}\u{4E16}\u{754C}",
            " don't stop believing, it's 12/05/2026 at 9:30 a.m. sharp",
        ];
        for text in texts {
            let phrase = next_phrase(text);
            assert!(text.starts_with(phrase), "{text:?}");
            assert!(phrase.len() >= next_word(text).len(), "{text:?}");
            assert!(text.is_char_boundary(phrase.len()), "{text:?}");
            let mut rest = text;
            while !rest.is_empty() {
                let taken = next_phrase(rest);
                assert!(!taken.is_empty(), "{text:?}");
                rest = &rest[taken.len()..];
            }
        }
    }
}
