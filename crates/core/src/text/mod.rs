pub(crate) mod phrase;
pub(crate) mod shorthand;
pub(crate) mod suffix;
pub(crate) mod typo;

use unicode_segmentation::UnicodeSegmentation;

pub use phrase::next_phrase;

pub(crate) fn is_word_like(segment: &str) -> bool {
    segment.chars().any(char::is_alphanumeric)
}

pub(crate) const NAME_JOINERS: [char; 3] = ['\'', '-', '\u{2019}'];
pub const LINE_BREAKS: [char; 7] = [
    '\n', '\r', '\u{0B}', '\u{0C}', '\u{85}', '\u{2028}', '\u{2029}',
];

pub(crate) fn is_inline_space(c: char) -> bool {
    c.is_whitespace() && !LINE_BREAKS.contains(&c)
}

const CLOSED_SENTENCE_ENDS: [char; 3] = ['。', '！', '？'];
const SPACED_SENTENCE_ENDS: [char; 7] = ['.', '!', '?', '।', '॥', '؟', '…'];
const TITLES: [&str; 4] = ["dr", "mr", "mrs", "prof"];
const NAME_PREFIXES: [&str; 3] = ["Ms", "St", "Mt"];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SentenceEnd {
    Closed,
    NeedsSpace,
}

fn is_initialism(word: &str) -> bool {
    let letters: Vec<&str> = word.trim_end_matches('.').split('.').collect();
    letters.len() > 1
        && letters
            .iter()
            .all(|part| part.chars().count() == 1 && part.chars().all(char::is_alphabetic))
}

fn ends_with_initialism(text: &str) -> bool {
    let last = text.rsplit(char::is_whitespace).next().unwrap_or_default();
    last.ends_with('.') && is_initialism(last.trim_start_matches(|c: char| !c.is_alphanumeric()))
}

pub(crate) fn is_title(word: &str) -> bool {
    TITLES.contains(&word.to_lowercase().as_str())
}

pub(crate) fn is_name_prefix(word: &str) -> bool {
    NAME_PREFIXES.contains(&word)
}

fn ends_with_title(text: &str) -> bool {
    let last = text.rsplit(char::is_whitespace).next().unwrap_or_default();
    last.strip_suffix('.')
        .is_some_and(|word| is_title(word.trim_start_matches(|c: char| !c.is_alphanumeric())))
}

pub fn sentence_end(text: &str) -> Option<SentenceEnd> {
    let trimmed = text.trim_end();
    if !trimmed.chars().any(char::is_alphanumeric)
        || ends_with_initialism(trimmed)
        || ends_with_title(trimmed)
    {
        return None;
    }
    if trimmed.ends_with(CLOSED_SENTENCE_ENDS) {
        Some(SentenceEnd::Closed)
    } else if trimmed.ends_with(SPACED_SENTENCE_ENDS) {
        Some(SentenceEnd::NeedsSpace)
    } else {
        None
    }
}

pub(crate) fn is_finished(before: &str) -> bool {
    before.ends_with(LINE_BREAKS)
        || match sentence_end(before) {
            Some(SentenceEnd::Closed) => true,
            Some(SentenceEnd::NeedsSpace) => before.ends_with(char::is_whitespace),
            None => false,
        }
}

pub(crate) fn open_sentence(before: &str) -> &str {
    if is_finished(before) {
        return "";
    }
    before.unicode_sentences().last().unwrap_or_default()
}

pub fn one_line(raw: &str) -> String {
    let mut lines = raw.split(LINE_BREAKS);
    let first = lines.next().unwrap_or_default().trim_end();
    std::iter::once(first)
        .chain(lines.map(str::trim))
        .filter(|line| !line.is_empty())
        .collect::<Vec<_>>()
        .join(" ")
}

pub fn whole_sentences(text: &str) -> &str {
    let end = text
        .split_sentence_bound_indices()
        .map(|(start, sentence)| start + sentence.len())
        .filter(|end| sentence_end(&text[..*end]).is_some())
        .last();
    end.map_or(text, |end| text[..end].trim_end())
}

pub fn tail_chars(text: &str, window: usize) -> &str {
    let total = text.graphemes(true).count();
    if window == 0 || total <= window {
        return text;
    }
    let step = (window / 2).max(1);
    let start = (((total - window) / step + 1) * step).min(total - 1);
    let start_byte = text
        .grapheme_indices(true)
        .nth(start)
        .map_or(text.len(), |(i, _)| i);
    let rest = &text[start_byte..];
    match rest.find(char::is_whitespace) {
        Some(offset) if offset < rest.len() / 2 => trim_start_graphemes(&rest[offset..]),
        _ => rest,
    }
}

