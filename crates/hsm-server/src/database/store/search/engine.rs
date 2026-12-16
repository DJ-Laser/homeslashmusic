use std::{cmp::Ordering, collections::hash_map::Entry, hash::Hash};

use hsm_ipc::{FilterExpr, ProviderFilter, SearchQuery, StringFilter};
use nucleo_matcher::{
    Utf32Str,
    pattern::{AtomKind, CaseMatching, Normalization, Pattern},
};
use rustc_hash::FxHashMap;

use crate::database::{
    sources::ProviderId,
    store::{SEARCH_DEFAULT_LIMIT, SEARCH_MAX_LIMIT},
};

fn normalize_str(s: &str) -> String {
    nucleo_matcher::chars::graphemes(s)
        .map(nucleo_matcher::chars::normalize)
        .map(nucleo_matcher::chars::to_lower_case)
        .collect()
}

struct MatcherState {
    matcher: nucleo_matcher::Matcher,
    buf: Vec<char>,
}

impl MatcherState {
    fn new() -> Self {
        Self {
            matcher: nucleo_matcher::Matcher::new(nucleo_matcher::Config::DEFAULT),
            buf: Vec::new(),
        }
    }

    fn score_single(&mut self, haystack: &str, pattern: &Pattern) -> Option<u32> {
        if pattern.atoms.is_empty() {
            return Some(0);
        }

        let haystack = Utf32Str::new(haystack, &mut self.buf);
        pattern.score(haystack, &mut self.matcher)
    }

    fn score_combined<'h>(&mut self, fields: &[&'h str], pattern: &Pattern) -> Option<u32> {
        if pattern.atoms.is_empty() {
            return Some(0);
        }

        let mut total: u32 = 0;
        for atom in &pattern.atoms {
            let best_for_token = fields
                .iter()
                .filter(|f| !f.is_empty())
                .filter_map(|field| {
                    let haystack = Utf32Str::new(*field, &mut self.buf);
                    atom.score(haystack, &mut self.matcher)
                })
                .max()?;

            total = total.saturating_add(best_for_token.into());
        }

        Some(total)
    }
}

pub struct ItemScorer<'a> {
    state: MatcherState,
    compiled_patterns: FxHashMap<&'a str, Pattern>,
    normalized_needles: FxHashMap<&'a str, String>,
}

impl<'a> ItemScorer<'a> {
    pub fn new() -> Self {
        Self {
            state: MatcherState::new(),
            compiled_patterns: FxHashMap::default(),
            normalized_needles: FxHashMap::default(),
        }
    }

