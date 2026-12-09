use std::cmp::Ordering;

use hsm_ipc::SearchQuery;
use nucleo_matcher::{
    Matcher, Utf32Str,
    pattern::{AtomKind, CaseMatching, Normalization, Pattern},
};

use crate::database::{
    sources::ProviderId,
    store::{SEARCH_DEFAULT_LIMIT, SEARCH_MAX_LIMIT},
};

struct MatcherState {
    matcher: Matcher,
    buf: Vec<char>,
    concat_buf: String,
}

impl MatcherState {
    fn new() -> Self {
        Self {
            matcher: Matcher::new(nucleo_matcher::Config::DEFAULT),
            buf: Vec::new(),
            concat_buf: String::new(),
        }
    }

    fn compile_pattern(needle: &str) -> Option<Pattern> {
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

    fn score_joined<'h>(
        &mut self,
        parts: impl IntoIterator<Item = Option<&'h str>>,
        pattern: &Pattern,
    ) -> Option<u32> {
        self.concat_buf.clear();
        for part in parts.into_iter().flatten() {
            if part.is_empty() {
                continue;
            }

            if !self.concat_buf.is_empty() {
                self.concat_buf.push_str(" - ");
            }

            self.concat_buf.push_str(part);
        }

        let haystack = Utf32Str::new(&self.concat_buf, &mut self.buf);
        pattern.score(haystack, &mut self.matcher)
    }
}

pub struct SearchPattern<'a> {
    matcher: &'a mut MatcherState,
    pattern: Option<&'a Pattern>,
}

impl SearchPattern<'_> {
    pub fn score(&mut self, haystack: &str) -> Option<u32> {
        let Some(pattern) = self.pattern else {
            return Some(0);
        };

        self.matcher.score_inner(haystack, pattern)
    }

    pub fn score_optional(&mut self, haystack: Option<&str>) -> Option<u32> {
        let text = haystack?;
        self.score(text)
    }

    pub fn score_joined<'h>(
        &mut self,
        parts: impl IntoIterator<Item = Option<&'h str>>,
    ) -> Option<u32> {
        let Some(pattern) = self.pattern else {
            return Some(0);
        };

        self.matcher.score_joined(parts, pattern)
    }

    pub fn score_many(&mut self, haystacks: &[String]) -> Option<u32> {
        if haystacks.is_empty() {
            return None;
        }

        let Some(pattern) = self.pattern else {
            return Some(0);
        };

        haystacks
            .iter()
            .filter_map(|haystack| self.matcher.score_inner(haystack, pattern))
            .max()
    }

    pub fn score_many_iter<'h>(
        &mut self,
        haystacks: impl IntoIterator<Item = &'h str>,
    ) -> Option<u32> {
        let mut iter = haystacks.into_iter().peekable();
        iter.peek()?;

        let Some(pattern) = self.pattern else {
            return Some(0);
        };

        iter.filter_map(|haystack| self.matcher.score_inner(haystack, pattern))
            .max()
    }

    pub fn score_providers<'h>(
        &mut self,
        providers: impl IntoIterator<Item = &'h ProviderId>,
    ) -> Option<u32> {
        self.score_many_iter(providers.into_iter().map(ProviderId::name))
    }
}

pub struct SearchEngine<'a, Q: SearchQuery> {
    matcher: MatcherState,
    compiled_patterns: Vec<(Q::FilterKey, Option<Pattern>)>,
    query: &'a Q,
}

impl<'a, Q: SearchQuery> SearchEngine<'a, Q> {
    pub fn new(query: &'a Q) -> Self {
        Self {
            matcher: MatcherState::new(),
            compiled_patterns: query
                .filters()
                .map(|(k, v)| (k, MatcherState::compile_pattern(v)))
                .collect(),
            query,
        }
    }

    pub fn search_into<Item: Copy, Output>(
        &mut self,
        items: impl IntoIterator<Item = Item>,
        mut score_fn: impl FnMut(Item, Q::FilterKey, SearchPattern) -> Option<u32>,
        summary_fn: impl Fn(Item) -> Output,
        out: &mut Vec<(Output, u32)>,
    ) {
        'entities: for item in items {
            let mut total_score = 0_u32;

            for (key, pat) in &self.compiled_patterns {
                let pat = SearchPattern {
                    matcher: &mut self.matcher,
                    pattern: pat.as_ref(),
                };

                let Some(score) = score_fn(item, *key, pat) else {
                    continue 'entities;
                };

                total_score = total_score.saturating_add(score);
            }

            out.push((summary_fn(item), total_score));
        }
    }

    pub fn sort(
        &self,
        mut scored: Vec<(Q::Output, u32)>,
        sort_fn: impl Fn(&Q::Output, &Q::Output) -> Ordering,
    ) -> hsm_ipc::SearchPage<Q::Output> {
        let total_count = scored.len() as u64;
        if matches!(self.query.limit(), Some(0)) || self.query.offset() >= total_count {
            return hsm_ipc::SearchPage {
                total_count,
                items: Vec::new(),
            };
        }

        scored.sort_by(|(a, score_a), (b, score_b)| {
            let score_order = if self.compiled_patterns.is_empty() {
                Ordering::Equal
            } else {
                score_b.cmp(score_a)
            };

            score_order.then_with(|| {
                if self.query.reverse_sort() {
                    sort_fn(a, b).reverse()
                } else {
                    sort_fn(a, b)
                }
            })
        });

        let offset = usize::try_from(self.query.offset()).unwrap_or(usize::MAX);

        scored.drain(..offset.min(scored.len()));

        let limit = self
            .query
            .limit()
            .and_then(|limit| usize::try_from(limit).ok())
            .unwrap_or(SEARCH_DEFAULT_LIMIT)
            .min(SEARCH_MAX_LIMIT);

        scored.truncate(limit);

        hsm_ipc::SearchPage {
            total_count,
            items: scored.into_iter().map(|(summary, _)| summary).collect(),
        }
    }

    pub fn search<Item: Copy>(
        query: &'a Q,
        items: impl IntoIterator<Item = Item>,
        score_fn: impl FnMut(Item, Q::FilterKey, SearchPattern) -> Option<u32>,
        summary_fn: impl Fn(Item) -> Q::Output,
        sort_fn: impl Fn(Q::SortKey, &Q::Output, &Q::Output) -> Ordering,
    ) -> hsm_ipc::SearchPage<Q::Output> {
        let mut engine = Self::new(query);

        let mut scored = Vec::new();

        engine.search_into(items, score_fn, summary_fn, &mut scored);

        engine.sort(scored, |a, b| sort_fn(query.sort(), a, b))
    }
}
