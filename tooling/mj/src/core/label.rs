//! A `--label key=value` the recipe adds to the run's span.

use std::fmt;
use std::str::FromStr;

use nom::bytes::complete::take_till;
use nom::character::complete::char;
use nom::sequence::terminated;
use nom::{IResult, Parser};

const MAX_KEY_LEN: usize = 32;
const MAX_VALUE_LEN: usize = 256;

/// A span attribute chosen by the recipe: `mj.label.<key>` = `<value>`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Label {
    key: String,
    value: String,
}

#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum LabelError {
    #[error("label `{0}` is not key=value")]
    NotKeyValue(String),
    #[error("label key `{0}` must be 1-{MAX_KEY_LEN} lowercase letters, digits or `_`")]
    Key(String),
    #[error("label `{0}` value is longer than {MAX_VALUE_LEN} bytes")]
    ValueTooLong(String),
}

impl Label {
    pub fn key(&self) -> &str {
        &self.key
    }

    pub fn value(&self) -> &str {
        &self.value
    }
}

impl FromStr for Label {
    type Err = LabelError;

    fn from_str(text: &str) -> Result<Label, LabelError> {
        let split: IResult<&str, &str> = terminated(take_till(|c| c == '='), char('=')).parse(text);
        let Ok((value, key)) = split else {
            return Err(LabelError::NotKeyValue(text.to_string()));
        };

        let key_is_valid = !key.is_empty()
            && key.len() <= MAX_KEY_LEN
            && key
                .bytes()
                .all(|byte| byte.is_ascii_lowercase() || byte.is_ascii_digit() || byte == b'_');
        if !key_is_valid {
            return Err(LabelError::Key(key.to_string()));
        }
        if value.len() > MAX_VALUE_LEN {
            return Err(LabelError::ValueTooLong(key.to_string()));
        }

        Ok(Label {
            key: key.to_string(),
            value: value.to_string(),
        })
    }
}

impl fmt::Display for Label {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(formatter, "{}={}", self.key, self.value)
    }
}

#[cfg(test)]
mod test;