    #[inline]
    fn get_pattern<'c>(
        compiled_patterns: &'c mut FxHashMap<&'a str, Pattern>,
        needle: &'a str,
    ) -> &'c Pattern {
        compiled_patterns.entry(needle).or_insert_with(|| {
            Pattern::new(
                needle,
                CaseMatching::Ignore,
                Normalization::Smart,
                AtomKind::Fuzzy,
            )
        })
    }

    #[inline]
    fn get_normalized(&mut self, needle: &'a str) -> &str {
        self.normalized_needles
            .entry(needle)
            .or_insert_with(|| normalize_str(needle))
    }

    /// Evaluate a `ProviderFilter` against the provider.
    pub fn score_provider(
        &mut self,
        filter: &ProviderFilter,
        value: Option<&ProviderId>,
    ) -> Option<u32> {
        match filter {
            ProviderFilter::Exists => value.is_some(),
            ProviderFilter::NotExists => value.is_none(),
            ProviderFilter::Exact(provider_id) => value.is_some_and(|value| value == provider_id),
        }
        .then_some(0)
    }

    /// Evaluate a `ProviderFilter` against the multiple providers.
    /// At least one must match the filter. `ProviderFilter::NotExists` requires the iterator to be empty.
    pub fn score_providers<'h>(
        &self,
        filter: &ProviderFilter,
        values: impl IntoIterator<Item = &'h ProviderId>,
    ) -> Option<u32> {
        let mut iter = values.into_iter();
        match filter {
            ProviderFilter::Exists => iter.next().is_some(),
            ProviderFilter::NotExists => iter.next().is_none(),
            ProviderFilter::Exact(provider_id) => iter.any(|v| v == provider_id),
        }
        .then_some(0)
    }

    /// Score a single string field that is always present.
    pub fn score_str(&mut self, filter: &'a StringFilter, value: &str) -> Option<u32> {
        self.score_iter(filter, std::iter::once(value))
    }

    /// Score a single string field that may or may not be present.
    pub fn score_optional(&mut self, filter: &'a StringFilter, value: Option<&str>) -> Option<u32> {
        self.score_iter(filter, value.into_iter())
    }

    /// Scores a multi-value string field.
    /// - Positive filters match if ANY field matches.
    /// - Negative filters require ALL fields to pass.
    pub fn score_many<'h>(
        &mut self,
        filter: &'a StringFilter,
        values: impl IntoIterator<Item = &'h str>,
    ) -> Option<u32> {
        self.score_iter(filter, values)
    }

    /// Scores a composite cross-field key (e.g., `TitleAlbumArtist`, `TitleArtist`, `Any`).
    /// - `StringFilter::ContainsFuzzy` uses per-token best-field scoring across all non-empty fields.
    /// - Positive filters match if ANY field matches.
    /// - Negative filters require ALL fields to pass.
    pub fn score_combined<'h>(
        &mut self,
        filter: &'a StringFilter,
        fields: impl IntoIterator<Item = Option<&'h str>>,
    ) -> Option<u32> {
        let non_empty_fields: Vec<&'h str> = fields
            .into_iter()
            .flatten()
            .filter(|s| !s.is_empty())
            .collect();

        match filter {
            StringFilter::ContainsFuzzy(needle) => {
                if non_empty_fields.is_empty() {
                    return None;
                }

                let pattern = Self::get_pattern(&mut self.compiled_patterns, needle);
                self.state.score_combined(&non_empty_fields, &pattern)
            }
            other => self.score_iter(other, non_empty_fields),
        }
    }

    fn score_iter<'h>(
        &mut self,
        filter: &'a StringFilter,
        values: impl IntoIterator<Item = &'h str>,
    ) -> Option<u32> {
        // Filter out empty strings for `StringFilter::Exists`
        let mut iter = values.into_iter().filter(|s| !s.is_empty());

        match filter {
            StringFilter::Exists => iter.next().is_some().then_some(0),
            StringFilter::NotExists => iter.next().is_none().then_some(0),

            StringFilter::EqualExact(needle) => iter.any(|v| v == needle).then_some(0),
            StringFilter::EqualNormalized(needle) => {
                let norm_needle = self.get_normalized(needle).to_owned();
                iter.any(|v| normalize_str(v) == norm_needle).then_some(0)
            }

            StringFilter::NotEqualExact(needle) => iter.all(|v| v != needle).then_some(0),
            StringFilter::NotEqualNormalized(needle) => {
                let norm_needle = self.get_normalized(needle).to_owned();
                iter.all(|v| normalize_str(v) != norm_needle).then_some(0)
            }

            StringFilter::ContainsFuzzy(needle) => {
                let pattern = Self::get_pattern(&mut self.compiled_patterns, needle);
                iter.filter_map(|v| self.state.score_single(v, &pattern))
                    .max()
            }
            StringFilter::ContainsExact(needle) => {
                iter.any(|v| v.contains(needle.as_str())).then_some(0)
            }
            StringFilter::ContainsNormalized(needle) => {
                let norm_needle = self.get_normalized(needle).to_owned();
                iter.any(|v| normalize_str(v).contains(&norm_needle))
                    .then_some(0)
            }

            StringFilter::NotContainsExact(needle) => {
                iter.all(|v| !v.contains(needle.as_str())).then_some(0)
            }
            StringFilter::NotContainsNormalized(needle) => {
                let norm_needle = self.get_normalized(needle).to_owned();
                iter.all(|v| !normalize_str(v).contains(&norm_needle))
                    .then_some(0)
            }

            StringFilter::PrefixExact(needle) => {
                iter.any(|v| v.starts_with(needle.as_str())).then_some(0)
            }
            StringFilter::PrefixNormalized(needle) => {
                let norm_needle = self.get_normalized(needle).to_owned();
                iter.any(|v| normalize_str(v).starts_with(&norm_needle))
                    .then_some(0)
            }

            StringFilter::SuffixExact(needle) => {
                iter.any(|v| v.ends_with(needle.as_str())).then_some(0)
            }
            StringFilter::SuffixNormalized(needle) => {
                let norm_needle = self.get_normalized(needle).to_owned();
                iter.any(|v| normalize_str(v).ends_with(&norm_needle))
                    .then_some(0)
            }

            StringFilter::NotPrefixExact(needle) => {
                iter.all(|v| !v.starts_with(needle.as_str())).then_some(0)
            }
            StringFilter::NotPrefixNormalized(needle) => {
                let norm_needle = self.get_normalized(needle).to_owned();
                iter.all(|v| !normalize_str(v).starts_with(&norm_needle))
                    .then_some(0)
            }

            StringFilter::NotSuffixExact(needle) => {
                iter.all(|v| !v.ends_with(needle.as_str())).then_some(0)
            }
            StringFilter::NotSuffixNormalized(needle) => {
                let norm_needle = self.get_normalized(needle).to_owned();
                iter.all(|v| !normalize_str(v).ends_with(&norm_needle))
                    .then_some(0)
            }
        }
    }
}

