//! What turns the text typed in a list of words into one of its words.

/// What adds the word typed in a list, for [`split_keys`](crate::Form::split_keys). Pasted text
/// is split at the same places.
///
/// Inside brackets it belongs to the word: with a comma, `lock("report", 120)` is one.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub enum SplitKey {
    /// Enter adds a word whatever the keys are. Alone it is the only one:
    /// `.split_keys([SplitKey::Enter])`.
    Enter,
    Comma,
    Space,
    /// In an empty box it moves on to the next field, as anywhere.
    Tab,
    /// Any other character: `SplitKey::Char(';')`.
    Char(char),
    /// Several characters in a row, for words that may hold any one of them:
    /// `SplitKey::Text(";;")`.
    Text(&'static str),
}

impl SplitKey {
    /// The texts the script splits at. Enter isn't one of them: it always adds.
    pub(super) fn separators(keys: &[Self]) -> Vec<String> {
        keys.iter()
            .filter_map(|key| match key {
                Self::Enter => None,
                Self::Comma => Some(",".to_owned()),
                Self::Space => Some(" ".to_owned()),
                Self::Tab => Some("\t".to_owned()),
                Self::Char(character) => Some(character.to_string()),
                Self::Text(text) => Some((*text).to_owned()),
            })
            .filter(|separator| !separator.is_empty())
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::SplitKey;

    #[test]
    fn enter_alone_splits_at_nothing() {
        assert!(SplitKey::separators(&[SplitKey::Enter]).is_empty());
        assert_eq!(
            SplitKey::separators(&[SplitKey::Tab, SplitKey::Char(';'), SplitKey::Text(";;")]),
            ["\t", ";", ";;"]
        );
    }
}