fn trim_start_graphemes(text: &str) -> &str {
    text.grapheme_indices(true)
        .find(|(_, grapheme)| !grapheme.starts_with(char::is_whitespace))
        .map_or("", |(start, _)| &text[start..])
}

pub fn continue_window(previous: &str, current: &str, lookback: usize) -> String {
    let joined = join_window(previous, current, lookback / 2);
    let limit = lookback.saturating_mul(2);
    if joined.len() <= limit || joined.graphemes(true).count() <= limit {
        return joined;
    }
    let cut = joined
        .grapheme_indices(true)
        .nth(lookback)
        .map_or(joined.len(), |(index, _)| index);
    joined[cut..].to_string()
}

fn overlap(previous: &str, current: &str) -> usize {
    let wanted: Vec<char> = current.chars().collect();
    if wanted.is_empty() {
        return 0;
    }
    let mut fallback = vec![0usize; wanted.len()];
    let mut matched = 0;
    for (at, c) in wanted.iter().enumerate().skip(1) {
        while matched > 0 && wanted[matched] != *c {
            matched = fallback[matched - 1];
        }
        if wanted[matched] == *c {
            matched += 1;
        }
        fallback[at] = matched;
    }
    matched = 0;
    for c in previous.chars() {
        if matched == wanted.len() {
            matched = fallback[matched - 1];
        }
        while matched > 0 && wanted[matched] != c {
            matched = fallback[matched - 1];
        }
        if wanted[matched] == c {
            matched += 1;
        }
    }
    matched
}

fn join_window(previous: &str, current: &str, min_overlap: usize) -> String {
    if current.starts_with(previous) {
        return current.to_string();
    }
    let shared = overlap(previous, current);
    if shared == 0 || shared < min_overlap {
        return current.to_string();
    }
    let skip = current
        .char_indices()
        .nth(shared)
        .map_or(current.len(), |(index, _)| index);
    format!("{previous}{}", &current[skip..])
}

pub fn split_partial(before: &str) -> (&str, &str) {
    let mut cut = before.len();
    if let Some((start, segment)) = before.split_word_bound_indices().next_back()
        && is_word_like(segment)
    {
        cut = start;
    }
    let head = &before[..cut];
    let trimmed = head.trim_end_matches(is_inline_space);
    let cut = trimmed.len();
    (&before[..cut], &before[cut..])
}

pub fn next_word(suggestion: &str) -> &str {
    let mut end = 0;
    let mut seen_word = false;
    for (start, segment) in suggestion.split_word_bound_indices() {
        let blank = segment.chars().all(char::is_whitespace);
        if seen_word && (blank || is_word_like(segment)) {
            break;
        }
        if is_word_like(segment) {
            seen_word = true;
        }
        end = start + segment.len();
    }
    &suggestion[..end]
}

pub fn ends_spaced_word(text: &str) -> bool {
    let line = text.rsplit(LINE_BREAKS).next().unwrap_or_default();
    let mut segments = line.split_word_bounds().rev();
    segments.next().is_some_and(is_word_like) && segments.next().is_some_and(is_inline_blank)
}

fn is_inline_blank(segment: &str) -> bool {
    !segment.is_empty() && segment.chars().all(is_inline_space)
}

pub fn exceeds_words(text: &str, max_words: usize) -> bool {
    text.split_word_bounds()
        .filter(|segment| is_word_like(segment))
        .nth(max_words)
        .is_some()
}

