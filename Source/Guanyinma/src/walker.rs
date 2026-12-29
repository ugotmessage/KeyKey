/*
Copyright (c) 2012, Yahoo! Inc.  All rights reserved.

Redistribution and use of this software in source and binary forms,
with or without modification, are permitted provided that the following
conditions are met:

* Redistributions of source code must retain the above
  copyright notice, this list of conditions and the
  following disclaimer.

* Redistributions in binary form must reproduce the above
  copyright notice, this list of conditions and the
  following disclaimer in the documentation and/or other
  materials provided with the distribution.

* Neither the name of Yahoo! Inc. nor the names of its
  contributors may be used to endorse or promote products
  derived from this software without specific prior
  written permission of Yahoo! Inc.

THIS SOFTWARE IS PROVIDED BY THE COPYRIGHT HOLDERS AND CONTRIBUTORS "AS
IS" AND ANY EXPRESS OR IMPLIED WARRANTIES, INCLUDING, BUT NOT LIMITED
TO, THE IMPLIED WARRANTIES OF MERCHANTABILITY AND FITNESS FOR A
PARTICULAR PURPOSE ARE DISCLAIMED. IN NO EVENT SHALL THE COPYRIGHT
OWNER OR CONTRIBUTORS BE LIABLE FOR ANY DIRECT, INDIRECT, INCIDENTAL,
SPECIAL, EXEMPLARY, OR CONSEQUENTIAL DAMAGES (INCLUDING, BUT NOT
LIMITED TO, PROCUREMENT OF SUBSTITUTE GOODS OR SERVICES; LOSS OF USE,
DATA, OR PROFITS; OR BUSINESS INTERRUPTION) HOWEVER CAUSED AND ON ANY
THEORY OF LIABILITY, WHETHER IN CONTRACT, STRICT LIABILITY, OR TORT
(INCLUDING NEGLIGENCE OR OTHERWISE) ARISING IN ANY WAY OUT OF THE USE
OF THIS SOFTWARE, EVEN IF ADVISED OF THE POSSIBILITY OF SUCH DAMAGE.
*/

//! macOS Manjusri graph and candidate selection.
mod phase_b;
pub mod rerank;
use crate::candidate_filter::CandidateFilter;
use crate::database::{Bigram, DatabaseError, ModelDatabase, Table, Unigram};
use crate::learning::LearningOptions;
use crate::user_store::{CandidateOverride, UserChange, UserSnapshot};
use serde::Serialize;
use std::collections::{BTreeMap, HashMap, HashSet, VecDeque};
use std::time::Instant;

const MAXIMUM_SPAN: usize = 8;
const OVERRIDE_SCORE: f64 = 100.0;
const CACHE_CAPACITY: usize = 200;
type GraphPath = Vec<(usize, String, f64)>;
type WalkMemo = HashMap<(usize, String), GraphPath>;

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct SmartSegment {
    pub start: usize,
    pub span: usize,
    pub text: String,
    /// Cumulative score from this segment through EOS.
    pub score: f64,
}
#[derive(Clone, Debug, Eq, PartialEq, Serialize)]
pub struct SmartCandidate {
    pub start: usize,
    pub span: usize,
    pub text: String,
    pub query: String,
}
#[derive(Clone, Debug)]
struct Node {
    start: usize,
    span: usize,
    query: String,
    unigrams: Vec<Unigram>,
    bigrams: BTreeMap<String, Vec<(String, f64)>>,
    backoffs: BTreeMap<String, f64>,
    overridden: Option<String>,
}
impl Node {
    fn end(&self) -> usize {
        self.start + self.span
    }
    fn best(&self, previous: &str, unknown: (f64, f64), use_bigrams: bool) -> (String, f64) {
        if let Some(text) = &self.overridden {
            return (text.clone(), OVERRIDE_SCORE);
        }
        // Disabling context means unigram-only scoring: neither the Bigram
        // nor its fallback's previous-word backoff contributes.
        let backoff = if use_bigrams {
            self.backoffs.get(previous).copied().unwrap_or(unknown.1)
        } else {
            0.0
        };
        let fallback = self.unigrams.first().map_or_else(
            || (String::new(), unknown.0 + backoff),
            |row| (row.current.clone(), row.probability + backoff),
        );
        if use_bigrams {
            if let Some(pair) = self.bigrams.get(previous).and_then(|rows| rows.first()) {
                if pair.1 > fallback.1 {
                    return pair.clone();
                }
            }
        }
        fallback
    }
    // Weak backoff only. Category names are drawn from the shared collection.
    // A two-character minimum avoids generic single syllables.
    fn domain_choice(&self, previous: &str, fallback: &str) -> Option<&str> {
        if self.span < 2
            || self.unigrams.len() < 2
            || self.overridden.is_some()
            || previous.chars().nth(1).is_none()
            || self.bigrams.contains_key(previous)
        {
            return None;
        }
        let first = self.unigrams.first()?;
        if first.current != fallback
            || self
                .unigrams
                .iter()
                .any(|r| r.probability > first.probability)
        {
            return None;
        }
        static LABELS: std::sync::LazyLock<HashMap<&str, &str>> = std::sync::LazyLock::new(|| {
            include_str!("context-domains.tsv")
                .lines()
                .filter_map(|line| line.split_once('\t'))
                .collect()
        });
        let mut matches = self.unigrams.iter().filter(|r| {
            r.probability + 0.6 >= first.probability
                && LABELS
                    .get(r.current.as_str())
                    .is_some_and(|labels| labels.split('\t').any(|label| label.contains(previous)))
        });
        let choice = matches.next()?;
        (matches.next().is_none()).then_some(&choice.current)
    }
    fn bypassable_override(&self) -> bool {
        self.overridden.is_some()
            && self.query.len() > 13
            && self.query.starts_with("_punctuation_")
    }
}
#[derive(Clone, Debug)]
struct QueryCache<T> {
    values: HashMap<String, Vec<T>>,
    order: VecDeque<String>,
}
impl<T> Default for QueryCache<T> {
    fn default() -> Self {
        Self {
            values: HashMap::new(),
            order: VecDeque::new(),
        }
    }
}
impl<T: Clone> QueryCache<T> {
    fn get(&self, key: &str) -> Option<Vec<T>> {
        self.values.get(key).cloned()
    }
    fn insert(&mut self, key: &str, value: Vec<T>) {
        if self.values.contains_key(key) {
            return;
        }
        if self.order.len() == CACHE_CAPACITY {
            if let Some(old) = self.order.pop_front() {
                self.values.remove(&old);
            }
        }
        self.order.push_back(key.into());
        self.values.insert(key.into(), value);
    }
}
/// Cloneable graph; the model is borrowed for edits. Public positions exclude
/// the BOS/EOS sentinel blocks and no learning preference is persisted.
#[derive(Clone, Debug)]
pub struct SmartGraph {
    candidate_filter: CandidateFilter,
    readings: Vec<String>,
    nodes: Vec<Node>,
    path: GraphPath,
    unknown: (f64, f64),
    initialized: bool,
    use_bigrams: bool,
    unigrams: QueryCache<Unigram>,
    bigrams: QueryCache<Bigram>,
    user: UserSnapshot,
    learning: LearningOptions,
    pending: Vec<UserChange>,
    maximum_probability: f64,
    app_bucket: String,
    session_words: VecDeque<(String, Instant)>,
}
impl Default for SmartGraph {
    fn default() -> Self {
        Self::new()
    }
}
impl SmartGraph {
    pub fn new() -> Self {
        Self::with_candidate_filter(CandidateFilter::default())
    }

    pub fn with_candidate_filter(candidate_filter: CandidateFilter) -> Self {
        Self {
            candidate_filter,
            readings: Vec::new(),
            nodes: Vec::new(),
            path: Vec::new(),
            unknown: (0.0, 0.0),
            initialized: false,
            use_bigrams: true,
            unigrams: QueryCache::default(),
            bigrams: QueryCache::default(),
            user: UserSnapshot::default(),
            learning: LearningOptions::default(),
            pending: Vec::new(),
            maximum_probability: -0.0000001,
            app_bucket: String::new(),
            session_words: VecDeque::new(),
        }
    }
    pub fn clear(&mut self) {
        self.readings.clear();
        self.nodes.clear();
        self.path.clear();
    }
    pub fn len(&self) -> usize {
        self.readings.len()
    }
    pub fn is_empty(&self) -> bool {
        self.readings.is_empty()
    }
    pub fn readings(&self) -> &[String] {
        &self.readings
    }
    /// Change context scoring without touching the model or discarding pending
    /// readings and explicit selections. Cached context remains available for
    /// re-enabling. The enabled default preserves canonical Manjusri behavior.
    pub fn set_use_bigrams(&mut self, enabled: bool) {
        if self.use_bigrams != enabled {
            self.use_bigrams = enabled;
            self.update();
        }
    }
    /// Bucket later contextual votes by the foreground app. Empty keeps the
    /// global namespace so existing probes and non-macOS hosts stay unchanged.
    pub fn set_app_id(&mut self, app_id: &str) {
        let bucket = phase_b::app_bucket(app_id);
        if self.app_bucket != bucket {
            self.app_bucket = bucket;
            if !self.readings.is_empty() {
                self.update();
            }
        }
    }
    /// Record committed winning words in the in-memory session cache. Never
    /// writes the user store or keeps a sentence.
    pub(crate) fn remember_session_path(&mut self) {
        let now = Instant::now();
        phase_b::prune_session(&mut self.session_words, now);
        for segment in self.segments() {
            if segment.text.chars().any(|ch| !ch.is_ascii()) {
                self.session_words.push_back((segment.text, now));
            }
        }
        phase_b::prune_session(&mut self.session_words, now);
    }
    /// Refresh a user-data view without replacing explicit selections in the
    /// current composition. A persistence acknowledgement alone does not rebuild
    /// existing nodes or promote the just-selected candidate a second time.
    pub fn set_user_data(
        &mut self,
        db: &ModelDatabase,
        data: &UserSnapshot,
        options: LearningOptions,
    ) -> Result<bool, DatabaseError> {
        data.validate()?;
        let same_smart_data = self.user.phrases == data.phrases
            && self.user.overrides == data.overrides
            && self.user.bigrams == data.bigrams;
        let same_smart_options = self.learning.user_phrases == options.user_phrases
            && self.learning.candidate_overrides == options.candidate_overrides
            && self.learning.bigrams == options.bigrams;
        if same_smart_data && same_smart_options {
            self.user = data.clone();
            self.learning = options;
            return Ok(false);
        }
        let before = self.clone();
        let fixed: Vec<_> = self
            .nodes
            .iter()
            .filter_map(|n| {
                n.overridden
                    .as_ref()
                    .map(|text| (n.start, n.span, n.query.clone(), text.clone()))
            })
            .collect();
        self.user = data.clone();
        self.learning = options;
        self.initialized = false;
        self.unigrams = QueryCache::default();
        self.bigrams = QueryCache::default();
        self.nodes.clear();
        self.path.clear();
        let result = if self.readings.is_empty() {
            Ok(())
        } else {
            self.build(db)
        };
        if let Err(error) = result {
            *self = before;
            return Err(error);
        }
        for (start, span, query, text) in fixed {
            if let Some(node) = self.nodes.iter_mut().find(|n| {
                n.start == start
                    && n.span == span
                    && n.query == query
                    && n.unigrams.iter().any(|row| row.current == text)
            }) {
                node.overridden = Some(text);
            }
        }
        self.update();
        Ok(true)
    }
    pub fn drain_user_changes(&mut self) -> Vec<UserChange> {
        std::mem::take(&mut self.pending)
    }
    fn cached_selection(&self, query: &str) -> Option<String> {
        self.learning
            .candidate_overrides
            .then(|| {
                self.user
                    .overrides
                    .iter()
                    .rev()
                    .find(|row| {
                        row.qstring == query
                            && !row.current.is_empty()
                            && self.candidate_filter.accepts(&row.current)
                    })
                    .map(|row| row.current.clone())
            })
            .flatten()
    }
    fn remember_override(&mut self, query: &str, text: Option<&str>) {
        let existed = self.user.overrides.iter().any(|row| row.qstring == query);
        self.user.overrides.retain(|row| row.qstring != query);
        if let Some(text) = text {
            self.user.overrides.push(CandidateOverride {
                qstring: query.into(),
                current: text.into(),
            });
            if self.user.overrides.len() > CACHE_CAPACITY {
                self.user.overrides.remove(0);
            }
        }
        if text.is_some() || existed {
            self.pending.push(UserChange::SetOverride {
                qstring: query.into(),
                current: text.map(str::to_owned),
            });
        }
    }
    fn remember_context_vote(
        &mut self,
        namespace: &str,
        candidate: &SmartCandidate,
        left: &str,
        right: &str,
    ) {
        let prefix = self.vote_prefix(namespace, &candidate.query);
        self.remember_context_vote_with_prefix(&prefix, candidate, left, right);
    }
    fn remember_context_vote_with_prefix(
        &mut self,
        prefix: &str,
        candidate: &SmartCandidate,
        left: &str,
        right: &str,
    ) {
        let previous = format!("{left}!{right}");
        let qstring = format!("{prefix}{previous}!{}", candidate.text);
        let count = self
            .user
            .bigrams
            .iter()
            .find(|row| row.qstring == qstring)
            .map_or(0., |row| row.probability);
        self.remember_bigram(Bigram {
            qstring,
            previous,
            current: candidate.text.clone(),
            probability: (count + 1.).min(1000.),
        });
    }
    fn penalize_context_vote(
        &mut self,
        namespace: &str,
        candidate: &SmartCandidate,
        rejected: &str,
        left: &str,
        right: &str,
    ) {
        let previous = format!("{left}!{right}");
        let keys = [format!(
            "{}{previous}!{rejected}",
            self.vote_prefix(namespace, &candidate.query)
        )];
        for qstring in keys {
            if let Some(row) = self.user.bigrams.iter().find(|row| row.qstring == qstring) {
                let next = (row.probability - 1.).max(0.);
                self.remember_bigram(Bigram {
                    qstring,
                    previous: previous.clone(),
                    current: rejected.to_owned(),
                    probability: next,
                });
            }
        }
    }
    fn has_cached_choice(&self, node: &Node, current: &str) -> bool {
        self.learning.candidate_overrides
            && self.user.overrides.iter().any(|row| {
                row.qstring == node.query && row.current == current && !row.current.is_empty()
            })
    }
    fn session_choice(&self, node: &Node, current: &str) -> Option<String> {
        if self.session_words.is_empty() || node.unigrams.len() < 2 {
            return None;
        }
        let now = Instant::now();
        let current_weight = phase_b::session_weight(&self.session_words, current, now);
        let leader = node.unigrams.first()?;
        node.unigrams.iter().take(5).find_map(|row| {
            let weight = phase_b::session_weight(&self.session_words, &row.current, now);
            (row.current != current
                && weight > current_weight
                && row.probability + 1.2 >= leader.probability)
                .then(|| row.current.clone())
        })
    }
    fn remember_bigram(&mut self, row: Bigram) {
        self.user.bigrams.retain(|old| old.qstring != row.qstring);
        self.user.bigrams.push(row.clone());
        if self.user.bigrams.len() > CACHE_CAPACITY {
            self.user.bigrams.remove(0);
        }
        self.pending.push(UserChange::SetBigram(row));
    }
    fn initialize(&mut self, db: &ModelDatabase) -> Result<(), DatabaseError> {
        if !self.initialized {
            if self.learning.bigrams {
                self.maximum_probability = db.max_unigram_probability()?;
            }
            let mut rows = db.unigrams("*")?;
            rows.sort_by(|a, b| {
                b.probability
                    .partial_cmp(&a.probability)
                    .expect("finite model probabilities")
            });
            if let Some(row) = rows.first() {
                self.unknown = (row.probability, row.backoff);
            }
            rows.retain(|row| self.candidate_filter.accepts(&row.current));
            self.unigrams.insert("*", rows);
            self.initialized = true;
        }
        Ok(())
    }
    fn find_unigrams(
        &mut self,
        db: &ModelDatabase,
        query: &str,
    ) -> Result<Vec<Unigram>, DatabaseError> {
        self.initialize(db)?;
        if let Some(rows) = self.unigrams.get(query) {
            return Ok(rows);
        }
        let mut rows = db.unigrams(query)?;
        if self.learning.user_phrases {
            for custom in self.user.phrases.iter().filter(|row| row.qstring == query) {
                if !rows.contains(custom) {
                    rows.push(custom.clone());
                }
            }
        }
        rows.retain(|row| self.candidate_filter.accepts(&row.current));
        Self::apply_lexicon_supplement(query, &mut rows);
        rows.retain(|row| self.candidate_filter.accepts(&row.current));
        rows.sort_by(|a, b| {
            b.probability
                .partial_cmp(&a.probability)
                .expect("finite model probabilities")
        });
        let mut seen: HashSet<String> = rows.iter().map(|row| row.current.clone()).collect();
        for text in db.lookup_table(Table::Traditional, query)? {
            if self.candidate_filter.accepts(&text) && seen.insert(text.clone()) {
                rows.push(Unigram {
                    qstring: query.into(),
                    current: text,
                    probability: self.unknown.0,
                    backoff: self.unknown.1,
                });
            }
        }
        if rows.is_empty() {
            if let Some(body) = query
                .strip_prefix("_passthru_")
                .and_then(|q| q.strip_suffix(' '))
            {
                if !body.is_empty() && !body.as_bytes().iter().skip(1).any(|b| *b == b' ') {
                    rows.push(Unigram {
                        qstring: query.into(),
                        current: if body == "space" {
                            " ".into()
                        } else {
                            body.into()
                        },
                        probability: self.unknown.0,
                        backoff: self.unknown.1,
                    });
                }
            }
        }
        // Native Manjusri synthesizes explicit literal passthrough after
        // filtering dictionary rows. Preserve caller text, including ASCII and
        // spaces, independently of candidate font/encoding eligibility.
        self.unigrams.insert(query, rows.clone());
        Ok(rows)
    }
    fn find_bigrams(
        &mut self,
        db: &ModelDatabase,
        query: &str,
    ) -> Result<Vec<Bigram>, DatabaseError> {
        if self.learning.bigrams {
            if let Some(row) = self
                .user
                .bigrams
                .iter()
                .rev()
                .find(|row| row.qstring == query && self.candidate_filter.accepts(&row.current))
            {
                return Ok(vec![row.clone()]);
            }
        }
        if let Some(rows) = self.bigrams.get(query) {
            return Ok(rows);
        }
        let mut rows = db.bigrams(query)?;
        rows.retain(|row| self.candidate_filter.accepts(&row.current));
        rows.sort_by(|a, b| {
            b.probability
                .partial_cmp(&a.probability)
                .expect("finite model probabilities")
        });
        self.bigrams.insert(query, rows.clone());
        Ok(rows)
    }
    pub(crate) fn has_multiple_candidates(
        &mut self,
        db: &ModelDatabase,
        query: &str,
    ) -> Result<bool, DatabaseError> {
        Ok(self.find_unigrams(db, query)?.len() > 1)
    }

