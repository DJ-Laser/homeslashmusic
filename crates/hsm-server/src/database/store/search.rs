use nucleo_matcher::{
    Matcher, Utf32Str,
    pattern::{AtomKind, CaseMatching, Normalization, Pattern},
};

use crate::database::sources::ProviderId;

struct SearchEngine {
    matcher: Matcher,
    buf: Vec<char>,
}

impl SearchEngine {
    pub fn new() -> Self {
        Self {
            matcher: Matcher::new(nucleo_matcher::Config::DEFAULT),
            buf: Vec::new(),
        }
    }

    pub fn compile_pattern(needle: &str) -> Option<Pattern> {
        if needle.is_empty() {
            return None;
        }

        Some(Pattern::new(
            needle,
            CaseMatching::Ignore,
            Normalization::Smart,
            AtomKind::Fuzzy,
        ))
    }

    fn score_inner(&mut self, haystack: &str, pattern: &Pattern) -> Option<u32> {
        let haystack = Utf32Str::new(haystack, &mut self.buf);
        pattern.score(haystack, &mut self.matcher)
    }

    pub fn score(&mut self, haystack: &str, pattern: Option<&Pattern>) -> Option<u32> {
        let Some(pattern) = pattern else {
            return Some(0);
        };

        self.score_inner(haystack, pattern)
    }

    fn score_optional(&mut self, haystack: Option<&str>, pattern: Option<&Pattern>) -> Option<u32> {
        let text = haystack?;
        self.score(text, pattern)
    }

    fn score_many(&mut self, haystacks: &[String], pattern: Option<&Pattern>) -> Option<u32> {
        let Some(pattern) = pattern else {
            return Some(0);
        };

        if haystacks.is_empty() {
            return None;
        }

        haystacks
            .iter()
            .filter_map(|haystack| self.score_inner(haystack, pattern))
            .max()
    }

    fn score_providers<'a>(
        &mut self,
        providers: impl IntoIterator<Item = &'a ProviderId>,
        pattern: Option<&Pattern>,
    ) -> Option<u32> {
        let Some(pattern) = pattern else {
            return Some(0);
        };

        providers
            .into_iter()
            .filter_map(|p| self.score_inner(p.name(), pattern))
            .max()
    }
}