pub fn clean_completion(raw: &str, max_words: usize, truncated: bool) -> Option<String> {
    let line = raw.split(LINE_BREAKS).next().unwrap_or_default();
    let mut words = 0;
    let mut end = 0;
    let mut last_word_start = None;
    for (start, segment) in line.split_word_bound_indices() {
        if is_word_like(segment) {
            if words == max_words {
                break;
            }
            words += 1;
            last_word_start = Some(start);
        } else if words == max_words && segment.chars().all(char::is_whitespace) {
            break;
        }
        end = start + segment.len();
    }
    let mut text = &line[..end];
    if truncated
        && words > 1
        && end == line.len()
        && !line.ends_with(char::is_whitespace)
        && let Some(start) = last_word_start
    {
        text = &line[..start];
    }
    let text = text.trim_end();
    is_word_like(text).then(|| text.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn spaced_word_needs_a_space_before_the_last_word() {
        for text in [
            "Please sign the contract",
            "a b",
            "Das ist gut",
            "Meeting начало",
        ] {
            assert!(ends_spaced_word(text), "{text:?}");
        }
        for text in [
            "",
            "contract",
            "Please sign the contract.",
            "Please sign the contract ",
            "well-known",
            "我喜欢苹果",
            "日本語の文章",
            "first line\nsecond",
        ] {
            assert!(!ends_spaced_word(text), "{text:?}");
        }
    }

    #[test]
    fn split_partial_cases() {
        let cases = [
            ("I'll send the contr", "I'll send the", " contr"),
            ("I'll send the ", "I'll send the", " "),
            ("Thanks.", "Thanks.", ""),
            ("", "", ""),
            ("line\n", "line\n", ""),
            ("line\nwor", "line\n", "wor"),
            ("你好世界", "你好世", "界"),
            ("नमस्ते", "", "नमस्ते"),
            ("hola señ", "hola", " señ"),
            ("a  b", "a", "  b"),
            ("emoji 👋", "emoji 👋", ""),
        ];
        for (input, head, partial) in cases {
            assert_eq!(split_partial(input), (head, partial), "{input:?}");
        }
    }

    #[test]
    fn next_word_cases() {
        let cases = [
            (" contract, please", " contract,"),
            ("act by Friday", "act"),
            (" 世界和平", " 世"),
            ("", ""),
            ("   ", "   "),
            (" don't stop", " don't"),
            (" नमस्ते दोस्त", " नमस्ते"),
            ("... ok", "... ok"),
        ];
        for (input, expected) in cases {
            assert_eq!(next_word(input), expected, "{input:?}");
        }
    }

    #[test]
    fn clean_completion_cases() {
        let cases = [
            (
                " the contract by Friday.\nBest",
                6,
                false,
                Some(" the contract by Friday."),
            ),
            (
                " one two three four five six seven",
                6,
                false,
                Some(" one two three four five six"),
            ),
            (" one two thr", 6, true, Some(" one two")),
            (" one", 6, true, Some(" one")),
            ("\nhello", 6, false, None),
            ("  ...", 6, false, None),
            ("", 6, false, None),
            (" 你好世界", 2, false, Some(" 你好")),
            (" one two ", 6, true, Some(" one two")),
            (" one two", 6, true, Some(" one")),
        ];
        for (raw, max, truncated, expected) in cases {
            assert_eq!(
                clean_completion(raw, max, truncated).as_deref(),
                expected,
                "{raw:?}"
            );
        }
    }

    #[test]
    fn one_line_joins_the_lines_of_a_reply() {
        let cases = [
            (
                " Dear Sarah,\n\nThanks for the contract.",
                " Dear Sarah, Thanks for the contract.",
            ),
            (" one\r\ntwo\u{2028} three ", " one two three"),
            ("\n\n  hello", "hello"),
            (" same line", " same line"),
            ("", ""),
            ("\n\n", ""),
        ];
        for (raw, expected) in cases {
            assert_eq!(one_line(raw), expected, "{raw:?}");
        }
    }

    #[test]
    fn whole_sentences_cases() {
        let cases = [
            (" Yes. I will send it. And then we", " Yes. I will send it."),
            (
                " Yes I can send it today and then we",
                " Yes I can send it today and then we",
            ),
            (" Done. ", " Done."),
            (" costs 3.5 dollars. See e.g. the", " costs 3.5 dollars."),
            (
                " \u{597D}\u{7684}\u{3002}\u{6211}\u{4F1A}\u{53D1}",
                " \u{597D}\u{7684}\u{3002}",
            ),
            ("", ""),
        ];
        for (text, expected) in cases {
            assert_eq!(whole_sentences(text), expected, "{text:?}");
        }
    }

    #[test]
    fn exceeds_words_cases() {
        let cases = [
            ("one two three", 3, false),
            ("one two three four", 3, true),
            (" one, two. three", 3, false),
            ("3.5 e.g. www.example.com", 3, false),
            ("你好世界", 3, true),
            ("你好世", 3, false),
            ("", 1, false),
        ];
        for (text, max, expected) in cases {
            assert_eq!(exceeds_words(text, max), expected, "{text:?}");
        }
    }

    #[test]
    fn stopping_at_the_word_limit_never_changes_the_cleaned_text() {
        let raws = [
            " the contract by Friday and then we can sign it together",
            " costs 3.5 dollars, e.g. for www.example.com/docs and more",
            " 你好世界和平与爱，我们都在这里",
            " नमस्ते दोस्त, मैं कल सुबह दस बजे आऊँगा",
            " don't stop believing, it's 12/05/2026 at 9:30 a.m. sharp",
            " und dann können wir den Vertrag unterschreiben, bitte",
        ];
        for raw in raws {
            for max in 1..=6 {
                let boundaries = raw.char_indices().map(|(i, c)| i + c.len_utf8());
                let stop = boundaries
                    .into_iter()
                    .find(|end| exceeds_words(&raw[..*end], max))
                    .unwrap_or(raw.len());
                assert_eq!(
                    clean_completion(&raw[..stop], max, false),
                    clean_completion(raw, max, false),
                    "{raw:?} max {max}"
                );
            }
        }
    }

    #[test]
    fn tail_window_start_moves_rarely() {
        let base = "word ".repeat(100);
        let starts: Vec<usize> = (0..60)
            .map(|n| {
                let text = format!("{base}{}", "y".repeat(n));
                text.len() - tail_chars(&text, 100).len()
            })
            .collect();
        let changes = starts.windows(2).filter(|w| w[0] != w[1]).count();
        assert!(changes <= 2, "{changes}");
    }

    #[test]
    fn sentence_end_cases() {
        assert_eq!(sentence_end(" by Friday."), Some(SentenceEnd::NeedsSpace));
        assert_eq!(sentence_end(" costs 3."), Some(SentenceEnd::NeedsSpace));
        assert_eq!(sentence_end("你好。"), Some(SentenceEnd::Closed));
        assert_eq!(sentence_end(" कल आऊँगा।"), Some(SentenceEnd::NeedsSpace));
        assert_eq!(sentence_end(" ..."), None);
        assert_eq!(sentence_end(" costs 3.5."), Some(SentenceEnd::NeedsSpace));
        assert_eq!(
            sentence_end(" on www.example.com."),
            Some(SentenceEnd::NeedsSpace)
        );
        assert_eq!(sentence_end(" at 9:30 a.m."), None);
        assert_eq!(sentence_end(" in the U.S."), None);
        assert_eq!(sentence_end(" (i.e."), None);
        assert_eq!(sentence_end(" or e.g."), None);
        assert_eq!(sentence_end(" see Plan B."), Some(SentenceEnd::NeedsSpace));
        assert_eq!(sentence_end(" it works."), Some(SentenceEnd::NeedsSpace));
        assert_eq!(sentence_end(" by Friday"), None);
    }

    #[test]
    fn window_continues_when_the_reader_slides_it() {
        let document: String = (0..400).map(|n| format!("w{n} ")).collect();
        let lookback = 200;
        let window = |end: usize| document[end - lookback..end].to_string();
        let mut kept = window(1200);
        for end in 1201..1400 {
            kept = continue_window(&kept, &window(end), lookback);
            assert_eq!(kept, document[1000..end], "{end}");
        }
    }

    #[test]
    fn window_never_joins_unrelated_text() {
        let lookback = 200;
        let first = "alpha ".repeat(60);
        for next in [
            "beta gamma ".repeat(30),
            "alpha ".repeat(10),
            String::new(),
            "alph".into(),
        ] {
            assert_eq!(continue_window(&first, &next, lookback), next);
        }
        assert_eq!(continue_window("", "hello", lookback), "hello");
        assert_eq!(continue_window("abc def", "def", 200), "def");
    }

    #[test]
    fn window_growth_is_bounded_and_keeps_the_tail_phase() {
        let lookback = 1200 * 16;
        let document: String = (0..16000).map(|n| format!("w{n} ")).collect();
        let mut kept = String::new();
        for end in (lookback..document.len()).step_by(97) {
            let next = document[end - lookback..end].to_string();
            kept = continue_window(&kept, &next, lookback);
            assert!(kept.len() <= lookback * 2);
            assert!(kept.ends_with(&next));
            assert_eq!((end - kept.len()) % lookback, 0, "{end}");
        }
    }

    #[test]
    fn tail_never_leaves_a_mark_whose_space_was_trimmed() {
        let text = format!("{}\u{2003}\u{fe0f}{}", "a".repeat(27), "b".repeat(32));
        assert_eq!(tail_chars(&text, 50), "b".repeat(32));
        assert_eq!(tail_chars("hello", 1), "o");
        assert_eq!(tail_chars("cafe\u{301}", 1), "e\u{301}");
    }
}
