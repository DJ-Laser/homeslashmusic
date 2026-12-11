use std::{
    mem,
    ops::{RangeFrom, RangeInclusive},
};

use crate::protocol::ack::{CommandError, ErrorKind};

pub trait ParamsCount {
    fn capacity_estimate(&self) -> usize;
    fn min_count(&self) -> usize;
    fn max_count(&self) -> usize;
}

impl ParamsCount for RangeInclusive<usize> {
    fn capacity_estimate(&self) -> usize {
        *self.end()
    }

    fn min_count(&self) -> usize {
        *self.start()
    }

    fn max_count(&self) -> usize {
        *self.end()
    }
}

impl ParamsCount for RangeFrom<usize> {
    fn capacity_estimate(&self) -> usize {
        self.start
    }

    fn min_count(&self) -> usize {
        self.start
    }

    fn max_count(&self) -> usize {
        usize::MAX
    }
}

pub struct Tokenizer<'a> {
    input: &'a mut str,
}

impl<'a> Tokenizer<'a> {
    pub fn new(input: &'a mut str) -> Self {
        Self { input }
    }

    pub fn command_name(&mut self) -> Result<&'a str, CommandError> {
        let command_name = self.next_word()?;
        let Some(command_name) = command_name else {
            return Err(CommandError {
                kind: ErrorKind::Unknown,
                message: "No command given".into(),
            });
        };

        Ok(command_name)
    }

    pub fn next_param(&mut self) -> Result<Option<&'a str>, CommandError> {
        if let Some('"') = self.peek() {
            self.next_quoted()
        } else {
            self.next_unquoted()
        }
    }

    #[expect(
        clippy::needless_pass_by_value,
        reason = "Borrowing ranges is unnecessary clutter"
    )]
    pub fn params(&mut self, num_args: impl ParamsCount) -> Result<Vec<&'a str>, CommandError> {
        let mut params = Vec::with_capacity(num_args.capacity_estimate());

        while let Some(param) = self.next_param()? {
            if params.len() == num_args.max_count() {
                return Err(CommandError {
                    kind: ErrorKind::Arg,
                    message: "too many arguments".to_owned(),
                });
            }

            params.push(param);
        }

        if params.len() < num_args.min_count() {
            return Err(CommandError {
                kind: ErrorKind::Arg,
                message: "too few arguments".to_owned(),
            });
        }

        Ok(params)
    }

    pub fn fixed_params<const N: usize>(&mut self) -> Result<[&'a str; N], CommandError> {
        let mut params = [""; N];

        for param_slot in &mut params {
            let Some(param) = self.next_param()? else {
                return Err(CommandError {
                    kind: ErrorKind::Arg,
                    message: "too few arguments".to_owned(),
                });
            };

            *param_slot = param;
        }

        if self.next_param()?.is_some() {
            return Err(CommandError {
                kind: ErrorKind::Arg,
                message: "too many arguments".to_owned(),
            });
        }

        Ok(params)
    }

    fn peek(&mut self) -> Option<char> {
        self.input.chars().next()
    }

    fn trim_start(&mut self) {
        let s = mem::take(&mut self.input);
        let trimmed_len = s.trim_ascii_start().len();
        let start = s.len() - trimmed_len;
        self.input = &mut s[start..];
    }

    fn next_word(&mut self) -> Result<Option<&'a str>, CommandError> {
        let Some(c) = self.peek() else {
            return Ok(None);
        };

        if !c.is_ascii_alphabetic() {
            return Err(CommandError {
                kind: ErrorKind::Unknown,
                message: "Letter expected".into(),
            });
        }

        let mut chars = self.input.char_indices().skip(1);
        let split_idx = loop {
            let Some((idx, c)) = chars.next() else {
                break self.input.len();
            };

            if c.is_ascii_whitespace() {
                break idx;
            }

            if !(c.is_ascii_alphanumeric() || c == '_') {
                return Err(CommandError {
                    kind: ErrorKind::Unknown,
                    message: "Invalid word character".into(),
                });
            }
        };

        let s = mem::take(&mut self.input);
        let (word, rest) = s.split_at_mut(split_idx);
        self.input = rest;
        self.trim_start();

        Ok(Some(word))
    }

    fn next_quoted(&mut self) -> Result<Option<&'a str>, CommandError> {
        let Some(c) = self.peek() else {
            return Ok(None);
        };

        if c != '"' {
            return Err(CommandError {
                kind: ErrorKind::Arg,
                message: "'\"' expected".into(),
            });
        }

        let string = {
            // SAFETY: '\\', and '"' are 1-byte ASCII characters.
            // In UTF-8, ASCII characters cannot be part of a multi-byte sequence.
            // Shifting bytes after removing 0x5C preserves valid UTF-8 boundaries.
            let bytes = unsafe { mem::take(&mut self.input).as_bytes_mut() };

            let mut read = 1;
            let mut write = 0;

            let reached_end = loop {
                if read == bytes.len() {
                    break true;
                }

                let byte = bytes[read];

                if byte == b'\\' {
                    // Skip the backslash and escape the next character
                    read += 1;
                    if read == bytes.len() {
                        break true;
                    }
                } else if byte == b'"' {
                    // Consume the closing quote but don't write it
                    read += 1;
                    break false;
                }

                // `write` will always be less than or equal to `read`
                let byte = bytes[read];
                bytes[write] = byte;
                read += 1;
                write += 1;
            };

            #[expect(
                clippy::unwrap_in_result,
                reason = "Because Utf-8 is handled properly, this should never panic"
            )]
            let input = str::from_utf8_mut(bytes).expect("Utf8 is handled properly");

            let (string, rest) = input.split_at_mut(write);
            let (_, rest) = rest.split_at_mut(read - write);

            self.input = rest;

            if reached_end {
                return Err(CommandError {
                    kind: ErrorKind::Arg,
                    message: "Missing closing '\"'".into(),
                });
            }

            if let Some(c) = self.peek()
                && !c.is_ascii_whitespace()
            {
                return Err(CommandError {
                    kind: ErrorKind::Arg,
                    message: "Space expected after closing '\"'".into(),
                });
            }

            string
        };

        self.trim_start();

        Ok(Some(string))
    }

    fn next_unquoted(&mut self) -> Result<Option<&'a str>, CommandError> {
        fn is_valid_unquoted_char(c: char) -> bool {
            c != '"' && c != '\''
        }

        let Some(c) = self.peek() else {
            return Ok(None);
        };

        if c.is_ascii_whitespace() || !is_valid_unquoted_char(c) {
            return Err(CommandError {
                kind: ErrorKind::Arg,
                message: "Invalid unquoted character".into(),
            });
        }

        let mut chars = self.input.char_indices().skip(1);
        let split_idx = loop {
            let Some((idx, c)) = chars.next() else {
                break self.input.len();
            };

            if c.is_ascii_whitespace() {
                break idx;
            }

            if !is_valid_unquoted_char(c) {
                return Err(CommandError {
                    kind: ErrorKind::Arg,
                    message: "Invalid unquoted character".into(),
                });
            }
        };

        let s = std::mem::take(&mut self.input);
        let (unquoted, rest) = s.split_at_mut(split_idx);
        self.input = rest;
        self.trim_start();

        Ok(Some(unquoted))
    }
}