    pub fn is_in_dictionary(
        &mut self,
        db: &ModelDatabase,
        query: &str,
    ) -> Result<bool, DatabaseError> {
        Ok(!self.find_unigrams(db, query)?.is_empty())
    }

    pub fn insert(
        &mut self,
        db: &ModelDatabase,
        index: usize,
        query: &str,
    ) -> Result<bool, DatabaseError> {
        if index > self.len() || !self.is_in_dictionary(db, query)? {
            return Ok(false);
        }
        let before = self.clone();
        let at = index + 1;
        let to = (at + 1).min(self.readings.len() + 2);
        self.nodes.retain_mut(|node| {
            let (x1, x2) = (node.start, node.end());
            let intersect =
                (at..=to).contains(&x1) || (at..=to).contains(&x2) || (at >= x1 && to <= x2);
            if intersect && node.overridden.is_none() {
                return false;
            }
            if node.start >= at {
                node.start += 1;
            }
            true
        });
        self.readings.insert(index, query.into());
        // Node indices in the previous path are invalid after the rebuild.
        self.path.clear();
        if let Err(error) = self.build(db) {
            *self = before;
            return Err(error);
        }
        Ok(true)
    }
    pub fn remove(&mut self, db: &ModelDatabase, index: usize) -> Result<bool, DatabaseError> {
        if index >= self.len() {
            return Ok(false);
        }
        let before = self.clone();
        let at = index + 1;
        // Removing a literal separator must not discard either adjacent word
        // choice. Ordinary phonetic deletion retains its existing reset policy.
        let overrides: Vec<_> = if self.readings[index] == "_passthru_space " {
            self.nodes
                .iter()
                .filter(|node| !(node.start <= at && at < node.end()))
                .filter_map(|node| {
                    node.overridden.as_ref().map(|text| {
                        (
                            node.start - usize::from(node.start > at),
                            node.span,
                            node.query.clone(),
                            text.clone(),
                        )
                    })
                })
                .collect()
        } else {
            Vec::new()
        };
        let from = at - 1;
        let to = (at + 1).min(self.len() + 2);
        self.nodes.retain_mut(|node| {
            let (x1, x2) = (node.start, node.end());
            let intersect = (from..=to).contains(&x1) || (from..=to).contains(&x2);
            if intersect && !node.bypassable_override() {
                return false;
            }
            if node.start == at {
                return false;
            }
            if node.start > at {
                node.start -= 1;
            }
            true
        });
        self.readings.remove(index);
        // Node indices in the previous path are invalid after the rebuild.
        self.path.clear();
        if let Err(error) = self.build(db) {
            *self = before;
            return Err(error);
        }
        for (start, span, query, text) in overrides {
            if let Some(node) = self
                .nodes
                .iter_mut()
                .find(|node| node.start == start && node.span == span && node.query == query)
            {
                node.overridden = Some(text);
            }
        }
        self.update();
        Ok(true)
    }

    /// Change one inferred reading without moving its neighbors or learning.
    pub(crate) fn replace_reading(
        &mut self,
        db: &ModelDatabase,
        index: usize,
        query: &str,
    ) -> Result<bool, DatabaseError> {
        if index >= self.len() || !self.is_in_dictionary(db, query)? {
            return Ok(false);
        }
        let before = self.clone();
        let at = index + 1;
        // Rebuild context-dependent nodes, preserving explicit choices outside
        // the replaced syllable, just as a user-data refresh preserves them.
        let overrides: Vec<_> = self
            .nodes
            .iter()
            .filter(|node| !(node.start <= at && at < node.end()))
            .filter_map(|node| {
                node.overridden
                    .as_ref()
                    .map(|text| (node.start, node.span, node.query.clone(), text.clone()))
            })
            .collect();
        self.nodes.clear();
        self.path.clear();
        self.readings[index] = query.into();
        if let Err(error) = self.build(db) {
            *self = before;
            return Err(error);
        }
        for (start, span, query, text) in overrides {
            if let Some(node) = self
                .nodes
                .iter_mut()
                .find(|node| node.start == start && node.span == span && node.query == query)
            {
                node.overridden = Some(text);
            }
        }
        self.update();
        Ok(true)
    }

    pub(crate) fn phonetic_candidates(
        &mut self,
        db: &ModelDatabase,
        index: usize,
        queries: &[String],
    ) -> Result<Vec<SmartCandidate>, DatabaseError> {
        let mut rows = Vec::new();
        for query in queries {
            let preferred = self.cached_selection(query);
            for row in self.find_unigrams(db, query)? {
                if row.current.chars().count() == 1 {
                    rows.push((
                        preferred.as_ref() == Some(&row.current),
                        row.probability,
                        SmartCandidate {
                            start: index,
                            span: 1,
                            text: row.current,
                            query: query.clone(),
                        },
                    ));
                }
            }
        }
        rows.sort_by(|left, right| {
            right
                .0
                .cmp(&left.0)
                .then_with(|| right.1.total_cmp(&left.1))
        });
        let mut seen = HashSet::new();
        Ok(rows
            .into_iter()
            .filter_map(|(_, _, candidate)| {
                seen.insert(candidate.text.clone()).then_some(candidate)
            })
            .collect())
    }
    fn sort_nodes(&mut self) {
        self.nodes
            .sort_by(|a, b| (a.start, a.span, &a.query).cmp(&(b.start, b.span, &b.query)));
    }
    fn build(&mut self, db: &ModelDatabase) -> Result<(), DatabaseError> {
        let mut source = vec!["!".to_owned()];
        source.extend(self.readings.iter().cloned());
        source.push("$".into());
        for start in 0..source.len() {
            for span in 1..=MAXIMUM_SPAN.min(source.len() - start) {
                let mut queries = vec![source[start..start + span].concat()];
                if let Some(alias) = reading_alias(&source[start]) {
                    queries.push(format!(
                        "{alias}{}",
                        source[start + 1..start + span].concat()
                    ));
                }
                for query in queries {
                    let unigrams = self.find_unigrams(db, &query)?;
                    if span > 1 && unigrams.is_empty() {
                        continue;
                    }
                    if self
                        .nodes
                        .iter()
                        .any(|n| n.start == start && n.span == span && n.query == query)
                    {
                        continue;
                    }
                    // NodeSet insert rejects later builds with the same
                    // location/query: the first predecessor supplies scoring.
                    let previous_query = self
                        .nodes
                        .iter()
                        .find(|n| n.end() == start)
                        .map(|n| n.query.clone());
                    let mut node = Node {
                        start,
                        span,
                        query: query.clone(),
                        unigrams,
                        bigrams: BTreeMap::new(),
                        backoffs: BTreeMap::new(),
                        overridden: None,
                    };
                    if let Some(previous) = previous_query {
                        for row in self.find_bigrams(db, &format!("{previous} {query}"))? {
                            node.bigrams
                                .entry(row.previous)
                                .or_default()
                                .push((row.current, row.probability));
                        }
                        for row in self.find_unigrams(db, &previous)? {
                            node.backoffs.insert(row.current, row.backoff);
                        }
                    }
                    let cached = self.cached_selection(&query);
                    if let Some(text) = &cached {
                        if let Some(index) =
                            node.unigrams.iter().position(|row| row.current == *text)
                        {
                            let chosen = node.unigrams.remove(index);
                            node.unigrams.insert(0, chosen);
                            if let Some(first) =
                                node.bigrams.get("").and_then(|rows| rows.first()).cloned()
                            {
                                if first.0 != *text {
                                    node.bigrams
                                        .get_mut("")
                                        .unwrap()
                                        .insert(0, (text.clone(), first.1));
                                }
                            }
                        }
                    }
                    self.nodes.push(node);
                    self.sort_nodes();
                    if cached.is_some() {
                        break;
                    }
                }
            }
        }
        self.update();
        Ok(())
    }
    // A reverse edge is keyed separately so older readers never interpret
    // the following word as an explicit choice. Share the bounded Bigram
    // cache, eviction, reset and archive lifecycle with forward edges.
    fn phrase_context(&self) -> bool {
        self.use_bigrams && self.learning.bigrams && self.learning.candidate_overrides
    }

