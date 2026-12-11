use crate::protocol::ack::CommandError;


#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum FilterOp {
    Eq,         // ==
    NotEq,      // !=
    Contains,   // contains
    StartsWith, // starts_with
    Regex,      // =~
    NotRegex,   // !~
}

impl FilterOp {
    fn inverse(self) -> Option<Self> {
        match self {
            Self::Eq => Some(Self::NotEq),
            Self::NotEq => Some(Self::Eq),
            Self::Regex => Some(Self::NotRegex),
            Self::NotRegex => Some(Self::Regex),
            _ => None,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub enum FilterTarget {
    Tag(String), // Artist, Album, Title, Genre, Date, Track, etc. (case-insensitive)
    Any,         // any
    File,        // file
    Base,        // base

    // No-op tags that are still valid mpd filter targets
    ModifiedSince,
    AddedSince,
    AudioFormat,
    Prio,
}

#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub enum FilterExpr {
    Predicate {
        target: FilterTarget,
        op: FilterOp,
        value: String,
    },
    And(Vec<FilterExpr>),
    Not(Box<FilterExpr>),
}

impl FilterExpr {
    pub fn from_expression(s: &str) -> Result<Self, CommandError> {
        todo!()
    }

    pub fn from_tag_value(tag: &str, value: &str, op: FilterOp) -> Result<Self, CommandError> {
        todo!()
    }

    pub fn normalize(self) -> Self {
        match self {
            Self::Predicate { target, op, value } => Self::Predicate {
                target: match target {
                    FilterTarget::Tag(tag) => FilterTarget::Tag(tag.to_ascii_lowercase()),
                    other => other,
                },
                op,
                value,
            },

            FilterExpr::Not(inner) => match inner.normalize() {
                FilterExpr::Not(double_negated) => *double_negated,
                FilterExpr::Predicate { target, op, value } if let Some(op) = op.inverse() => {
                    FilterExpr::Predicate { target, op, value }
                }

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
        }
    }
}
