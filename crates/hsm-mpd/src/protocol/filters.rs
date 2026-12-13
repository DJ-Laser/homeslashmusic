use crate::protocol::{ack::CommandError, filters::parser::FilterParser};

mod parser;

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum FilterOp {
    Eq,
    Contains,
    StartsWith,
    Regex,
}

#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub enum FilterExpr {
    TagPredicate {
        tag: String,
        op: FilterOp,
        value: String,
    },

    FileEq(String),
    Base(String),
    ModifiedSince(String),
    AddedSince(String),
    AudioFormat(String),
    AudioFormatMask(String),
    PriorityGrEq(u32),

    And(Vec<FilterExpr>),
    Not(Box<FilterExpr>),
}

impl FilterExpr {
    pub fn from_expression(s: &mut str) -> Result<Self, CommandError> {
        FilterParser::parse(s)
    }

    pub fn from_tag_value(tag: &str, value: &str, op: FilterOp) -> Result<Self, CommandError> {
        FilterParser::parse_tag_value(tag, value, op)
    }

    pub fn normalize(self) -> Self {
        match self {
            Self::TagPredicate { tag, op, value } => Self::TagPredicate {
                tag: tag.to_ascii_lowercase(),
                op,
                value,
            },

            FilterExpr::Not(inner) => match inner.normalize() {
                FilterExpr::Not(double_negated) => *double_negated,
                other => Self::Not(Box::new(other)),
            },

            Self::And(children) => {
                let mut flat = Vec::with_capacity(children.len());
                for child in children {
                    match child.normalize() {
                        Self::And(nested) => flat.extend(nested),
                        other => flat.push(other),
                    }
                }
                flat.sort();
                flat.dedup();
                if flat.len() == 1 {
                    flat.pop()
                        .expect("Length is equal to one, so popping should succeed")
                } else {
                    Self::And(flat)
                }
            }

            _ => self,
        }
    }
}