    // Nodes include BOS, readings do not. Never cross punctuation or literals.
    fn context_window(&self, node: &Node) -> (String, String) {
        let start = node.start - 1;
        let end = start + node.span;
        let mut left = start;
        let mut right = end;
        while left > start.saturating_sub(2) && !is_special_query(&self.readings[left - 1]) {
            left -= 1;
        }
        while right < self.len().min(end + 2) && !is_special_query(&self.readings[right]) {
            right += 1;
        }
        (
            if left == start && start > 0 && node.span == 1 {
                let alias = self.ascii_prefix(start);
                if Self::terms().contains_key(alias.as_str()) {
                    format!("@{alias}")
                } else if !alias.is_empty() {
                    // Never persist arbitrary Latin text or conflate it with BOS.
                    "@unknown".to_owned()
                } else {
                    String::new()
                }
            } else {
                let readings = self.readings[left..start].concat();
                if readings.is_empty() && start > 0 {
                    self.ascii_context(start)
                } else {
                    readings
                }
            },
            self.readings[end..right].concat(),
        )
    }

    fn ascii_context(&self, end: usize) -> String {
        let alias = self.ascii_prefix(end);
        if Self::terms().contains_key(alias.as_str()) {
            format!("@{alias}")
        } else if !alias.is_empty() {
            "@unknown".to_owned()
        } else {
            String::new()
        }
    }

    /// Skip one function word so 「進入的試場」 can reuse 「進入試場」.
    fn skip_window(&self, node: &Node, path: &GraphPath) -> Option<(String, String)> {
        let (left, right) = self.context_window(node);
        let mut skip_left = left.clone();
        let mut skip_right = right.clone();
        if let Some(prev) = path.iter().find_map(|(index, text, _)| {
            let other = self.nodes.get(*index)?;
            (other.end() == node.start).then_some((other, text.as_str()))
        }) {
            if prev.0.span == 1 && phase_b::is_function_word(prev.1) {
                skip_left = self.context_window(prev.0).0;
            }
        }
        if let Some(next) = path.iter().find_map(|(index, text, _)| {
            let other = self.nodes.get(*index)?;
            (other.start == node.end()).then_some((other, text.as_str()))
        }) {
            if next.0.span == 1 && phase_b::is_function_word(next.1) {
                skip_right = self.context_window(next.0).1;
            }
        }
        (skip_left != left || skip_right != right).then_some((skip_left, skip_right))
    }

    // Only read consecutive in-composition ASCII letters. Never query host text.
    fn ascii_prefix(&self, end: usize) -> String {
        let mut prefix = String::new();
        for reading in self.readings[..end].iter().rev() {
            let Some(letter) = reading
                .strip_prefix("_passthru_")
                .and_then(|s| s.strip_suffix(' '))
            else {
                break;
            };
            if letter.len() != 1 || !letter.as_bytes()[0].is_ascii_alphabetic() {
                break;
            }
            prefix.insert(0, letter.as_bytes()[0].to_ascii_uppercase() as char);
            if prefix.len() > 5 {
                break;
            }
        }
        prefix
    }

    fn apply_lexicon_supplement(query: &str, rows: &mut Vec<Unigram>) {
        static SUPPLEMENT: std::sync::LazyLock<Vec<(&'static str, &'static str, f64, f64)>> =
            std::sync::LazyLock::new(|| {
                include_str!("lexicon-supplement.tsv")
                    .lines()
                    .filter_map(|line| {
                        let mut fields = line.split('\t');
                        Some((
                            fields.next()?,
                            fields.next()?,
                            fields.next()?.parse().ok()?,
                            fields.next()?.parse().ok()?,
                        ))
                    })
                    .collect()
            });
        for &(qstring, word, probability, backoff) in SUPPLEMENT.iter() {
            if qstring != query {
                continue;
            }
            if let Some(row) = rows.iter_mut().find(|row| row.current == word) {
                if row.probability < probability {
                    row.probability = probability;
                }
            } else {
                rows.push(Unigram {
                    qstring: query.into(),
                    current: word.into(),
                    probability,
                    backoff,
                });
            }
        }
    }