pub struct SearchEngine<'a, Q: SearchQuery> {
    scorer: ItemScorer<'a>,
    query: &'a Q,
}

impl<'a, Q: SearchQuery> SearchEngine<'a, Q> {
    pub fn new(query: &'a Q) -> Self {
        Self {
            scorer: ItemScorer::new(),
            query,
        }
    }

    fn evaluate_filter<Item: Copy>(
        &mut self,
        item: Item,
        filter: &'a FilterExpr<Q::FilterKey>,
        mut score_fn: impl FnMut(Item, &'a Q::FilterKey, &mut ItemScorer<'a>) -> Option<u32>,
    ) -> Option<u32> {
        match filter {
            FilterExpr::Pred(key) => score_fn(item, key, &mut self.scorer),
            FilterExpr::And(filter_exprs) => {
                let mut score: u32 = 0;
                for filter in filter_exprs {
                    let Some(expr_score) = self.evaluate_filter(item, filter, &mut score_fn) else {
                        return None;
                    };

                    score = score.saturating_add(expr_score);
                }
                Some(score)
            }
            FilterExpr::Or(filter_exprs) => filter_exprs
                .iter()
                .filter_map(|filter| self.evaluate_filter(item, filter, &mut score_fn))
                .max(),
        }
    }

    pub fn search_into<Item: Copy, Output>(
        &mut self,
        items: impl IntoIterator<Item = Item>,
        mut score_fn: impl FnMut(Item, &'a Q::FilterKey, &mut ItemScorer<'a>) -> Option<u32>,
        summary_fn: impl Fn(Item) -> Output,
        out: &mut Vec<(Output, u32)>,
    ) {
        for item in items {
            let Some(score) = self.evaluate_filter(item, self.query.filter(), &mut score_fn) else {
                continue;
            };

            out.push((summary_fn(item), score));
        }
    }

    pub fn sort<DedupKey: Copy + Hash + Eq>(
        &self,
        mut scored: Vec<(Q::Output, u32)>,
        sort_fn: impl Fn(&Q::Output, &Q::Output) -> Ordering,
        dedup: Option<(
            impl Fn(&Q::Output) -> Option<DedupKey>,
            impl Fn(&Q::Output, &Q::Output) -> Ordering,
        )>,
    ) -> hsm_ipc::SearchPage<Q::Output> {
        scored = if let Some((dedup_fn, preference_fn)) = dedup {
            let mut dedup_map: FxHashMap<_, (Q::Output, u32)> = FxHashMap::default();
            for (idx, item) in scored.into_iter().enumerate() {
                #[derive(Clone, Copy, Hash, PartialEq, Eq)]
                enum Dedup<K: Copy + Hash + Eq> {
                    Key(K),
                    Index(usize),
                }
                let key = match dedup_fn(&item.0) {
                    Some(key) => Dedup::Key(key),
                    None => Dedup::Index(idx),
                };

                match dedup_map.entry(key) {
                    Entry::Occupied(mut occupied_entry) => {
                        let prev = occupied_entry.get_mut();
                        if preference_fn(&item.0, &prev.0).is_gt() {
                            prev.0 = item.0;
                        }

                        prev.1 = u32::max(prev.1, item.1);
                    }
                    Entry::Vacant(vacant_entry) => {
                        vacant_entry.insert(item);
                    }
                }
            }

            dedup_map.into_values().collect()
        } else {
            scored
        };

        let total_count = scored.len() as u64;
        if matches!(self.query.limit(), Some(0)) || self.query.offset() >= total_count {
            return hsm_ipc::SearchPage {
                total_count,
                items: Vec::new(),
            };
        }

        scored.sort_by(|(a, score_a), (b, score_b)| {
            let score_order = score_b.cmp(score_a);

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

    pub fn search<Item: Copy, DedupKey: Copy + Hash + Eq>(
        query: &'a Q,
        items: impl IntoIterator<Item = Item>,
        score_fn: impl FnMut(Item, &Q::FilterKey, &mut ItemScorer<'_>) -> Option<u32>,
        summary_fn: impl Fn(Item) -> Q::Output,
        sort_fn: impl Fn(Q::SortKey, &Q::Output, &Q::Output) -> Ordering,
        dedup: Option<(
            impl Fn(&Q::Output) -> Option<DedupKey>,
            impl Fn(&Q::Output, &Q::Output) -> Ordering,
        )>,
    ) -> hsm_ipc::SearchPage<Q::Output> {
        let mut engine = Self::new(query);

        let mut scored = Vec::new();

        engine.search_into(items, score_fn, summary_fn, &mut scored);

        engine.sort(scored, |a, b| sort_fn(query.sort(), a, b), dedup)
    }
}
