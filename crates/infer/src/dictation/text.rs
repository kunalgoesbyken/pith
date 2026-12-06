const SQUARE: (char, char) = ('[', ']');
const ROUND: (char, char) = ('(', ')');
const STARS: (char, char) = ('*', '*');
const MUSIC_NOTES: [char; 2] = ['\u{266A}', '\u{266B}'];

fn closing(characters: &[char], start: usize, (open, close): (char, char)) -> Option<usize> {
    if open == close {
        return characters[start + 1..]
            .iter()
            .position(|character| *character == close)
            .map(|offset| start + 1 + offset);
    }
    let mut depth = 0usize;
    for (offset, character) in characters[start..].iter().enumerate() {
        if *character == open {
            depth += 1;
        } else if *character == close {
            depth -= 1;
            if depth == 0 {
                return Some(start + offset);
            }
        }
    }
    None
}

fn without_groups(text: &str, pair: (char, char)) -> String {
    let characters: Vec<char> = text.chars().collect();
    let mut kept = String::with_capacity(text.len());
    let mut index = 0;
    while index < characters.len() {
        let character = characters[index];
        match (character == pair.0)
            .then(|| closing(&characters, index, pair))
            .flatten()
        {
            Some(end) => index = end + 1,
            None => {
                kept.push(character);
                index += 1;
            }
        }
    }
    kept
}

fn squeezed(text: &str) -> String {
    text.split_whitespace().collect::<Vec<_>>().join(" ")
}

pub fn spoken(raw: &str) -> String {
    let marked_out = without_groups(&without_groups(raw, SQUARE), STARS);
    let plain: String = marked_out
        .chars()
        .filter(|character| !MUSIC_NOTES.contains(character))
        .collect();
    let plain = squeezed(&plain);
    let unbracketed = squeezed(&without_groups(&plain, ROUND));
    if unbracketed.is_empty() {
        return String::new();
    }
    plain
}