    fn terms() -> &'static HashMap<&'static str, Vec<&'static str>> {
        static TERMS: std::sync::LazyLock<HashMap<&str, Vec<&str>>> =
            std::sync::LazyLock::new(|| {
                include_str!("context-terms.tsv")
                    .lines()
                    .filter_map(|line| line.split_once('\t'))
                    .map(|(key, words)| (key, words.split_whitespace().collect()))
                    .collect()
            });
        &TERMS
    }

    fn term_hint<'a>(&self, node: &'a Node, previous: &str) -> Option<&'a str> {
        if node.start == 0
            || node.start > self.len()
            || node.overridden.is_some()
            || is_special_query(&node.query)
        {
            return None;
        }
        // Disambiguate near-tied verbs only before a recognised mixed term.
        if node.span == 1
            && self
                .readings
                .get(node.start)
                .is_some_and(|s| s.starts_with("_passthru_"))
        {
            let end = node.start + 1;
            if let Some(words) = Self::terms().get(self.ascii_prefix(end).as_str()) {
                if self.nodes.iter().any(|n| {
                    n.start == end + 1
                        && n.unigrams
                            .iter()
                            .any(|u| words.contains(&u.current.as_str()))
                }) {
                    let first = node.unigrams.first()?;
                    if let Some(verb) = node.unigrams.iter().find(|u| {
                        matches!(u.current.as_str(), "拉" | "畫" | "看" | "查")
                            && u.probability + 0.1 >= first.probability
                    }) {
                        return Some(&verb.current);
                    }
                }
            }
        }
        let prefix;
        let key = if previous.len() == 1 && previous.as_bytes()[0].is_ascii_alphabetic() {
            prefix = self.ascii_prefix(node.start - 1);
            prefix.as_str()
        } else {
            previous
        };
        let words = Self::terms().get(key)?;
        words
            .iter()
            .copied()
            .find(|word| node.unigrams.iter().any(|u| u.current == *word))
    }

    #[cfg(feature = "corpus-pmi")]
    fn follower(&self, node: &Node) -> Option<String> {
        if node.span != 2 || node.unigrams.len() < 2 {
            return None;
        }
        type Table = HashMap<(&'static str, &'static str), f64>;
        static LINKS: std::sync::LazyLock<Table> = std::sync::LazyLock::new(|| {
            include_str!("context-pmi.tsv")
                .lines()
                .map(|line| {
                    let mut f = line.split_whitespace();
                    (
                        (f.next().unwrap(), f.next().unwrap()),
                        f.next().unwrap().parse().unwrap(),
                    )
                })
                .collect()
        });
        let adjacent = |start| {
            self.nodes
                .iter()
                .find(|n| n.start == start && n.span == 2)
                .and_then(|n| n.unigrams.first())
                .map(|u| u.current.as_str())
                .unwrap_or("")
        };
        let left = adjacent(node.start.saturating_sub(2));
        let right = adjacent(node.end());
        let mut scores = node
            .unigrams
            .iter()
            .take(5)
            .map(|u| {
                let w = u.current.as_str();
                (
                    w,
                    LINKS.get(&(left, w)).copied().unwrap_or_default()
                        + LINKS.get(&(w, right)).copied().unwrap_or_default(),
                )
            })
            .collect::<Vec<_>>();
        scores.sort_by(|a, b| b.1.total_cmp(&a.1));
        (scores[0].1 - scores[1].1 >= 2.0).then(|| scores[0].0.to_owned())
    }
    #[cfg(not(feature = "corpus-pmi"))]
    // Disambiguate only when one candidate has a known two-syllable follower.
    // Use the unmodified graph, so the hint cannot feed back into itself.
    fn follower(&self, node: &Node) -> Option<String> {
        static LINKS: std::sync::LazyLock<HashMap<&str, Vec<&str>>> =
            std::sync::LazyLock::new(|| {
                include_str!("context-followers.tsv")
                    .lines()
                    .filter_map(|line| line.split_once('\t'))
                    .map(|(k, v)| (k, v.split_whitespace().collect()))
                    .collect()
            });
        if node.span != 2 || node.unigrams.len() < 2 || node.end() > self.len() {
            return None;
        }
        let next = self
            .nodes
            .iter()
            .find(|n| n.start == node.end() && n.span == 2 && n.overridden.is_none())?;
        let mut hits = node.unigrams.iter().filter(|row| {
            LINKS.get(row.current.as_str()).is_some_and(|terms| {
                next.unigrams
                    .iter()
                    .take(2)
                    .any(|r| terms.contains(&r.current.as_str()))
            })
        });
        let hit = hits.next()?;
        hits.next().is_none().then(|| hit.current.clone())
    }
    #[cfg(not(feature = "corpus-pmi"))]
    fn teacher_pmi(&self, node: &Node) -> Option<String> {
        const GAP: f64 = 4.5;
        if node.span != 2 || node.unigrams.len() < 2 {
            return None;
        }
        type Table = HashMap<(&'static str, &'static str), f64>;
        static LINKS: std::sync::LazyLock<Table> = std::sync::LazyLock::new(|| {
            include_str!("context-pmi-supplement.tsv")
                .lines()
                .map(|line| {
                    let mut fields = line.split('\t');
                    (
                        (fields.next().unwrap(), fields.next().unwrap()),
                        fields.next().unwrap().parse().unwrap(),
                    )
                })
                .collect()
        });
        let adjacent = |start| {
            self.nodes
                .iter()
                .find(|n| n.start == start && n.span == 2)
                .and_then(|n| n.unigrams.first())
                .map(|u| u.current.as_str())
                .unwrap_or("")
        };
        let left = adjacent(node.start.saturating_sub(2));
        let right = adjacent(node.end());
        let mut scores = node
            .unigrams
            .iter()
            .take(5)
            .map(|u| {
                let word = u.current.as_str();
                (
                    word,
                    LINKS.get(&(left, word)).copied().unwrap_or_default()
                        + LINKS.get(&(word, right)).copied().unwrap_or_default(),
                )
            })
            .collect::<Vec<_>>();
        scores.sort_by(|a, b| b.1.total_cmp(&a.1));
        (scores[0].1 > 0.0 && scores[0].1 - scores[1].1 >= GAP).then(|| scores[0].0.to_owned())
    }
    #[cfg(feature = "corpus-pmi")]
    fn teacher_pmi(&self, _node: &Node) -> Option<String> {
        None
    }

    fn context_vote(&self, node: &Node, path: &GraphPath) -> Option<String> {
        let (left, right) = self.context_window(node);
        self.vote_for(
            node,
            &self.vote_prefix("!ctx2!", &node.query),
            &left,
            &right,
        )
        .or_else(|| {
            (!self.app_bucket.is_empty())
                .then(|| self.vote_for(node, &format!("!ctx2!{}!", node.query), &left, &right))
                .flatten()
        })
        .or_else(|| {
            let (skip_left, skip_right) = self.skip_window(node, path)?;
            self.vote_for(
                node,
                &self.vote_prefix("!ctx2!", &node.query),
                &skip_left,
                &skip_right,
            )
            .or_else(|| {
                self.vote_for(
                    node,
                    &self.vote_prefix("!skip2!", &node.query),
                    &skip_left,
                    &skip_right,
                )
            })
            .or_else(|| {
                (!self.app_bucket.is_empty())
                    .then(|| {
                        self.vote_for(
                            node,
                            &format!("!ctx2!{}!", node.query),
                            &skip_left,
                            &skip_right,
                        )
                    })
                    .flatten()
            })
        })
    }

    fn vote_prefix(&self, namespace: &str, query: &str) -> String {
        if self.app_bucket.is_empty() {
            format!("{namespace}{query}!")
        } else {
            format!("{namespace}{}!{query}!", self.app_bucket)
        }
    }

    fn vote_for(&self, node: &Node, prefix: &str, left: &str, right: &str) -> Option<String> {
        let mut votes = BTreeMap::new();
        let mut best = 0;
        let len = self.user.bigrams.len();
        for (index, row) in self.user.bigrams.iter().enumerate() {
            if !row.qstring.starts_with(prefix)
                || !node.unigrams.iter().any(|u| u.current == row.current)
            {
                continue;
            }
            let Some((l, r)) = row.previous.split_once('!') else {
                continue;
            };
            // Boundary corrections need the same neighbours, including empty sides.
            if node.span == 1 && (l != left || r != right) {
                continue;
            }
            let strength = if node.span >= 2 && l.is_empty() && r.is_empty() {
                1
            } else {
                let matched = usize::from(!left.is_empty() && l == left)
                    + usize::from(!right.is_empty() && r == right);
                if matched == 0 {
                    continue;
                }
                matched + 1
            };
            if strength < best {
                continue;
            }
            if strength > best {
                votes.clear();
                best = strength;
            }
            *votes.entry(row.current.as_str()).or_insert(0.) +=
                row.probability.clamp(0., 1000.) * phase_b::recency_factor(index, len);
        }
        let total: f64 = votes.values().sum();
        votes.into_iter().find_map(|(value, count)| {
            (count * 2. > total && (count >= 2. || node.span > 1)).then(|| value.to_owned())
        })
    }

    fn right_choices(&self, path: &GraphPath) -> HashMap<usize, String> {
        let mut choices = HashMap::new();
        if !self.phrase_context() {
            return choices;
        }
        let learned = self.user.bigrams.iter().any(|r| {
            r.qstring.starts_with("!right:")
                || r.qstring.starts_with("!ctx2!")
                || r.qstring.starts_with("!skip2!")
        });
        for (i, node) in self.nodes.iter().enumerate() {
            if node.overridden.is_some()
                || node.unigrams.is_empty()
                || is_special_query(&node.query)
            {
                continue;
            }
            if node.start == 0 || node.end() > self.len() + 1 {
                continue;
            }
            if let Some(choice) = self.follower(node).or_else(|| self.teacher_pmi(node)) {
                // Never split a correct longer segment just to give its suffix a bonus.
                let covered = path.iter().any(|(j, text, _)| {
                    let segment = &self.nodes[*j];
                    segment.start <= node.start
                        && segment.end() >= node.end()
                        && text
                            .chars()
                            .skip(node.start - segment.start)
                            .take(node.span)
                            .eq(choice.chars())
                });
                if !covered {
                    choices.insert(i, choice);
                }
            }
            if !learned {
                continue;
            }
            if let Some(choice) = self.context_vote(node, path) {
                choices.insert(i, choice);
                continue;
            }
            let Some((next, text, _)) = path
                .iter()
                .find(|(j, _, _)| self.nodes[*j].start == node.end())
            else {
                continue;
            };
            let query = format!("!right:{} {}", node.query, self.nodes[*next].query);
            if let Some(row) = self.user.bigrams.iter().find(|r| {
                r.qstring == query
                    && r.previous == *text
                    && node.unigrams.iter().any(|u| u.current == r.current)
            }) {
                choices.insert(i, row.current.clone());
            }
        }
        choices
    }

    fn update(&mut self) {
        fn walk(
            graph: &SmartGraph,
            at: usize,
            previous: &str,
            right: &HashMap<usize, String>,
            memo: &mut WalkMemo,
        ) -> GraphPath {
            let key = (at, previous.to_owned());
            if let Some(path) = memo.get(&key) {
                return path.clone();
            }
            let following: Vec<usize> = graph
                .nodes
                .iter()
                .enumerate()
                .filter(|(_, n)| n.start == at)
                .map(|(i, _)| i)
                .collect();
            let targets = if let Some(overridden) = following
                .iter()
                .find(|i| graph.nodes[**i].overridden.is_some())
            {
                vec![*overridden]
            } else {
                following
            };
            let mut best: Option<GraphPath> = None;
            for index in targets {
                let node = &graph.nodes[index];
                let (mut text, mut score) = node.best(previous, graph.unknown, graph.use_bigrams);
                if graph.phrase_context() {
                    if let Some(choice) = node.domain_choice(previous, &text) {
                        text = choice.to_owned();
                    }
                }
                // A matching learned predecessor already has ceiling score.
                if let Some(choice) = right.get(&index) {
                    if score < graph.maximum_probability {
                        text.clone_from(choice);
                        score = graph.maximum_probability;
                    }
                }
                // A dictionary hint cannot displace a manual or learned choice.
                if graph.use_bigrams
                    && !right.contains_key(&index)
                    && score < graph.maximum_probability
                {
                    if let Some(word) = graph.term_hint(node, previous) {
                        text = word.to_owned();
                        score = (score + 2.4).min(graph.maximum_probability);
                    }
                }
                if graph.phrase_context()
                    && node.overridden.is_none()
                    && !graph.has_cached_choice(node, &text)
                    && !right.contains_key(&index)
                    && score < graph.maximum_probability
                {
                    if let Some(word) = graph.session_choice(node, &text) {
                        text = word;
                    }
                }
                let mut tail = walk(graph, node.end(), &text, right, memo);
                let total = score + tail.first().map_or(0.0, |entry| entry.2);
                tail.insert(0, (index, text, total));
                if best.as_ref().is_none_or(|path| total > path[0].2) {
                    best = Some(tail);
                }
            }
            let path = best.unwrap_or_default();
            memo.insert(key, path.clone());
            path
        }
        let first = walk(self, 0, "", &HashMap::new(), &mut HashMap::new());
        let right = self.right_choices(&first);
        self.path = if right.is_empty() {
            first
        } else {
            walk(self, 0, "", &right, &mut HashMap::new())
        };
    }
    pub fn segments(&self) -> Vec<SmartSegment> {
        self.path
            .iter()
            .filter_map(|(index, text, score)| {
                let node = &self.nodes[*index];
                (node.start > 0 && node.start <= self.len()).then(|| SmartSegment {
                    start: node.start - 1,
                    span: node.span,
                    text: text.clone(),
                    score: *score,
                })
            })
            .collect()
    }
    pub fn text(&self) -> String {
        self.segments().into_iter().map(|s| s.text).collect()
    }
    /// Cover the reading at index, or collect nodes ending at index when
    /// cursor_at_end is enabled. Deduplicate text after longest-span ordering.
    pub fn candidates_at(&self, index: usize, cursor_at_end: bool) -> Vec<SmartCandidate> {
        self.candidates_at_with_scope(index, cursor_at_end, false)
    }

    pub(crate) fn single_character_candidates_at(
        &self,
        index: usize,
        cursor_at_end: bool,
    ) -> Vec<SmartCandidate> {
        self.candidates_at_with_scope(index, cursor_at_end, true)
    }

    fn candidates_at_with_scope(
        &self,
        index: usize,
        cursor_at_end: bool,
        single_character: bool,
    ) -> Vec<SmartCandidate> {
        if index > self.len() || (!cursor_at_end && index == self.len()) {
            return Vec::new();
        }
        let at = index + 1;
        let mut nodes: Vec<&Node> = self
            .nodes
            .iter()
            .filter(|node| {
                node.start > 0
                    && node.end() <= self.len() + 1
                    && (!single_character || node.span == 1)
                    && if cursor_at_end {
                        node.end() == at
                    } else {
                        node.start <= at && at < node.end()
                    }
            })
            .collect();
        nodes.sort_by_key(|node| std::cmp::Reverse(node.span));
        let mut seen = HashSet::new();
        let mut result = Vec::new();
        for node in nodes {
            for row in &node.unigrams {
                if (!single_character || row.current.chars().count() == 1)
                    && seen.insert(row.current.clone())
                {
                    result.push(SmartCandidate {
                        start: node.start - 1,
                        span: node.span,
                        text: row.current.clone(),
                        query: node.query.clone(),
                    });
                }
            }
        }
        // Align the list with the winning phrase at the requested boundary.
        // Promote a single character only with explicit, learned or mixed-term evidence.
        if self.phrase_context() && !single_character {
            for (i, text, _) in &self.path {
                let n = &self.nodes[*i];
                if n.start == 0 || n.start > self.len() {
                    continue;
                }
                if (n.span >= 2
                    || (n.span == 1
                        && result.first().is_some_and(|c| c.span > 1)
                        && (n.overridden.is_some()
                            || self.context_vote(n, &self.path).is_some()
                            || (n.start > 1
                                && Self::terms()
                                    .contains_key(self.ascii_prefix(n.start - 1).as_str())))))
                    && (if cursor_at_end {
                        n.end() == at
                    } else {
                        n.start == at
                    })
                {
                    if let Some(pos) = result
                        .iter()
                        .position(|c| c.start + 1 == n.start && c.span == n.span && c.text == *text)
                    {
                        result[..=pos].rotate_right(1);
                    }
                    break;
                }
            }
        }
        result
    }
    pub fn select(&mut self, candidate: &SmartCandidate) -> bool {
        self.select_with_learning(candidate, true)
    }

    pub(crate) fn select_with_learning(&mut self, candidate: &SmartCandidate, learn: bool) -> bool {
        let Some(start) = candidate.start.checked_add(1) else {
            return false;
        };
        let Some(index) = self.nodes.iter().position(|node| {
            node.start == start
                && node.span == candidate.span
                && node.query == candidate.query
                && node
                    .unigrams
                    .iter()
                    .any(|row| row.current == candidate.text)
        }) else {
            return false;
        };
        let in_path = self.path.iter().any(|(node, _, _)| *node == index);
        let phrase_merge = candidate.span >= 2 && !in_path;
        let first = self
            .path
            .iter()
            .find(|(node, _, _)| *node == index)
            .map(|(_, text, _)| text.clone())
            .or_else(|| {
                self.nodes[index]
                    .unigrams
                    .first()
                    .map(|row| row.current.clone())
            });
        // The first row may already be promoted by a prior explicit choice.
        // Reconfirming it should keep the learned preference, not erase it.
        let reconfirmed_preference =
            self.learning.candidate_overrides
                && self.user.overrides.iter().any(|saved| {
                    saved.qstring == candidate.query && saved.current == candidate.text
                });
        for node in &mut self.nodes {
            if node.start <= start && start < node.end() {
                node.overridden = None;
            }
        }
        self.nodes[index].overridden = Some(candidate.text.clone());
        self.update();
        let eligible = learn && !is_special_query(&candidate.query);
        let contextual = eligible
            && self.phrase_context()
            && (phrase_merge
                || (candidate.span >= 2 && self.nodes[index].unigrams.len() > 1)
                || self.nodes.iter().any(|other| {
                    other.span > 1
                        && other.start < self.nodes[index].end()
                        && other.end() > start
                        && (other.start != start || other.span != candidate.span)
                }))
            && !contains_bopomofo(&candidate.text);
        let mut scoped = false;
        if contextual {
            let (left, right) = self.context_window(&self.nodes[index]);
            let has_context = !right.is_empty() || (candidate.span >= 2 && !left.is_empty());
            scoped = has_context || phrase_merge;
            if has_context && left != "@unknown" {
                // One row per choice in the existing bounded Bigram cache.
                // Store a count only in this namespace, never in model rows.
                self.remember_context_vote("!ctx2!", candidate, &left, &right);
                if let Some(rejected) = first.as_deref().filter(|text| *text != candidate.text) {
                    self.penalize_context_vote("!ctx2!", candidate, rejected, &left, &right);
                }
                if let Some((skip_left, skip_right)) =
                    self.skip_window(&self.nodes[index], &self.path)
                {
                    if skip_left != "@unknown" {
                        self.remember_context_vote("!skip2!", candidate, &skip_left, &skip_right);
                        if let Some(rejected) =
                            first.as_deref().filter(|text| *text != candidate.text)
                        {
                            self.penalize_context_vote(
                                "!skip2!",
                                candidate,
                                rejected,
                                &skip_left,
                                &skip_right,
                            );
                        }
                    }
                }
            }
            if phrase_merge {
                // A multi-character dictionary phrase explicitly selected over a
                // competing split (e.g. 字+選 -> 自選) should stick in one choice
                // across apps and standalone re-entry without leaking in-path
                // homophone overrides across app buckets.
                let global_prefix = format!("!ctx2!{}!", candidate.query);
                self.remember_context_vote_with_prefix(&global_prefix, candidate, "", "");
            }
        }
        if eligible
            && !scoped
            && self.learning.candidate_overrides
            && !contains_bopomofo(&candidate.text)
        {
            if first.as_deref() == Some(candidate.text.as_str()) && !reconfirmed_preference {
                self.remember_override(&candidate.query, None);
            } else {
                self.remember_override(&candidate.query, Some(&candidate.text));
            }
        }
        if eligible && !scoped && self.learning.bigrams && self.use_bigrams {
            let previous = self.path.iter().find_map(|(index, text, _)| {
                let node = &self.nodes[*index];
                (node.start > 0 && node.end() == start).then(|| (node.query.clone(), text.clone()))
            });
            if let Some((query, text)) = previous {
                self.remember_bigram(Bigram {
                    qstring: format!("{query} {}", candidate.query),
                    previous: text,
                    current: candidate.text.clone(),
                    probability: self.maximum_probability,
                });
            }
        }
        true
    }
    /// Pop the first whole winning segment and freeze its winning successor
    /// before removing the left context, preserving the desktop handoff.
    pub fn shift(&mut self) -> Option<SmartSegment> {
        let position = self
            .path
            .iter()
            .position(|(i, _, _)| self.nodes[*i].start == 1)?;
        let (target_index, text, score) = self.path[position].clone();
        let target = self.nodes[target_index].clone();
        if let Some((next_index, chosen, _)) = self.path.get(position + 1) {
            let next = &mut self.nodes[*next_index];
            next.overridden = Some(chosen.clone());
        }
        let end = target.end();
        self.nodes.retain_mut(|node| {
            if node.start >= target.start && node.start < end {
                return false;
            }
            if node.start >= end {
                node.start -= target.span;
            }
            true
        });
        self.readings.drain(..target.span);
        self.sort_nodes();
        // Node indices in the previous path are invalid after the shift.
        self.path.clear();
        self.update();
        Some(SmartSegment {
            start: 0,
            span: target.span,
            text,
            score,
        })
    }
}
fn is_special_query(query: &str) -> bool {
    ["_punctuation_", "_passthru_", "_ctrl_"]
        .iter()
        .any(|prefix| query.starts_with(prefix))
}
fn contains_bopomofo(text: &str) -> bool {
    text.chars()
        .any(|ch| ('\u{3105}'..='\u{3129}').contains(&ch) || matches!(ch, 'ˊ' | 'ˇ' | 'ˋ' | '˙'))
}
// MandarinAlias.h is applied in source order: zB's later qA mapping wins.
fn reading_alias(reading: &str) -> Option<&'static str> {
    match reading {
        "F0" | "5_" | "u?" => Some("F0#"),
        "L_" | "=@" => Some("L_#"),
        "p?" | "<C" | "{J" => Some("p?#"),
        ":b" => Some(":b#"),
        "qA" | "zB" => Some("qA#"),
        "Cb" | "rq" => Some("Cb#"),
        "mJ" | "\\y" => Some("mJ#"),
        "4W" | "cf" => Some("4W#"),
        "cp" | "lq" => Some("cp#"),
        "N0" | "]O" => Some("N0#"),
        "OP" | "|U" => Some("OP#"),
        "k@" | "Zo" => Some("k@#"),
        "p1" | "PA" => Some("p1#"),
        "K_" | "ZR" => Some("K_#"),
        "gg" | "2P" => Some("gg#"),
        "Eb" | "L`" => Some("Eb#"),
        "R3" | "|?" => Some("R3#"),
        "r4" | "2T" => Some("r4#"),
        "tI" | "{@" => Some("tI#"),
        "RO" | "an" => Some("RO#"),
        "V>" | "6N" => Some("V>#"),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::bopomofo::{BopomofoLayout, BopomofoReading};
    use rusqlite::{params, Connection};
    use std::path::PathBuf;
    use std::sync::atomic::{AtomicU64, Ordering};

    struct TestModel {
        directory: PathBuf,
        path: PathBuf,
    }
    impl TestModel {
        fn new(
            unigrams: &[(&str, &str, f64, f64)],
            bigrams: &[(&str, &str, &str, f64)],
            external: &[(&str, &str)],
        ) -> Self {
            static NEXT: AtomicU64 = AtomicU64::new(0);
            let directory = loop {
                let id = NEXT.fetch_add(1, Ordering::Relaxed);
                let candidate = std::env::temp_dir()
                    .join(format!("guanyinma-walker-{}-{id}", std::process::id()));
                match std::fs::create_dir(&candidate) {
                    Ok(()) => break candidate,
                    Err(error) if error.kind() == std::io::ErrorKind::AlreadyExists => continue,
                    Err(error) => panic!("{error}"),
                }
            };
            let path = directory.join("model.db");
            let db = Connection::open(&path).unwrap();
            db.execute_batch(
                r#"
                CREATE TABLE unigrams(qstring,current,probability,backoff);
                CREATE TABLE bigrams(qstring,previous,current,probability);
                CREATE TABLE "Mandarin-bpmf-cin"(key,value);
                CREATE TABLE "Generic-cj-cin"(key,value);
                CREATE TABLE "Generic-simplex-cin"(key,value);
                INSERT INTO unigrams VALUES ('*','',-99,0),('!','',0,0),('$','',0,0);
            "#,
            )
            .unwrap();
            for &(q, text, probability, backoff) in unigrams {
                db.execute(
                    "INSERT INTO unigrams VALUES(?1,?2,?3,?4)",
                    params![q, text, probability, backoff],
                )
                .unwrap();
            }
            for &(q, previous, current, probability) in bigrams {
                db.execute(
                    "INSERT INTO bigrams VALUES(?1,?2,?3,?4)",
                    params![q, previous, current, probability],
                )
                .unwrap();
            }
            for &(q, text) in external {
                db.execute(
                    "INSERT INTO \"Mandarin-bpmf-cin\" VALUES(?1,?2)",
                    params![q, text],
                )
                .unwrap();
            }
            Self { directory, path }
        }
        fn open(&self) -> ModelDatabase {
            ModelDatabase::open(&self.path).unwrap()
        }
    }
    impl Drop for TestModel {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.directory);
        }
    }
    fn qstring(keys: &str) -> String {
        let mut reading = BopomofoReading::new(BopomofoLayout::Standard);
        for key in keys.chars() {
            assert!(reading.combine(key));
        }
        reading.query_key()
    }
    fn shared_model() -> ModelDatabase {
        ModelDatabase::open(crate::test_support::model_path()).unwrap()
    }
    fn insert(graph: &mut SmartGraph, db: &ModelDatabase, q: &str) {
        assert!(graph.insert(db, graph.len(), q).unwrap());
    }

    #[test]
    fn stable_probability_order_appends_external_fallback_without_truncation() {
        let fixture = TestModel::new(
            &[
                ("a", "低", -3., 0.),
                ("a", "同分先", -1., 0.),
                ("a", "同分後", -1., 0.),
            ],
            &[],
            &[
                ("a", "同分後"),
                ("a", "外部先"),
                ("a", "外部後"),
                ("a", "外部先"),
            ],
        );
        let db = fixture.open();
        let mut graph = SmartGraph::new();
        insert(&mut graph, &db, "a");
        let candidates = graph.candidates_at(0, false);
        assert_eq!(
            candidates
                .iter()
                .map(|c| c.text.as_str())
                .collect::<Vec<_>>(),
            ["同分先", "同分後", "低", "外部先", "外部後"]
        );
        assert_eq!(graph.text(), "同分先");
        assert_eq!(graph.unknown, (-99., 0.));
        assert_eq!(graph.segments()[0].score, -1.);
    }

    #[test]
    fn frontend_filter_applies_to_model_custom_bigram_and_cached_graph_rows() {
        use std::sync::atomic::AtomicUsize;
        use std::sync::Arc;
        let fixture = TestModel::new(
            &[
                ("a", "甲", -1., 0.),
                ("b", "乙", -2., 0.),
                ("b", "缺字", -0.5, 0.),
            ],
            &[("a b", "甲", "缺字", 20.), ("a b", "甲", "異", 10.)],
            &[("b", "外部"), ("b", "缺字")],
        );
        let db = fixture.open();
        let calls = Arc::new(AtomicUsize::new(0));
        let counted = calls.clone();
        let filter = CandidateFilter::new(move |text| {
            counted.fetch_add(1, Ordering::Relaxed);
            !text.contains("缺字")
        });
        let mut graph = SmartGraph::with_candidate_filter(filter);
        let data = UserSnapshot {
            phrases: vec![Unigram {
                qstring: "b".into(),
                current: "自訂缺字".into(),
                probability: 30.,
                backoff: 0.,
            }],
            overrides: vec![CandidateOverride {
                qstring: "b".into(),
                current: "缺字".into(),
            }],
            bigrams: vec![Bigram {
                qstring: "a b".into(),
                previous: "甲".into(),
                current: "缺字".into(),
                probability: 40.,
            }],
            ..UserSnapshot::default()
        };
        graph
            .set_user_data(
                &db,
                &data,
                LearningOptions {
                    user_phrases: true,
                    candidate_overrides: true,
                    bigrams: true,
                    ..LearningOptions::default()
                },
            )
            .unwrap();
        insert(&mut graph, &db, "a");
        insert(&mut graph, &db, "b");
        assert_eq!(graph.text(), "甲異");
        assert_eq!(
            graph
                .candidates_at(1, false)
                .iter()
                .map(|row| row.text.as_str())
                .collect::<Vec<_>>(),
            ["乙", "外部"]
        );
        assert!(graph
            .unigrams
            .values
            .values()
            .flatten()
            .all(|row| !row.current.contains("缺字")));
        assert!(graph
            .bigrams
            .values
            .values()
            .flatten()
            .all(|row| !row.current.contains("缺字")));
        assert_eq!(graph.unknown, (-99., 0.));
        let first_calls = calls.load(Ordering::Relaxed);
        graph.clear();
        insert(&mut graph, &db, "a");
        insert(&mut graph, &db, "b");
        assert_eq!(graph.text(), "甲異");
        assert_eq!(calls.load(Ordering::Relaxed), first_calls + 2);
        // The extra calls reject persisted override/Bigram entries; neither
        // query cache reintroduces rejected model/custom rows after clear().
        assert!(graph.drain_user_changes().is_empty());
        let mut unfiltered = SmartGraph::new();
        insert(&mut unfiltered, &db, "b");
        assert_eq!(unfiltered.text(), "缺字");
    }

    #[test]
    fn frontend_filter_can_reject_every_visible_smart_row_without_losing_sentinels() {
        let fixture = TestModel::new(&[("a", "甲", -1., 0.)], &[], &[]);
        let db = fixture.open();
        let mut graph = SmartGraph::with_candidate_filter(CandidateFilter::new(|_| false));
        assert!(!graph.insert(&db, 0, "a").unwrap());
        assert!(graph.is_empty());
        assert!(graph
            .find_unigrams(&db, "!")
            .unwrap()
            .iter()
            .any(|row| row.current.is_empty()));
        assert!(graph
            .find_unigrams(&db, "$")
            .unwrap()
            .iter()
            .any(|row| row.current.is_empty()));
        assert_eq!(graph.unknown, (-99., 0.));
    }

    #[test]
    fn node_uses_strict_bigram_comparison_and_previous_backoff() {
        let fixture = TestModel::new(
            &[
                ("a", "甲", -1., -5.),
                ("b", "乙", -2., 0.),
                ("b", "異", -3., 0.),
            ],
            &[("a b", "甲", "異", -7.)],
            &[],
        );
        let db = fixture.open();
        let mut graph = SmartGraph::new();
        insert(&mut graph, &db, "a");
        insert(&mut graph, &db, "b");
        // -2 + -5 ties the bigram: the unigram remains preferred.
        assert_eq!(graph.text(), "甲乙");
        let node = graph
            .nodes
            .iter()
            .find(|n| n.start == 2 && n.query == "b")
            .unwrap();
        assert_eq!(node.best("甲", graph.unknown, true), ("乙".into(), -7.));
        assert_eq!(
            node.best("缺少前文", graph.unknown, true),
            ("乙".into(), -2.)
        );
        let mut stronger = node.clone();
        stronger
            .bigrams
            .insert("甲".into(), vec![("異".into(), -6.99)]);
        assert_eq!(
            stronger.best("甲", graph.unknown, true),
            ("異".into(), -6.99)
        );
        stronger.unigrams.clear();
        stronger.bigrams.clear();
        assert_eq!(stronger.best("甲", graph.unknown, true), ("".into(), -104.));
    }

    #[test]
    fn global_segmentation_and_manual_override_keep_the_canonical_node_choices() {
        let fixture = TestModel::new(
            &[
                ("a", "甲", -4., 0.),
                ("a", "假", -5., 0.),
                ("b", "乙", -4., 0.),
                ("ab", "甲乙", -2., 0.),
            ],
            &[],
            &[],
        );
        let db = fixture.open();
        let mut graph = SmartGraph::new();
        insert(&mut graph, &db, "a");
        insert(&mut graph, &db, "b");
        assert_eq!(graph.text(), "甲乙");
        assert_eq!(
            graph.segments().iter().map(|s| s.span).collect::<Vec<_>>(),
            [2]
        );
        let candidates = graph.candidates_at(0, false);
        assert_eq!(
            candidates
                .iter()
                .map(|c| c.text.as_str())
                .collect::<Vec<_>>(),
            ["甲乙", "甲", "假"]
        );
        assert_eq!(candidates[0].span, 2);
        assert_eq!(graph.candidates_at(2, true)[0], candidates[0]);
        assert!(graph.candidates_at(2, false).is_empty());
        let chosen = candidates.iter().find(|c| c.text == "假").unwrap();
        assert!(graph.select(chosen));
        assert_eq!(graph.text(), "假乙");
        assert_eq!(
            graph.segments().iter().map(|s| s.span).collect::<Vec<_>>(),
            [1, 1]
        );
        assert!(graph.select(&candidates[0]));
        assert_eq!(graph.text(), "甲乙");
        assert!(!graph.select(&SmartCandidate {
            text: "偽造".into(),
            ..candidates[0].clone()
        }));
        assert_eq!(graph.text(), "甲乙");
    }

    #[test]
    fn segmentation_ties_keep_shorter_first_node_and_build_uses_first_predecessor() {
        let fixture = TestModel::new(
            &[
                ("a", "甲", -1., 0.),
                ("b", "乙", -1., 0.),
                ("ab", "甲乙", -2., 0.),
                ("c", "丙", -1., 0.),
                ("c", "另", -2., 0.),
            ],
            &[("b c", "乙", "另", 10.)],
            &[],
        );
        let db = fixture.open();
        let mut graph = SmartGraph::new();
        insert(&mut graph, &db, "a");
        insert(&mut graph, &db, "b");
        assert_eq!(
            graph.segments().iter().map(|s| s.span).collect::<Vec<_>>(),
            [1, 1]
        );
        insert(&mut graph, &db, "c");
        // At c the preceding ab node sorts before b. Only its scoring data
        // survives NodeSet insertion; using b's unrelated Bigram would differ.
        assert_eq!(graph.text(), "甲乙丙");
    }

    #[test]
    fn aliases_apply_only_to_first_block_and_keep_distinct_query_nodes() {
        assert_eq!(reading_alias("zB"), Some("qA#"));
        let fixture = TestModel::new(
            &[
                ("F0", "原", -3., 0.),
                ("F0#", "別", -2., 0.),
                ("F0#F0", "別原", -1., 0.),
                ("F0F0#", "錯誤後別", 10., 0.),
            ],
            &[],
            &[],
        );
        let db = fixture.open();
        let mut graph = SmartGraph::new();
        insert(&mut graph, &db, "F0");
        insert(&mut graph, &db, "F0");
        assert_eq!(graph.text(), "別原");
        assert!(graph.nodes.iter().any(|n| n.query == "F0#F0"));
        assert!(!graph.nodes.iter().any(|n| n.query == "F0F0#"));
        let candidates = graph.candidates_at(0, false);
        assert_eq!(
            candidates
                .iter()
                .map(|c| c.text.as_str())
                .collect::<Vec<_>>(),
            ["別原", "原", "別"]
        );
    }

    #[test]
    fn insert_delete_and_shift_preserve_overrides_and_context_handoff() {
        let fixture = TestModel::new(
            &[
                ("a", "甲", -1., 0.),
                ("b", "乙", -1., 0.),
                ("b", "異", -2., 0.),
                ("c", "丙", -1., 0.),
            ],
            &[("a b", "甲", "異", 0.)],
            &[],
        );
        let db = fixture.open();
        let mut graph = SmartGraph::new();
        for q in ["a", "b", "c"] {
            insert(&mut graph, &db, q);
        }
        assert_eq!(graph.text(), "甲異丙");
        let first = graph.shift().unwrap();
        assert_eq!((first.text.as_str(), first.span), ("甲", 1));
        assert_eq!(graph.text(), "異丙");
        insert(&mut graph, &db, "c");
        assert_eq!(graph.text(), "異丙丙");
        assert!(graph.remove(&db, 2).unwrap());
        // Removing a nearby reading invalidates its neighboring overridden
        // node, so the unconditioned unigram is restored.
        assert_eq!(graph.text(), "乙丙");
        assert!(!graph.insert(&db, 10, "a").unwrap());
        assert!(!graph.insert(&db, 0, "not-present").unwrap());
        assert!(!graph.remove(&db, 20).unwrap());
        graph.clear();
        assert!(graph.is_empty());
        assert!(graph.shift().is_none());
        assert!(graph.segments().is_empty());
    }

    #[test]
    fn passthru_text_uses_unknown_scores_and_does_not_form_multi_block_phrases() {
        let fixture = TestModel::new(&[], &[], &[]);
        let db = fixture.open();
        let mut graph = SmartGraph::new();
        for q in ["_passthru_a ", "_passthru_space ", "_passthru_字 "] {
            assert!(graph.is_in_dictionary(&db, q).unwrap());
            insert(&mut graph, &db, q);
        }
        assert_eq!(graph.text(), "a 字");
        assert_eq!(
            graph.segments().iter().map(|s| s.span).collect::<Vec<_>>(),
            [1, 1, 1]
        );
        assert!(!graph
            .is_in_dictionary(&db, "_passthru_a _passthru_b ")
            .unwrap());
        assert!(!graph.is_in_dictionary(&db, "_passthru_a").unwrap());
    }

    #[test]
    fn shared_model_has_complete_canonical_candidates_and_phrase_spans() {
        let db = shared_model();
        let mut graph = SmartGraph::new();
        insert(&mut graph, &db, &qstring("g4"));
        assert_eq!(graph.text(), "是");
        let values = graph.candidates_at(0, false);
        assert_eq!(values.len(), 368);
        assert_eq!(
            values
                .iter()
                .take(20)
                .map(|c| c.text.as_str())
                .collect::<Vec<_>>(),
            [
                "是", "事", "市", "式", "視", "世", "士", "試", "勢", "室", "識", "示", "釋", "氏",
                "飾", "適", "逝", "誓", "仕", "侍"
            ]
        );
        graph.clear();
        insert(&mut graph, &db, &qstring("su3"));
        insert(&mut graph, &db, &qstring("cl3"));
        assert_eq!(graph.text(), "你好");
        let values = graph.candidates_at(0, false);
        assert_eq!(values.len(), 87);
        assert_eq!(
            values
                .iter()
                .take(7)
                .map(|c| c.text.as_str())
                .collect::<Vec<_>>(),
            ["你好", "妳好", "你", "妳", "擬", "旎", "薿"]
        );
        assert_eq!((values[0].start, values[0].span), (0, 2));
        let chosen = values.iter().find(|c| c.text == "妳好").unwrap();
        assert!(graph.select(chosen));
        assert_eq!(graph.text(), "妳好");
    }
    #[test]
    fn maximum_phrase_span_is_eight_and_positions_reject_forged_candidates() {
        let fixture = TestModel::new(
            &[
                ("a", "甲", -1., 0.),
                ("aaaaaaaa", "八字", -0.5, 0.),
                ("aaaaaaaaa", "九字", 10., 0.),
            ],
            &[],
            &[],
        );
        let db = fixture.open();
        let mut graph = SmartGraph::new();
        for _ in 0..9 {
            insert(&mut graph, &db, "a");
        }
        assert_eq!(graph.len(), 9);
        assert!(!graph.nodes.iter().any(|node| node.span > 8));
        assert!(graph.segments().iter().any(|segment| segment.span == 8));
        let candidates = graph.candidates_at(0, false);
        assert_eq!(candidates[0].text, "八字");
        assert!(!candidates.iter().any(|candidate| candidate.text == "九字"));
        assert!(!graph.select(&SmartCandidate {
            start: usize::MAX,
            ..candidates[0].clone()
        }));
        assert_eq!(graph.len(), 9);
    }

    #[test]
    fn failed_insert_and_delete_restore_readings_nodes_overrides_and_text() {
        let fixture = TestModel::new(
            &[
                ("a", "甲", -1., 0.),
                ("a", "假", -2., 0.),
                ("b", "乙", -1., 0.),
                ("c", "丙", -1., 0.),
            ],
            &[],
            &[],
        );
        let writer = Connection::open(&fixture.path).unwrap();
        writer
            .execute("INSERT INTO bigrams VALUES('a b','甲','乙','invalid')", [])
            .unwrap();
        let db = fixture.open();
        let mut graph = SmartGraph::new();
        insert(&mut graph, &db, "a");
        let choice = graph
            .candidates_at(0, false)
            .into_iter()
            .find(|c| c.text == "假")
            .unwrap();
        assert!(graph.select(&choice));
        let before = graph.candidates_at(0, false);
        assert!(matches!(
            graph.insert(&db, 1, "b"),
            Err(DatabaseError::InvalidData(_))
        ));
        assert_eq!(graph.readings(), ["a"]);
        assert_eq!(graph.text(), "假");
        assert_eq!(graph.candidates_at(0, false), before);

        writer.execute("DELETE FROM bigrams", []).unwrap();
        // New graph avoids retaining cached rows from a different model state.
        // Ordinary sessions never mutate their borrowed readonly source.
        let mut graph = SmartGraph::new();
        for q in ["a", "b", "c"] {
            insert(&mut graph, &db, q);
        }
        writer
            .execute("INSERT INTO bigrams VALUES('a c','甲','丙','invalid')", [])
            .unwrap();
        let before_text = graph.text();
        let before = graph.candidates_at(0, false);
        assert!(matches!(
            graph.remove(&db, 1),
            Err(DatabaseError::InvalidData(_))
        ));
        assert_eq!(graph.readings(), ["a", "b", "c"]);
        assert_eq!(graph.text(), before_text);
        assert_eq!(graph.candidates_at(0, false), before);
    }
    #[test]
    fn context_switch_rewalks_without_queries_and_retains_manual_overrides() {
        let fixture = TestModel::new(
            &[
                ("a", "甲", -1., -5.),
                ("b", "乙", -2., 0.),
                ("b", "異", -3., 0.),
            ],
            &[("a b", "甲", "異", -1.)],
            &[],
        );
        let db = fixture.open();
        let mut graph = SmartGraph::new();
        insert(&mut graph, &db, "a");
        insert(&mut graph, &db, "b");
        assert_eq!(graph.text(), "甲異");
        let readings = graph.readings().to_vec();
        let candidates = graph.candidates_at(1, false);
        let cache_counts = (graph.unigrams.values.len(), graph.bigrams.values.len());
        // Pure runtime changes need no connection and keep the cached model.
        drop(db);
        graph.set_use_bigrams(false);
        assert_eq!(graph.text(), "甲乙");
        assert_eq!(graph.readings(), readings);
        assert_eq!(graph.candidates_at(1, false), candidates);
        assert_eq!(
            (graph.unigrams.values.len(), graph.bigrams.values.len()),
            cache_counts
        );
        let without_context = graph.segments();
        graph.set_use_bigrams(false);
        assert_eq!(graph.segments(), without_context);
        graph.set_use_bigrams(true);
        assert_eq!(graph.text(), "甲異");
        graph.set_use_bigrams(false);
        let alternate = candidates
            .iter()
            .find(|candidate| candidate.text == "異")
            .unwrap();
        assert!(graph.select(alternate));
        assert_eq!(graph.text(), "甲異");
        graph.set_use_bigrams(true);
        graph.set_use_bigrams(false);
        assert_eq!(graph.text(), "甲異");
        assert_eq!(graph.readings(), readings);
        graph.clear();
        assert!(!graph.use_bigrams);
        assert!(graph.is_empty());
    }

    #[test]
    fn context_switch_removes_previous_backoff_from_unigram_only_segmentation() {
        let fixture = TestModel::new(
            &[
                ("a", "甲", -1., -10.),
                ("b", "乙", -1., 0.),
                ("ab", "詞", -4., 0.),
            ],
            &[],
            &[],
        );
        let db = fixture.open();
        let mut graph = SmartGraph::new();
        insert(&mut graph, &db, "a");
        insert(&mut graph, &db, "b");
        // There are no Bigrams: the previous-word backoff alone changes the
        // winning segmentation, so merely bypassing Bigram lookup is wrong.
        assert_eq!(graph.text(), "詞");
        let candidates = graph.candidates_at(0, false);
        graph.set_use_bigrams(false);
        assert_eq!(graph.text(), "甲乙");
        assert_eq!(
            graph.segments().iter().map(|s| s.span).collect::<Vec<_>>(),
            [1, 1]
        );
        assert_eq!(graph.candidates_at(0, false), candidates);
        graph.set_use_bigrams(true);
        assert_eq!(graph.text(), "詞");
        assert_eq!(graph.segments()[0].span, 2);
    }

    #[test]
    fn shared_model_phrase_completion_and_context_switch_preserve_readings() {
        let db = shared_model();
        let mut graph = SmartGraph::new();
        for keys in ["fu/3", "ru84", "ul4", "fm4", "s83"] {
            insert(&mut graph, &db, &qstring(keys));
        }
        // The following syllable completes 哪裡; the prefix alone need not choose 哪.
        insert(&mut graph, &db, &qstring("xu3"));
        assert_eq!(graph.text(), "請假要去哪裡");
        let readings = graph.readings().to_vec();
        let candidates = graph.candidates_at(4, false);
        graph.set_use_bigrams(false);
        assert_eq!(graph.text(), "請假要去哪裡");
        assert_eq!(graph.readings(), readings);
        assert_eq!(graph.candidates_at(4, false), candidates);
        graph.set_use_bigrams(true);
        assert_eq!(graph.text(), "請假要去哪裡");
    }
    fn learned_options() -> LearningOptions {
        LearningOptions {
            candidate_overrides: true,
            bigrams: true,
            ..LearningOptions::default()
        }
    }
    #[test]
    fn bounded_paths_respect_choices_and_preserve_long_segments() {
        let fixture = TestModel::new(
            &[
                ("a", "甲", -1., 0.),
                ("a", "假", -1.2, 0.),
                ("b", "乙", -2., 0.),
                ("c", "丙", -2., 0.),
                ("abc", "甲乙丙", -1., 0.),
            ],
            &[],
            &[],
        );
        let db = fixture.open();
        let mut graph = SmartGraph::new();
        graph
            .set_user_data(&db, &UserSnapshot::default(), learned_options())
            .unwrap();
        insert(&mut graph, &db, "a");
        let list = graph.nbest(0);
        assert_eq!(list.paths.len(), 2);
        assert!(list.margin.unwrap() > 0. && list.ambiguous);
        assert_eq!(list.fuse(&[(0, -2.), (1, 0.)], 0.5), 1);
        assert_eq!(list.fuse(&[(1, 0.), (0, -2.)], 0.5), 1);
        assert_eq!(list.fuse(&[(0, -2.), (0, 0.)], 0.5), 0);
        assert_eq!(list.fuse(&[(0, f64::NAN), (1, 0.)], 0.5), 0);
        for q in ["b", "c"] {
            insert(&mut graph, &db, q);
        }
        assert!(graph
            .nbest(5)
            .paths
            .iter()
            .all(|p| p.segments.len() == 1 && p.segments[0].span == 3));
        let selected = graph
            .candidates_at(0, false)
            .into_iter()
            .find(|x| x.text == "假")
            .unwrap();
        graph.select(&selected);
        let locked = graph.nbest(5);
        assert!(locked.protected);
        assert!(locked.paths[0].text.starts_with("假"));
        assert_eq!(locked.fuse(&[(0, -99.), (1, 0.)], 0.5), 0);
    }

    #[test]
    fn lexicon_supplement_raises_low_homophones_without_passing_the_leader() {
        let rows: Vec<_> = include_str!("lexicon-supplement.tsv")
            .lines()
            .map(|line| {
                let mut fields = line.split('\t');
                (
                    fields.next().unwrap(),
                    fields.next().unwrap(),
                    fields.next().unwrap().parse::<f64>().unwrap(),
                )
            })
            .collect();
        let trial = rows
            .iter()
            .find(|(_, word, _)| *word == "試場")
            .expect("試場 floor");
        let market = -3.624951145284176;
        assert!(trial.2 < market);
        assert!(trial.2 > -6.2408203001382745);
        assert!(rows.iter().any(|(_, word, _)| *word == "配息"));
    }

    #[test]
    fn nbest_keeps_earlier_homophones_when_later_words_vary() {
        let fixture = TestModel::new(
            &[
                ("a", "市", -1., 0.),
                ("a", "試", -2.2, 0.),
                ("b", "場", -1., 0.),
                ("ab", "市場", -1.1, 0.),
                ("ab", "試場", -2.4, 0.),
                ("c", "很", -1., 0.),
                ("d", "緊", -1., 0.),
                ("d", "僅", -1.02, 0.),
                ("d", "今", -1.03, 0.),
                ("d", "金", -1.04, 0.),
                ("e", "張", -1., 0.),
                ("de", "緊張", -1.05, 0.),
            ],
            &[],
            &[],
        );
        let db = fixture.open();
        let mut graph = SmartGraph::new();
        graph
            .set_user_data(&db, &UserSnapshot::default(), learned_options())
            .unwrap();
        for q in ["a", "b", "c", "d", "e"] {
            insert(&mut graph, &db, q);
        }
        let list = graph.nbest(3);
        assert_eq!(list.paths[0].text, graph.text());
        assert!(
            list.paths.iter().any(|p| p.text.contains("試場")),
            "{:?}",
            list.paths.iter().map(|p| &p.text).collect::<Vec<_>>()
        );
    }

    #[test]
    fn right_context_breaks_an_ambiguous_pair_without_replacing_manual_choices() {
        let fixture = TestModel::new(
            &[
                ("a", "城", -5., 0.),
                ("b", "市", -5., 0.),
                ("ab", "城市", -2., 0.),
                ("ab", "程式", -3., 0.),
                ("c", "語", -5., 0.),
                ("d", "法", -5., 0.),
                ("cd", "語法", -2., 0.),
            ],
            &[],
            &[],
        );
        let db = fixture.open();
        let mut graph = SmartGraph::new();
        graph
            .set_user_data(&db, &UserSnapshot::default(), learned_options())
            .unwrap();
        for q in ["a", "b", "c", "d"] {
            insert(&mut graph, &db, q);
        }
        assert_eq!(graph.text(), "程式語法");
        let options = graph.candidates_at(0, false);
        assert_eq!(options[0].text, "程式");
        assert!(graph.select(options.iter().find(|x| x.text == "城市").unwrap()));
        assert_eq!(graph.text(), "城市語法");
    }

    #[test]
    fn repeated_boundary_correction_beats_competing_phrase_after_reload() {
        let fixture = TestModel::new(
            &[
                ("a", "線", -2., 0.),
                ("b", "出", -3., 0.),
                ("ab", "現出", -4., 0.),
            ],
            &[],
            &[],
        );
        let db = fixture.open();
        let mut data = UserSnapshot::default();
        for expected in ["現出", "現出", "線出"] {
            let mut graph = SmartGraph::new();
            graph.set_user_data(&db, &data, learned_options()).unwrap();
            for q in ["a", "b"] {
                insert(&mut graph, &db, q);
            }
            assert_eq!(graph.text(), expected);
            let choice = graph
                .candidates_at(0, false)
                .into_iter()
                .find(|c| c.text == "線")
                .unwrap();
            assert!(graph.select(&choice));
            data.bigrams = graph.user.bigrams.clone();
            assert!(graph.user.overrides.is_empty());
        }
        let mut graph = SmartGraph::new();
        graph.set_user_data(&db, &data, learned_options()).unwrap();
        for q in ["_passthru_x ", "a", "b"] {
            insert(&mut graph, &db, q);
        }
        assert_eq!(graph.text(), "x現出");
    }

    #[test]
    fn joint_context_keeps_votes_across_reloads_and_respects_manual_choices() {
        let fixture = TestModel::new(
            &[
                ("a", "談", -1., 0.),
                ("b", "市", -5., 0.),
                ("c", "場", -5., 0.),
                ("bc", "市場", -2., 0.),
                ("bc", "市長", -3., 0.),
                ("d", "行情", -1., 0.),
                ("e", "選舉", -1., 0.),
            ],
            &[],
            &[],
        );
        let db = fixture.open();
        let mut graph = SmartGraph::new();
        let mut data = UserSnapshot::default();
        for (suffix, choice) in [("e", "市長"), ("e", "市長"), ("e", "市場"), ("d", "市場")]
        {
            graph.clear();
            graph.set_user_data(&db, &data, learned_options()).unwrap();
            for q in ["a", "b", "c", suffix] {
                insert(&mut graph, &db, q);
            }
            let candidate = graph
                .candidates_at(1, false)
                .into_iter()
                .find(|c| c.text == choice)
                .unwrap();
            assert!(graph.select(&candidate));
            assert!(graph.text().contains(choice));
            data.bigrams = graph.user.bigrams.clone();
        }
        assert_eq!(data.bigrams.len(), 3);
        for (suffix, expected) in [("e", "市長"), ("d", "市場")] {
            let mut fresh = SmartGraph::new();
            fresh.set_user_data(&db, &data, learned_options()).unwrap();
            for q in ["a", "b", "c", suffix] {
                insert(&mut fresh, &db, q);
            }
            assert!(fresh.text().contains(expected));
            fresh.set_use_bigrams(false);
            assert!(fresh.text().contains("市場"));
        }
    }

    #[test]
    fn cached_preference_keeps_original_scores_and_suppresses_the_alias_node() {
        let fixture = TestModel::new(
            &[
                ("F0", "原", -1., 0.),
                ("F0", "選", -3., 0.),
                ("F0#", "別", -0.1, 0.),
            ],
            &[("! F0", "", "原", -0.5)],
            &[],
        );
        let db = fixture.open();
        let data = UserSnapshot {
            overrides: vec![CandidateOverride {
                qstring: "F0".into(),
                current: "選".into(),
            }],
            ..UserSnapshot::default()
        };
        let mut graph = SmartGraph::new();
        graph.set_user_data(&db, &data, learned_options()).unwrap();
        insert(&mut graph, &db, "F0");
        assert_eq!(graph.text(), "選");
        assert_eq!(graph.candidates_at(0, false)[0].text, "選");
        let node = graph.nodes.iter().find(|n| n.query == "F0").unwrap();
        assert_eq!(node.unigrams[0].probability, -3.);
        assert_eq!(node.bigrams[""][0], ("選".into(), -0.5));
        assert!(node.overridden.is_none());
        assert!(!graph.nodes.iter().any(|n| n.query == "F0#"));
        assert!(graph.drain_user_changes().is_empty());
    }
    #[test]
    fn explicit_learning_reuses_and_retains_the_current_first_candidate_not_the_formal_first() {
        let fixture = TestModel::new(&[("a", "甲", -1., 0.), ("a", "假", -3., 0.)], &[], &[]);
        let db = fixture.open();
        let mut graph = SmartGraph::new();
        graph
            .set_user_data(&db, &UserSnapshot::default(), learned_options())
            .unwrap();
        insert(&mut graph, &db, "a");
        let chosen = graph.candidates_at(0, false)[1].clone();
        assert!(graph.select(&chosen));
        assert_eq!(
            graph.drain_user_changes(),
            [UserChange::SetOverride {
                qstring: "a".into(),
                current: Some("假".into())
            }]
        );
        // Acknowledging our own write must not alter the existing node order.
        let mut acknowledged = graph.user.clone();
        acknowledged.revision += 1;
        graph
            .set_user_data(&db, &acknowledged, learned_options())
            .unwrap();
        assert_eq!(graph.candidates_at(0, false)[0].text, "甲");
        graph.clear();
        insert(&mut graph, &db, "a");
        assert_eq!(graph.text(), "假");
        let first = graph.candidates_at(0, false)[0].clone();
        assert_eq!(first.text, "假");
        assert!(graph.select(&first));
        // Reconfirming a learned first candidate retains the preference;
        // it does not erase it back to the formal model order.
        assert_eq!(
            graph.drain_user_changes(),
            [UserChange::SetOverride {
                qstring: "a".into(),
                current: Some("假".into())
            }]
        );
        graph.clear();
        insert(&mut graph, &db, "a");
        assert_eq!(graph.text(), "假");

        // Selecting the original formal first while a learned value is first
        // stores that text; it is not treated as removing the preference.
        let data = UserSnapshot {
            overrides: vec![CandidateOverride {
                qstring: "a".into(),
                current: "假".into(),
            }],
            ..UserSnapshot::default()
        };
        graph.clear();
        graph.set_user_data(&db, &data, learned_options()).unwrap();
        insert(&mut graph, &db, "a");
        let original = graph
            .candidates_at(0, false)
            .into_iter()
            .find(|c| c.text == "甲")
            .unwrap();
        assert!(graph.select(&original));
        assert_eq!(
            graph.drain_user_changes(),
            [UserChange::SetOverride {
                qstring: "a".into(),
                current: Some("甲".into())
            }]
        );
    }
    #[test]
    fn explicit_adjacent_selection_replaces_model_bigrams_and_default_walks_never_learn() {
        let fixture = TestModel::new(
            &[
                ("a", "甲", -1., 0.),
                ("b", "乙", -2., 0.),
                ("b", "異", -3., 0.),
            ],
            &[("a b", "甲", "乙", -0.1), ("a b", "別", "乙", -0.2)],
            &[],
        );
        let db = fixture.open();
        let mut graph = SmartGraph::new();
        graph
            .set_user_data(
                &db,
                &UserSnapshot::default(),
                LearningOptions {
                    bigrams: true,
                    ..LearningOptions::default()
                },
            )
            .unwrap();
        insert(&mut graph, &db, "a");
        insert(&mut graph, &db, "b");
        assert_eq!(graph.text(), "甲乙");
        assert!(graph.drain_user_changes().is_empty());
        let chosen = graph
            .candidates_at(1, false)
            .into_iter()
            .find(|c| c.text == "異")
            .unwrap();
        assert!(graph.select(&chosen));
        let expected = Bigram {
            qstring: "a b".into(),
            previous: "甲".into(),
            current: "異".into(),
            probability: -0.0000001,
        };
        assert_eq!(
            graph.drain_user_changes(),
            [UserChange::SetBigram(expected.clone())]
        );
        assert_eq!(graph.find_bigrams(&db, "a b").unwrap(), [expected]);
        graph.clear();
        insert(&mut graph, &db, "a");
        insert(&mut graph, &db, "b");
        assert_eq!(graph.text(), "甲異");
        assert!(graph.drain_user_changes().is_empty());
        graph.shift();
        assert!(graph.drain_user_changes().is_empty());
    }
    #[test]
    fn disabled_context_and_special_targets_do_not_record_adjacent_learning() {
        let fixture = TestModel::new(
            &[
                ("a", "甲", -1., 0.),
                ("b", "乙", -2., 0.),
                ("b", "異", -3., 0.),
                ("_punctuation_,", "，", -1., 0.),
                ("_punctuation_,", "、", -2., 0.),
                ("_ctrl_x", "甲", -1., 0.),
                ("_ctrl_x", "乙", -2., 0.),
                ("_passthru_x ", "x", -1., 0.),
                ("_passthru_x ", "X", -2., 0.),
            ],
            &[],
            &[],
        );
        let db = fixture.open();
        for target in ["b", "_punctuation_,", "_ctrl_x", "_passthru_x "] {
            let mut graph = SmartGraph::new();
            graph
                .set_user_data(&db, &UserSnapshot::default(), learned_options())
                .unwrap();
            insert(&mut graph, &db, "a");
            insert(&mut graph, &db, target);
            if target == "b" {
                graph.set_use_bigrams(false);
            }
            let chosen = graph.candidates_at(1, false)[1].clone();
            assert!(graph.select(&chosen));
            let changes = graph.drain_user_changes();
            if target == "b" {
                assert!(changes
                    .iter()
                    .all(|event| !matches!(event, UserChange::SetBigram(_))));
            } else {
                assert!(changes.is_empty(), "{target}");
            }
        }
        let mut graph = SmartGraph::new();
        graph
            .set_user_data(&db, &UserSnapshot::default(), LearningOptions::default())
            .unwrap();
        insert(&mut graph, &db, "b");
        let choice = graph.candidates_at(0, false)[1].clone();
        assert!(graph.select(&choice));
        assert!(graph.drain_user_changes().is_empty());
    }
    #[test]
    fn custom_words_merge_before_external_fallback_and_reload_preserves_explicit_choices() {
        let fixture = TestModel::new(
            &[("a", "甲", -1., 0.), ("b", "乙", -1., 0.)],
            &[],
            &[("a", "外")],
        );
        let db = fixture.open();
        let data = UserSnapshot {
            phrases: vec![
                Unigram {
                    qstring: "a".into(),
                    current: "甲".into(),
                    probability: -1.,
                    backoff: 0.,
                },
                Unigram {
                    qstring: "a".into(),
                    current: "新".into(),
                    probability: -0.5,
                    backoff: 0.,
                },
                Unigram {
                    qstring: "ab".into(),
                    current: "新詞".into(),
                    probability: -0.1,
                    backoff: 0.,
                },
            ],
            ..UserSnapshot::default()
        };
        let mut graph = SmartGraph::new();
        graph
            .set_user_data(&db, &data, LearningOptions::default())
            .unwrap();
        insert(&mut graph, &db, "a");
        assert_eq!(
            graph
                .candidates_at(0, false)
                .iter()
                .map(|c| c.text.as_str())
                .collect::<Vec<_>>(),
            ["新", "甲", "外"]
        );
        let chosen = graph.candidates_at(0, false)[1].clone();
        assert!(graph.select(&chosen));
        let mut changed = data.clone();
        changed.revision += 1;
        changed.phrases.push(Unigram {
            qstring: "a".into(),
            current: "另".into(),
            probability: -0.2,
            backoff: 0.,
        });
        graph
            .set_user_data(&db, &changed, LearningOptions::default())
            .unwrap();
        assert_eq!(graph.text(), "甲");
        assert_eq!(graph.readings(), ["a"]);
        assert_eq!(graph.candidates_at(0, false)[0].text, "另");
        graph.clear();
        insert(&mut graph, &db, "a");
        insert(&mut graph, &db, "b");
        assert_eq!(graph.text(), "新詞");
        graph.clear();
        graph
            .set_user_data(
                &db,
                &data,
                LearningOptions {
                    user_phrases: false,
                    ..LearningOptions::default()
                },
            )
            .unwrap();
        insert(&mut graph, &db, "a");
        insert(&mut graph, &db, "b");
        assert_eq!(graph.text(), "甲乙");
        assert!(graph.drain_user_changes().is_empty());
    }
    #[test]
    fn bopomofo_symbol_candidates_never_create_a_preference() {
        let fixture = TestModel::new(&[("a", "甲", -1., 0.), ("a", "ㄅ", -2., 0.)], &[], &[]);
        let db = fixture.open();
        let mut graph = SmartGraph::new();
        graph
            .set_user_data(&db, &UserSnapshot::default(), learned_options())
            .unwrap();
        insert(&mut graph, &db, "a");
        let chosen = graph.candidates_at(0, false)[1].clone();
        assert!(graph.select(&chosen));
        assert_eq!(graph.text(), "ㄅ");
        assert!(graph.drain_user_changes().is_empty());
    }
    #[test]
    fn unrelated_table_updates_do_not_rebuild_the_smart_candidate_order() {
        let fixture = TestModel::new(&[("a", "甲", -1., 0.), ("a", "假", -3., 0.)], &[], &[]);
        let db = fixture.open();
        let options = learned_options();
        let mut graph = SmartGraph::new();
        graph
            .set_user_data(&db, &UserSnapshot::default(), options)
            .unwrap();
        insert(&mut graph, &db, "a");
        let choice = graph.candidates_at(0, false)[1].clone();
        assert!(graph.select(&choice));
        graph.drain_user_changes();
        let mut acknowledged = graph.user.clone();
        acknowledged.revision += 1;
        acknowledged.table.push(crate::user_store::TableLearning {
            method: "cangjie".into(),
            code: "a".into(),
            current: "曰".into(),
            count: 1,
        });
        assert!(!graph
            .set_user_data(
                &db,
                &acknowledged,
                LearningOptions {
                    table_learning: true,
                    ..options
                }
            )
            .unwrap());
        assert_eq!(graph.candidates_at(0, false)[0].text, "甲");
        assert_eq!(graph.text(), "假");
        assert!(graph.drain_user_changes().is_empty());
    }

    #[test]
    fn user_refresh_failure_restores_manual_selection_pending_learning_and_caches() {
        let fixture = TestModel::new(&[("a", "甲", -1., 0.), ("a", "假", -3., 0.)], &[], &[]);
        let broken = TestModel::new(&[("a", "甲", f64::INFINITY, 0.)], &[], &[]);
        let db = fixture.open();
        let bad_db = broken.open();
        let mut graph = SmartGraph::default();
        graph
            .set_user_data(&db, &UserSnapshot::default(), learned_options())
            .unwrap();
        insert(&mut graph, &db, "a");
        let choice = graph.candidates_at(0, false)[1].clone();
        assert!(graph.select(&choice));
        let before = graph.clone();
        let changed = UserSnapshot {
            phrases: vec![Unigram {
                qstring: "b".into(),
                current: "乙".into(),
                probability: -1.,
                backoff: 0.,
            }],
            ..graph.user.clone()
        };
        assert!(matches!(
            graph.set_user_data(&bad_db, &changed, learned_options()),
            Err(DatabaseError::InvalidData(_))
        ));
        assert_eq!(graph.text(), before.text());
        assert_eq!(graph.readings(), before.readings());
        assert_eq!(graph.segments(), before.segments());
        assert_eq!(
            graph.candidates_at(0, false),
            before.candidates_at(0, false)
        );
        assert_eq!(graph.user, before.user);
        assert_eq!(graph.pending, before.pending);
        assert_eq!(graph.unigrams.order, before.unigrams.order);
        assert_eq!(graph.bigrams.order, before.bigrams.order);
        assert!(graph
            .set_user_data(&db, &changed, learned_options())
            .unwrap());
        assert_eq!(graph.text(), "假");
    }

    #[test]
    fn explicit_learning_evicts_only_the_oldest_full_cache_entries() {
        let fixture = TestModel::new(
            &[
                ("a", "甲", -1., 0.),
                ("b", "乙", -1., 0.),
                ("b", "異", -3., 0.),
            ],
            &[],
            &[],
        );
        let db = fixture.open();
        let mut graph = SmartGraph::default();
        let data = UserSnapshot {
            overrides: (0..CACHE_CAPACITY)
                .map(|i| CandidateOverride {
                    qstring: format!("old{i}"),
                    current: "舊".into(),
                })
                .collect(),
            bigrams: (0..CACHE_CAPACITY)
                .map(|i| Bigram {
                    qstring: format!("old{i} next"),
                    previous: "前".into(),
                    current: "後".into(),
                    probability: -1.,
                })
                .collect(),
            ..UserSnapshot::default()
        };
        graph.set_user_data(&db, &data, learned_options()).unwrap();
        insert(&mut graph, &db, "a");
        insert(&mut graph, &db, "b");
        let choice = graph
            .candidates_at(1, false)
            .into_iter()
            .find(|c| c.text == "異")
            .unwrap();
        assert!(graph.select(&choice));
        assert_eq!(graph.text(), "甲異");
        assert_eq!(graph.user.overrides.len(), CACHE_CAPACITY);
        assert_eq!(graph.user.bigrams.len(), CACHE_CAPACITY);
        assert_eq!(graph.user.overrides.first().unwrap().qstring, "old1");
        assert_eq!(graph.user.overrides.last().unwrap().qstring, "b");
        assert_eq!(graph.user.bigrams.first().unwrap().qstring, "old1 next");
        assert_eq!(graph.user.bigrams.last().unwrap().qstring, "a b");
        assert_eq!(graph.drain_user_changes().len(), 2);
    }

    #[test]
    fn deleting_before_and_at_selected_punctuation_preserves_only_remaining_text() {
        let fixture = TestModel::new(
            &[
                ("a", "甲", -1., 0.),
                ("b", "乙", -1., 0.),
                ("_punctuation_,", "，", -1., 0.),
                ("_punctuation_,", "、", -2., 0.),
            ],
            &[],
            &[],
        );
        let db = fixture.open();
        let mut graph = SmartGraph::default();
        for q in ["a", "_punctuation_,", "b"] {
            insert(&mut graph, &db, q);
        }
        let chosen = graph
            .candidates_at(1, false)
            .into_iter()
            .find(|c| c.text == "、")
            .unwrap();
        assert!(graph.select(&chosen));
        assert_eq!(graph.text(), "甲、乙");
        assert!(graph.remove(&db, 0).unwrap());
        assert_eq!(graph.text(), "、乙");
        assert!(graph.remove(&db, 0).unwrap());
        assert_eq!(graph.text(), "乙");
        assert_eq!(graph.readings(), ["b"]);
        assert!(graph.drain_user_changes().is_empty());
    }

    fn phrase_fixture() -> TestModel {
        TestModel::new(
            &[
                ("a", "進", -5., 0.),
                ("b", "入", -5., 0.),
                ("ab", "進入", -2., 0.),
                ("c", "的", -1., 0.),
                ("d", "市", -5., 0.),
                ("e", "場", -5., 0.),
                ("de", "市場", -2., 0.),
                ("de", "試場", -3.1, 0.),
            ],
            &[],
            &[],
        )
    }

    #[test]
    fn skip_bigram_reuses_a_choice_across_one_function_word() {
        let fixture = phrase_fixture();
        let db = fixture.open();
        let mut data = UserSnapshot::default();
        let mut graph = SmartGraph::new();
        graph.set_user_data(&db, &data, learned_options()).unwrap();
        for q in ["a", "b", "d", "e"] {
            insert(&mut graph, &db, q);
        }
        assert_eq!(graph.text(), "進入市場");
        let choice = graph
            .candidates_at(2, false)
            .into_iter()
            .find(|c| c.text == "試場")
            .unwrap();
        assert!(graph.select(&choice));
        data.bigrams = graph.user.bigrams.clone();
        assert!(data
            .bigrams
            .iter()
            .any(|row| row.qstring.starts_with("!skip2!") || row.qstring.starts_with("!ctx2!")));

        let mut replay = SmartGraph::new();
        replay.set_user_data(&db, &data, learned_options()).unwrap();
        for q in ["a", "b", "c", "d", "e"] {
            insert(&mut replay, &db, q);
        }
        assert_eq!(replay.text(), "進入的試場");
    }

    #[test]
    fn negative_adjustment_lets_one_reselection_overturn_the_previous_choice() {
        let fixture = phrase_fixture();
        let db = fixture.open();
        let mut data = UserSnapshot::default();
        let mut graph = SmartGraph::new();
        graph.set_user_data(&db, &data, learned_options()).unwrap();
        for q in ["a", "b", "d", "e"] {
            insert(&mut graph, &db, q);
        }
        let market = graph
            .candidates_at(2, false)
            .into_iter()
            .find(|c| c.text == "市場")
            .unwrap();
        assert!(graph.select(&market));
        data.bigrams = graph.user.bigrams.clone();

        let mut graph = SmartGraph::new();
        graph.set_user_data(&db, &data, learned_options()).unwrap();
        for q in ["a", "b", "d", "e"] {
            insert(&mut graph, &db, q);
        }
        assert_eq!(graph.text(), "進入市場");
        let trial = graph
            .candidates_at(2, false)
            .into_iter()
            .find(|c| c.text == "試場")
            .unwrap();
        assert!(graph.select(&trial));
        data.bigrams = graph.user.bigrams.clone();

        let mut replay = SmartGraph::new();
        replay.set_user_data(&db, &data, learned_options()).unwrap();
        for q in ["a", "b", "d", "e"] {
            insert(&mut replay, &db, q);
        }
        assert_eq!(replay.text(), "進入試場");
    }

    #[test]
    fn session_cache_boosts_a_recent_word_without_writing_the_user_store() {
        let fixture = phrase_fixture();
        let db = fixture.open();
        let mut graph = SmartGraph::new();
        graph
            .set_user_data(&db, &UserSnapshot::default(), learned_options())
            .unwrap();
        for q in ["d", "e"] {
            insert(&mut graph, &db, q);
        }
        assert_eq!(graph.text(), "市場");
        let trial = graph
            .candidates_at(0, false)
            .into_iter()
            .find(|c| c.text == "試場")
            .unwrap();
        assert!(graph.select(&trial));
        graph.remember_session_path();
        graph
            .set_user_data(&db, &UserSnapshot::default(), learned_options())
            .unwrap();
        graph.clear();
        // Session adaptation is independent of the wiped user store.
        for q in ["d", "e"] {
            insert(&mut graph, &db, q);
        }
        assert_eq!(graph.text(), "試場");
        assert!(graph.user.bigrams.is_empty());
        assert!(graph.user.overrides.is_empty());
    }

    #[test]
    fn app_bucket_keeps_contextual_votes_apart() {
        let fixture = phrase_fixture();
        let db = fixture.open();
        let mut graph = SmartGraph::new();
        graph
            .set_user_data(&db, &UserSnapshot::default(), learned_options())
            .unwrap();
        graph.set_app_id("com.apple.dt.Xcode");
        for q in ["a", "b", "d", "e"] {
            insert(&mut graph, &db, q);
        }
        let trial = graph
            .candidates_at(2, false)
            .into_iter()
            .find(|c| c.text == "試場")
            .unwrap();
        assert!(graph.select(&trial));
        let data = UserSnapshot {
            bigrams: graph.user.bigrams.clone(),
            ..UserSnapshot::default()
        };
        assert!(data
            .bigrams
            .iter()
            .any(|row| row.qstring.starts_with("!ctx2!developer!")));

        let mut other = SmartGraph::new();
        other.set_user_data(&db, &data, learned_options()).unwrap();
        other.set_app_id("com.apple.Safari");
        for q in ["a", "b", "d", "e"] {
            insert(&mut other, &db, q);
        }
        assert_eq!(other.text(), "進入市場");
    }

    #[test]
    fn sequential_insert_survives_learned_context_votes_on_the_shared_model() {
        let db = shared_model();
        let mut data = UserSnapshot::default();
        data.bigrams.push(Bigram {
            qstring: "!ctx2!placeholder!".into(),
            previous: "a!b".into(),
            current: "測".into(),
            probability: 2.0,
        });
        let mut graph = SmartGraph::new();
        graph.set_user_data(&db, &data, learned_options()).unwrap();
        for keys in ["su3", "cl3", "g4", "vu84", "ji3", "su3"] {
            insert(&mut graph, &db, &qstring(keys));
        }
        assert!(!graph.text().is_empty());
        assert!(graph.remove(&db, graph.len() - 1).unwrap());
        insert(&mut graph, &db, &qstring("ji3"));
        assert!(!graph.text().is_empty());
        assert!(graph.shift().is_some());
        assert!(!graph.text().is_empty());
    }

    #[test]
    fn selecting_first_candidate_phrase_merge_learns_in_one_choice_across_apps() {
        let fixture = TestModel::new(
            &[
                ("a", "字", -2.6988, -0.0785),
                ("a", "自", -2.6989, -0.0306),
                ("b", "選", -3.1478, -0.1652),
                ("c", "股", -3.6286, -0.0017),
                ("ab", "自選", -6.0123, 0.0),
            ],
            &[],
            &[],
        );
        let db = fixture.open();
        let mut graph = SmartGraph::new();
        graph
            .set_user_data(&db, &UserSnapshot::default(), learned_options())
            .unwrap();
        graph.set_app_id("ru.keepcoder.telegram");
        for q in ["a", "b", "c"] {
            insert(&mut graph, &db, q);
        }
        assert_eq!(graph.text(), "字選股");
        let candidates = graph.candidates_at(0, false);
        assert_eq!(candidates[0].text, "自選");
        assert!(graph.select(&candidates[0]));
        assert_eq!(graph.text(), "自選股");
        assert!(!graph.drain_user_changes().is_empty());
        let data = UserSnapshot {
            bigrams: graph.user.bigrams.clone(),
            overrides: graph.user.overrides.clone(),
            ..UserSnapshot::default()
        };

        for app in ["ru.keepcoder.telegram", "com.apple.Safari"] {
            let mut replay = SmartGraph::new();
            replay.set_user_data(&db, &data, learned_options()).unwrap();
            replay.set_app_id(app);
            for q in ["a", "b", "c"] {
                insert(&mut replay, &db, q);
            }
            assert_eq!(replay.text(), "自選股", "app={app}");
        }

        let mut standalone = SmartGraph::new();
        standalone
            .set_user_data(&db, &data, learned_options())
            .unwrap();
        standalone.set_app_id("com.apple.Safari");
        for q in ["a", "b"] {
            insert(&mut standalone, &db, q);
        }
        assert_eq!(standalone.text(), "自選");
    }

    #[test]
    fn selecting_standalone_phrase_merge_learns_without_neighbors() {
        let fixture = TestModel::new(
            &[
                ("a", "字", -2.6988, -0.0785),
                ("a", "自", -2.6989, -0.0306),
                ("b", "選", -3.1478, -0.1652),
                ("ab", "自選", -6.0123, 0.0),
            ],
            &[],
            &[],
        );
        let db = fixture.open();
        let mut graph = SmartGraph::new();
        graph
            .set_user_data(&db, &UserSnapshot::default(), learned_options())
            .unwrap();
        for q in ["a", "b"] {
            insert(&mut graph, &db, q);
        }
        assert_eq!(graph.text(), "字選");
        let candidates = graph.candidates_at(0, false);
        assert_eq!(candidates[0].text, "自選");
        assert!(graph.select(&candidates[0]));
        assert_eq!(graph.text(), "自選");
        let data = UserSnapshot {
            bigrams: graph.user.bigrams.clone(),
            overrides: graph.user.overrides.clone(),
            ..UserSnapshot::default()
        };

        let mut replay = SmartGraph::new();
        replay.set_user_data(&db, &data, learned_options()).unwrap();
        for q in ["a", "b"] {
            insert(&mut replay, &db, q);
        }
        assert_eq!(replay.text(), "自選");
    }
}
