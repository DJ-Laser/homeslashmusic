use std::{mem, str::FromStr as _};

use crate::protocol::{
    ack::{CommandError, ErrorKind},
    args::parse_unsigned_int_max,
    filters::{FilterExpr, FilterOp, TagType},
    tokenizer::escape_quoted,
};

const MAX_FILTER_DEPTH: usize = 32;

pub struct FilterParser<'a> {
    input: &'a mut str,
}

impl<'a> FilterParser<'a> {
    pub fn parse(input: &'a mut str) -> Result<FilterExpr, CommandError> {
        let mut this = Self { input };
        let expr = this.parse_expression(0)?;

        if !this.input.is_empty() {
            return Err(CommandError {
                kind: ErrorKind::Arg,
                message: "Unparsed garbage after expression".into(),
            });
        }

        Ok(expr)
    }

    pub fn parse_tag_value(
        tag: &str,
        value: &str,
        op: FilterOp,
    ) -> Result<FilterExpr, CommandError> {
        if tag.is_empty()
            || !tag
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-')
        {
            return Err(CommandError {
                kind: ErrorKind::Arg,
                message: "Unknown filter type".into(),
            });
        }

        Ok(match tag {
            "file" | "filename" => FilterExpr::FileEq(value.to_owned()),
            "base" => FilterExpr::Base(value.to_owned()),
            "modified-since" => FilterExpr::ModifiedSince(value.to_owned()),
            "added-since" => FilterExpr::AddedSince(value.to_owned()),
            "AudioFormat" => match op {
                FilterOp::Eq => FilterExpr::AudioFormat(value.to_owned()),
                FilterOp::Regex => FilterExpr::AudioFormatMask(value.to_owned()),
                _ => {
                    return Err(CommandError {
                        kind: ErrorKind::Arg,
                        message: "'==' or '=~' expected".into(),
                    });
                }
            },
            "prio" => {
                let prio = parse_unsigned_int_max(value, 255)?;
                FilterExpr::PriorityGrEq(prio)
            }

            "any" => FilterExpr::TagPredicate {
                tag: None,
                op,
                value: value.to_owned(),
            },

            tag => {
                let Ok(tag) = TagType::from_str(tag) else {
                    return Err(CommandError {
                        kind: ErrorKind::Arg,
                        message: format!("Unknown filter type: {tag}"),
                    });
                };

                FilterExpr::TagPredicate {
                    tag: Some(tag),
                    op,
                    value: value.to_owned(),
                }
            }
        })
    }

