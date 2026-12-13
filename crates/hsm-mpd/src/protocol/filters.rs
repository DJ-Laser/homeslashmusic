use enumflags2::bitflags;

use crate::protocol::{ack::CommandError, filters::parser::FilterParser};

mod parser;

#[bitflags]
#[repr(u64)]
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum TagType {
    Artist,
    ArtistSort,
    Album,
    AlbumSort,
    AlbumArtist,
    AlbumArtistSort,
    Title,
    TitleSort,
    Track,
    Name,
    Genre,
    Mood,
    Date,
    OriginalDate,
    Composer,
    ComposerSort,
    Performer,
    Conductor,
    Work,
    Ensemble,
    Movement,
    MovementNumber,
    ShowMovement,
    Location,
    Grouping,
    Comment,
    Disc,
    DiscSubtitle,
    Label,
    ReleaseType,
    MusicBrainzArtistId,
    MusicBrainzAlbumId,
    MusicBrainzAlbumArtistId,
    MusicBrainzTrackId,
    MusicBrainzReleaseGroupId,
    MusicBrainzReleaseTrackId,
    MusicBrainzWorkId,
}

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
        tag: Option<TagType>,
        op: FilterOp,
        value: String,
    },

    FilePredicate {
        op: FilterOp,
        value: String,
    },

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

#[cfg(test)]
mod test {
    use crate::protocol::args::parse_filter_args;

    use super::*;

    fn parse_expr(raw: &str) -> Result<FilterExpr, CommandError> {
        let mut owned = raw.to_owned();
        FilterExpr::from_expression(&mut owned)
    }

    fn parse_args(raw_args: &[&str], default_op: FilterOp) -> Result<FilterExpr, CommandError> {
        let mut owned: Vec<String> = raw_args.iter().map(|&s| s.to_owned()).collect();
        let mut refs: Vec<&mut str> = owned.iter_mut().map(String::as_mut).collect();
        parse_filter_args(&mut refs, default_op)
    }

