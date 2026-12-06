use std::collections::HashMap;
use std::path::Path;

use serde::Deserialize;

const FIRST_PRINTABLE: u8 = b'!';
const LAST_PRINTABLE: u8 = b'~';
const FIRST_LATIN: u8 = 0xA1;
const LAST_LATIN: u8 = 0xFF;
const SOFT_HYPHEN: u8 = 0xAD;
const SHIFTED_BASE: u32 = 256;

#[derive(Deserialize)]
struct Model {
    vocab: HashMap<String, u32>,
}

#[derive(Deserialize)]
struct Added {
    id: u32,
    content: String,
}

#[derive(Deserialize)]
struct Document {
    model: Model,
    added_tokens: Vec<Added>,
}

pub struct Vocabulary {
    pieces: Vec<Option<String>>,
    specials: HashMap<String, u32>,
    bytes: HashMap<char, u8>,
}

fn is_plain(byte: u8) -> bool {
    (FIRST_PRINTABLE..=LAST_PRINTABLE).contains(&byte)
        || (FIRST_LATIN..=LAST_LATIN).contains(&byte) && byte != SOFT_HYPHEN
}

fn byte_chars() -> HashMap<char, u8> {
    let mut shifted = 0;
    (0..=u8::MAX)
        .filter_map(|byte| {
            let code = if is_plain(byte) {
                u32::from(byte)
            } else {
                shifted += 1;
                SHIFTED_BASE + shifted - 1
            };
            char::from_u32(code).map(|character| (character, byte))
        })
        .collect()
}

impl Vocabulary {
    pub fn byte_token(&self, byte: u8) -> Result<u32, String> {
        let piece = self
            .bytes
            .iter()
            .find(|(_, value)| **value == byte)
            .map(|(character, _)| character.to_string())
            .ok_or("The speech vocabulary has no byte table.")?;
        self.pieces
            .iter()
            .position(|candidate| candidate.as_deref() == Some(piece.as_str()))
            .map(|id| id as u32)
            .ok_or_else(|| "The speech vocabulary has no blank token.".to_string())
    }

    pub fn load(path: &Path) -> Result<Self, String> {
        let source = std::fs::read(path).map_err(|error| error.to_string())?;
        let document: Document =
            serde_json::from_slice(&source).map_err(|error| error.to_string())?;
        let top = document
            .model
            .vocab
            .values()
            .chain(document.added_tokens.iter().map(|added| &added.id))
            .max()
            .copied()
            .ok_or("The speech vocabulary is empty.")?;
        let mut pieces = vec![None; top as usize + 1];
        for (piece, id) in document.model.vocab {
            pieces[id as usize] = Some(piece);
        }
        let specials: HashMap<String, u32> = document
            .added_tokens
            .into_iter()
            .map(|added| (added.content, added.id))
            .collect();
        for id in specials.values() {
            pieces[*id as usize] = None;
        }
        Ok(Self {
            pieces,
            specials,
            bytes: byte_chars(),
        })
    }

    pub fn special(&self, name: &str) -> Result<u32, String> {
        self.specials
            .get(name)
            .copied()
            .ok_or_else(|| format!("The speech vocabulary has no {name}."))
    }

    pub fn decode(&self, ids: &[u32]) -> String {
        let bytes: Vec<u8> = ids
            .iter()
            .filter_map(|id| self.pieces.get(*id as usize)?.as_deref())
            .flat_map(str::chars)
            .filter_map(|character| self.bytes.get(&character).copied())
            .collect();
        String::from_utf8_lossy(&bytes).into_owned()
    }
}