    fn advance(&mut self, count: usize) {
        let split_idx = self
            .input
            .char_indices()
            .nth(count)
            .map_or(self.input.len(), |(idx, _)| idx);

        let s = mem::take(&mut self.input);
        self.input = &mut s[split_idx..];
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

    fn parse_word(&mut self) -> Result<&str, CommandError> {
        fn is_valid_word_char(c: char) -> bool {
            c.is_ascii_alphanumeric() || c == '_' || c == '-'
        }

        let split_idx = self
            .input
            .char_indices()
            .find_map(|(idx, c)| {
                if is_valid_word_char(c) {
                    None
                } else {
                    Some(idx)
                }
            })
            .unwrap_or(self.input.len());

        if split_idx == 0 {
            return Err(CommandError {
                kind: ErrorKind::Arg,
                message: "Word expected".into(),
            });
        }

        let s = std::mem::take(&mut self.input);
        let (word, rest) = s.split_at_mut(split_idx);
        self.input = rest;
        self.trim_start();

        Ok(word)
    }

    fn parse_string(&mut self) -> Result<&str, CommandError> {
        let single = match self.peek() {
            Some('\'') => true,
            Some('"') => false,

            _ => {
                return Err(CommandError {
                    kind: ErrorKind::Arg,
                    message: "Quoted string expected".into(),
                });
            }
        };

        let (string, rest) = escape_quoted(mem::take(&mut self.input), single);
        self.input = rest;
        self.trim_start();

        let Some(string) = string else {
            return Err(CommandError {
                kind: ErrorKind::Arg,
                message: "Closing quote not found".into(),
            });
        };

        Ok(string)
    }

    fn parse_op(&mut self) -> Result<(FilterOp, bool), CommandError> {
        let op_str = self
            .input
            .split(|c: char| c.is_ascii_whitespace() || c == '\'' || c == '"')
            .next()
            .unwrap_or(self.input);

        let (op, inverted) = match op_str {
            "==" | "eq_cs" | "eq_ci" => (FilterOp::Eq, false),
            "!=" | "!eq_cs" | "!eq_ci" => (FilterOp::Eq, true),

            "contains" | "contains_cs" | "contains_ci" => (FilterOp::Contains, false),
            "!contains" | "!contains_cs" | "!contains_ci" => (FilterOp::Contains, true),

            "starts_with" | "starts_with_cs" | "starts_with_ci" => (FilterOp::StartsWith, false),
            "!starts_with" | "!starts_with_cs" | "!starts_with_ci" => (FilterOp::StartsWith, true),

            "=~" => (FilterOp::Regex, false),
            "!~" => (FilterOp::Regex, true),

            _ => {
                return Err(CommandError {
                    kind: ErrorKind::Arg,
                    message: format!("Unknown filter operator: {op_str}"),
                });
            }
        };

        let op_len = op_str.len();

        let s = mem::take(&mut self.input);
        let (_, rest) = s.split_at_mut(op_len);
        self.input = rest;
        self.trim_start();

        Ok((op, inverted))
    }

    fn parse_expression(&mut self, depth: usize) -> Result<FilterExpr, CommandError> {
        let Some('(') = self.peek() else {
            return Err(CommandError {
                kind: ErrorKind::Arg,
                message: "'(' expected".into(),
            });
        };

        if depth >= MAX_FILTER_DEPTH {
            return Err(CommandError {
                kind: ErrorKind::Arg,
                message: "Expression is nested too deeply".into(),
            });
        }

        let depth = depth + 1;

        self.advance(1);
        self.trim_start();

        let filter_type = match self.peek() {
            // AND group
            Some('(') => {
                let first = self.parse_expression(depth)?;
                if let Some(')') = self.peek() {
                    self.advance(1);
                    self.trim_start();
                    return Ok(first);
                }

                let mut filters = vec![first];

                loop {
                    if self.parse_word()? != "AND" {
                        return Err(CommandError {
                            kind: ErrorKind::Arg,
                            message: "'AND' expected".into(),
                        });
                    }

                    filters.push(self.parse_expression(depth)?);

                    if let Some(')') = self.peek() {
                        break;
                    }
                }

                self.advance(1);
                self.trim_start();
                return Ok(FilterExpr::And(filters));
            }

            // ! Inverted group
            Some('!') => {
                self.advance(1);
                self.trim_start();

                let Some('(') = self.peek() else {
                    return Err(CommandError {
                        kind: ErrorKind::Arg,
                        message: "'(' expected".into(),
                    });
                };

                let inner = self.parse_expression(depth)?;

                let Some(')') = self.peek() else {
                    return Err(CommandError {
                        kind: ErrorKind::Arg,
                        message: "')' expected".into(),
                    });
                };

                self.advance(1);
                self.trim_start();

                return Ok(FilterExpr::Not(Box::new(inner)));
            }

            _ => self.parse_word()?,
        };

        let expr = match filter_type {
            "file" | "filename" => {
                let (FilterOp::Eq, false) = self.parse_op()? else {
                    return Err(CommandError {
                        kind: ErrorKind::Arg,
                        message: "Unsupported operator for 'file'".into(),
                    });
                };

                FilterExpr::FileEq(self.parse_string()?.to_owned())
            }

            "base" => FilterExpr::Base(self.parse_string()?.to_owned()),

            "modified-since" => FilterExpr::ModifiedSince(self.parse_string()?.to_owned()),

            "added-since" => FilterExpr::AddedSince(self.parse_string()?.to_owned()),

            "AudioFormat" => {
                let op = self.parse_op()?;
                let value = self.parse_string()?.to_owned();

                match op {
                    (FilterOp::Eq, false) => FilterExpr::AudioFormat(value),
                    (FilterOp::Regex, false) => FilterExpr::AudioFormatMask(value),
                    _ => {
                        return Err(CommandError {
                            kind: ErrorKind::Arg,
                            message: "'==' or '=~' expected".into(),
                        });
                    }
                }
            }

            "prio" => {
                let s = mem::take(&mut self.input);
                let Some(rest) = s.strip_prefix(">=") else {
                    self.input = s;

                    return Err(CommandError {
                        kind: ErrorKind::Arg,
                        message: "'>=' expected for 'prio'".into(),
                    });
                };

                let start = s.len() - rest.len();
                self.input = &mut s[start..];
                self.trim_start();

                let value = self.parse_word()?;
                let prio = parse_unsigned_int_max(value, 255)?;
                FilterExpr::PriorityGrEq(prio)
            }

            tag => {
                let tag = match tag {
                    "any" => None,
                    tag if let Ok(tag) = TagType::from_str(tag) => Some(tag),
                    _ => {
                        return Err(CommandError {
                            kind: ErrorKind::Arg,
                            message: format!("Unknown filter type: {tag}"),
                        });
                    }
                };

                let (op, inverted) = self.parse_op()?;
                let value = self.parse_string()?.to_owned();

                let expr = FilterExpr::TagPredicate { tag, op, value };
                if inverted {
                    FilterExpr::Not(Box::new(expr))
                } else {
                    expr
                }
            }
        };

        let Some(')') = self.peek() else {
            return Err(CommandError {
                kind: ErrorKind::Arg,
                message: "')' expected".into(),
            });
        };

        self.advance(1);
        self.trim_start();

        Ok(expr)
    }
}
