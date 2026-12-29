//! Read-only, bounded N-best search. No host text, session mutation or I/O.
use super::*;

#[derive(Clone, Debug, Serialize)]
pub struct PathScore {
    pub text: String,
    pub segments: Vec<SmartSegment>,
    pub base_score: f64,
}
#[derive(Debug, Serialize)]
pub struct Ranking {
    pub paths: Vec<PathScore>,
    pub margin: Option<f64>,
    pub ambiguous: bool,
    pub mixed: bool,
    pub protected: bool,
}
impl Ranking {
    /// Only score the exact list returned to the client. Missing, duplicate or
    /// non-finite scores fail open. Clipping limits influence to one log unit.
    pub fn fuse(&self, scores: &[(usize, f64)], alpha: f64) -> usize {
        if self.protected
            || !self.ambiguous
            || !(0.0..=0.5).contains(&alpha)
            || scores.len() != self.paths.len()
        {
            return 0;
        }
        let mut seen = HashSet::new();
        let mut best = (0, f64::NEG_INFINITY);
        for &(i, value) in scores {
            if i >= self.paths.len() || !seen.insert(i) || !value.is_finite() {
                return 0;
            }
            let score = self.paths[i].base_score + alpha * value.clamp(-2., 0.);
            if score > best.1 || (score == best.1 && i < best.0) {
                best = (i, score)
            }
        }
        best.0
    }
}
impl SmartGraph {
    pub fn nbest(&self, k: usize) -> Ranking {
        let k = if k == 0 { 5 } else { k.min(8) };
        let original = self.segments();
        let mixed = self.readings.iter().any(|q| q.starts_with("_passthru_"));
        let protected = self.path.iter().any(|(i, text, _)| {
            let n = &self.nodes[*i];
            n.start > 0
                && n.start <= self.len()
                && (n.overridden.is_some()
                    || self.cached_selection(&n.query).is_some()
                    || self.context_vote(n).is_some()
                    || self
                        .user
                        .bigrams
                        .iter()
                        .any(|r| r.current == *text && !r.qstring.starts_with("!ctx2!")))
        });
        let single = || Ranking {
            paths: vec![PathScore {
                text: self.text(),
                segments: original.clone(),
                base_score: original.first().map_or(0., |s| s.score),
            }],
            margin: None,
            ambiguous: false,
            mixed,
            protected,
        };
        if protected || original.is_empty() || self.len() > 32 {
            return single();
        }
        let mut beam = vec![Vec::<PathScore>::new(); self.len() + 1];
        beam[0].push(PathScore {
            text: String::new(),
            segments: vec![],
            base_score: 0.,
        });
        let right = self.right_choices(&self.path);
        for at in 0..self.len() {
            let prefixes = std::mem::take(&mut beam[at]);
            for (i, n) in self
                .nodes
                .iter()
                .enumerate()
                .filter(|(_, n)| n.start == at + 1 && n.end() <= self.len() + 1)
            {
                if original.iter().any(|s| {
                    s.span > 2
                        && s.start < at + n.span
                        && at < s.start + s.span
                        && (at != s.start || n.span != s.span)
                }) {
                    continue;
                }
                for prefix in &prefixes {
                    let prev = prefix.segments.last().map_or("", |s| s.text.as_str());
                    let (mut best, mut score) = n.best(prev, self.unknown, self.use_bigrams);
                    if self.phrase_context() {
                        if let Some(t) = n.domain_choice(prev, &best) {
                            best = t.into()
                        }
                    }
                    if let Some(t) = right.get(&i) {
                        best = t.clone();
                        score = self.maximum_probability
                    } else if self.use_bigrams {
                        if let Some(t) = self.term_hint(n, prev) {
                            best = t.into();
                            score = (score + 2.4).min(self.maximum_probability)
                        }
                    }
                    let backoff = if self.use_bigrams {
                        n.backoffs.get(prev).copied().unwrap_or(self.unknown.1)
                    } else {
                        0.
                    };
                    let alternatives = n
                        .unigrams
                        .iter()
                        .filter(|r| r.current != best && !is_special_query(&n.query))
                        .take(k)
                        .map(|r| (r.current.as_str(), (r.probability + backoff).min(score)));
                    for (word, delta) in std::iter::once((best.as_str(), score)).chain(alternatives)
                    {
                        let mut next = prefix.clone();
                        next.text.push_str(word);
                        next.base_score += delta;
                        next.segments.push(SmartSegment {
                            start: at,
                            span: n.span,
                            text: word.into(),
                            score: delta,
                        });
                        let list = &mut beam[at + n.span];
                        list.push(next);
                        list.sort_by(|a, b| b.base_score.total_cmp(&a.base_score));
                        let mut seen = HashSet::new();
                        list.retain(|x| seen.insert(x.text.clone()));
                        list.truncate(k);
                    }
                }
            }
        }
        let mut paths = beam.pop().unwrap();
        if paths.is_empty() {
            return single();
        }
        for path in &mut paths {
            let mut sum = 0.;
            for s in path.segments.iter_mut().rev() {
                sum += s.score;
                s.score = sum;
            }
        }
        let margin = paths.get(1).map(|p| paths[0].base_score - p.base_score);
        Ranking {
            ambiguous: margin.is_some_and(|m| m < 1.0 || mixed),
            paths,
            margin,
            mixed,
            protected,
        }
    }
}