    #[test]
    fn basic_tag_predicates_and_quotes() {
        assert_eq!(
            parse_expr(r#"(Artist == "Daft Punk")"#).unwrap(),
            FilterExpr::TagPredicate {
                tag: Some(TagType::Artist),
                op: FilterOp::Eq,
                value: "Daft Punk".into(),
            }
        );

        assert_eq!(
            parse_expr(r#"(any == "ULTIMATUM")"#).unwrap(),
            FilterExpr::TagPredicate {
                tag: None,
                op: FilterOp::Eq,
                value: "ULTIMATUM".into(),
            }
        );

        // Single quotes + escaped quotes/backslashes
        assert_eq!(
            parse_expr(r"(Title contains 'Can\'t Stop\\Won\'t Stop')").unwrap(),
            FilterExpr::TagPredicate {
                tag: Some(TagType::Title),
                op: FilterOp::Contains,
                value: r"Can't Stop\Won't Stop".into(),
            }
        );

        // Empty string (tag absence / existence check)
        assert_eq!(
            parse_expr(r#"(AlbumArtist != "")"#).unwrap(),
            FilterExpr::Not(Box::new(FilterExpr::TagPredicate {
                tag: Some(TagType::AlbumArtist),
                op: FilterOp::Eq,
                value: String::new(),
            }))
        );
    }

    #[test]
    fn all_operators_and_negations() {
        let cases = [
            (r#"(Artist == "A")"#, FilterOp::Eq, false),
            (r#"(Artist != "A")"#, FilterOp::Eq, true),
            (r#"(Artist eq_cs "A")"#, FilterOp::Eq, false),
            (r#"(Artist !eq_ci "A")"#, FilterOp::Eq, true),
            (r#"(Artist contains "A")"#, FilterOp::Contains, false),
            (r#"(Artist !contains "A")"#, FilterOp::Contains, true),
            (r#"(Artist contains_cs "A")"#, FilterOp::Contains, false),
            (r#"(Artist !contains_ci "A")"#, FilterOp::Contains, true),
            (r#"(Artist starts_with "A")"#, FilterOp::StartsWith, false),
            (r#"(Artist !starts_with "A")"#, FilterOp::StartsWith, true),
            (
                r#"(Artist starts_with_cs "A")"#,
                FilterOp::StartsWith,
                false,
            ),
            (
                r#"(Artist !starts_with_ci "A")"#,
                FilterOp::StartsWith,
                true,
            ),
            (r#"(Artist =~ "^A.*")"#, FilterOp::Regex, false),
            (r#"(Artist !~ "^A.*")"#, FilterOp::Regex, true),
        ];

        for (input, expected_op, inverted) in cases {
            let base = FilterExpr::TagPredicate {
                tag: Some(TagType::Artist),
                op: expected_op,
                value: if expected_op == FilterOp::Regex {
                    "^A.*".into()
                } else {
                    "A".into()
                },
            };
            let expected = if inverted {
                FilterExpr::Not(Box::new(base))
            } else {
                base
            };

            assert_eq!(parse_expr(input).unwrap(), expected, "failed on {input}");
        }
    }

    #[test]
    fn special_attributes() {
        assert_eq!(
            parse_expr(r#"(file == "music/track.flac")"#).unwrap(),
            FilterExpr::FilePredicate {
                op: FilterOp::Eq,
                value: "music/track.flac".into()
            }
        );
        assert_eq!(
            parse_expr(r#"(base "music/rock")"#).unwrap(),
            FilterExpr::Base("music/rock".into())
        );
        assert_eq!(
            parse_expr(r#"(modified-since "2025-01-01T00:00:00Z")"#).unwrap(),
            FilterExpr::ModifiedSince("2025-01-01T00:00:00Z".into())
        );
        assert_eq!(
            parse_expr(r#"(added-since "1700000000")"#).unwrap(),
            FilterExpr::AddedSince("1700000000".into())
        );
        assert_eq!(
            parse_expr(r#"(AudioFormat == "44100:16:2")"#).unwrap(),
            FilterExpr::AudioFormat("44100:16:2".into())
        );
        assert_eq!(
            parse_expr(r#"(AudioFormat =~ "*:24:*")"#).unwrap(),
            FilterExpr::AudioFormatMask("*:24:*".into())
        );
        assert_eq!(
            parse_expr("(prio >= 50)").unwrap(),
            FilterExpr::PriorityGrEq(50)
        );
    }

    #[test]
    fn compound_and_normalization_equivalence() {
        let a = parse_expr(
            r#"((Artist == "Daft Punk") AND (Album == "Discovery") AND (!(Genre == "Metal")))"#,
        )
        .unwrap()
        .normalize();

        // Reordered clauses, nested ANDs, double negation, and different tag casing
        let b = parse_expr(r#"((!(Genre == "Metal")) AND (((album == "Discovery") AND (!(!(ARTIST == "Daft Punk"))))))"#)
            .unwrap()
            .normalize();

        assert_eq!(a, b);
    }

    #[test]
    fn legacy_tag_value_pairs_and_mixed_args() {
        let legacy =
            parse_args(&["Artist", "Daft Punk", "Album", "Discovery"], FilterOp::Eq).unwrap();
        let modern = parse_expr(r#"((Album == "Discovery") AND (Artist == "Daft Punk"))"#)
            .unwrap()
            .normalize();

        assert_eq!(legacy, modern);
    }

    #[test]
    fn invalid_filters_return_arg_error() {
        let invalid = [
            "",
            "Artist == \"Foo\"",                       // missing outer parens
            "!(Artist == \"Foo\")",                    // unparenthesized top-level negation
            "(Artist == Foo)",                         // unquoted value
            "(Artist == \"unterminated)",              // missing closing quote
            "(Artist == \"Foo\") trailing",            // trailing garbage
            "(Artist unknown_op \"Foo\")",             // bad operator
            "((Artist == \"A\") OR (Title == \"B\"))", // unsupported OR
            "(file contains \"foo\")",                 // invalid op for file
            "(AudioFormat contains \"44100\")",        // invalid op for AudioFormat
            "(prio >= 999)",                           // priority > 255
            "(prio == 10)",                            // prio requires >=
        ];

        for bad in invalid {
            assert!(parse_expr(bad).is_err(), "expected error for: {bad}");
        }

        // Odd number of legacy tag-value pairs
        assert!(parse_args(&["Artist", "Daft Punk", "Album"], FilterOp::Eq).is_err());
    }
}
