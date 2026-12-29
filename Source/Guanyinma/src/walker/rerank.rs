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
    /// non-finite scores fail open. Positive neural scores are treated as zero.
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
            let score = self.paths[i].base_score + alpha * value.min(0.);
            if score > best.1 || (score == best.1 && i < best.0) {
                best = (i, score)
            }
        }
        best.0
    }
}
impl SmartGraph {
    fn finish_path(text: String, mut segments: Vec<SmartSegment>, base_score: f64) -> PathScore {
        let mut sum = 0.;
        for s in segments.iter_mut().rev() {
            sum += s.score;
            s.score = sum;
        }
        PathScore {
            text,
            segments,
            base_score,
        }
    }
    fn node_delta(
        &self,
        index: usize,
        previous: &str,
        forced: Option<&str>,
        right: &HashMap<usize, String>,
    ) -> (String, f64) {
        let n = &self.nodes[index];
        let (mut best, mut score) = n.best(previous, self.unknown, self.use_bigrams);
        if self.phrase_context() {
            if let Some(t) = n.domain_choice(previous, &best) {
                best = t.into()
            }
        }
        if let Some(t) = right.get(&index) {
            best = t.clone();
            score = self.maximum_probability
        } else if self.use_bigrams {
            if let Some(t) = self.term_hint(n, previous) {
                best = t.into();
                score = (score + 2.4).min(self.maximum_probability)
            }
        }
        if let Some(word) = forced {
            if word != best {
                let backoff = if self.use_bigrams {
                    n.backoffs.get(previous).copied().unwrap_or(self.unknown.1)
                } else {
                    0.
                };
                score = n
                    .unigrams
                    .iter()
                    .find(|r| r.current == word)
                    .map(|r| (r.probability + backoff).min(score))
                    .unwrap_or(self.unknown.0 + backoff);
                best = word.to_owned();
            }
        }
        (best, score)
    }
    fn score_choices(
        &self,
        choices: &[(usize, String)],
        right: &HashMap<usize, String>,
    ) -> PathScore {
        let mut previous = String::new();
        let mut segments = Vec::new();
        let mut text = String::new();
        let mut base_score = 0.;
        for (index, word) in choices {
            let node = &self.nodes[*index];
            let (_, delta) = self.node_delta(*index, &previous, Some(word), right);
            base_score += delta;
            text.push_str(word);
            segments.push(SmartSegment {
                start: node.start - 1,
                span: node.span,
                text: word.clone(),
                score: delta,
            });
            previous = word.clone();
        }
        Self::finish_path(text, segments, base_score)
    }
    fn rescore_path(&self, path: &PathScore, right: &HashMap<usize, String>) -> PathScore {
        let mut choices = Vec::new();
        for segment in &path.segments {
            let Some(index) = self
                .nodes
                .iter()
                .position(|node| node.start == segment.start + 1 && node.span == segment.span)
            else {
                return path.clone();
            };
            choices.push((index, segment.text.clone()));
        }
        if choices.is_empty() {
            path.clone()
        } else {
            self.score_choices(&choices, right)
        }
    }
    fn committed_choices(&self) -> Vec<(usize, String)> {
        self.path
            .iter()
            .filter(|(i, _, _)| {
                let n = &self.nodes[*i];
                n.start > 0 && n.start <= self.len()
            })
            .map(|(i, text, _)| (*i, text.clone()))
            .collect()
    }
    fn push_unique(
        paths: &mut Vec<PathScore>,
        seen: &mut HashSet<String>,
        path: PathScore,
        k: usize,
    ) {
        if paths.len() < k && seen.insert(path.text.clone()) {
            paths.push(path);
        }
    }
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
                    || self.context_vote(n, &self.path).is_some()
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
                    let (best, score) = self.node_delta(i, prev, None, &right);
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
        let mut beam_paths = beam.pop().unwrap();
        if beam_paths.is_empty() {
            return single();
        }
        for path in &mut beam_paths {
            let mut sum = 0.;
            for s in path.segments.iter_mut().rev() {
                sum += s.score;
                s.score = sum;
            }
        }
        let committed = self.committed_choices();
        let composition = self.score_choices(&committed, &right);
        let mut paths = Vec::new();
        let mut seen = HashSet::new();
        Self::push_unique(&mut paths, &mut seen, composition.clone(), k);
        let mut local = Vec::new();
        for (slot, (index, current)) in committed.iter().enumerate() {
            let node = &self.nodes[*index];
            if is_special_query(&node.query) || node.overridden.is_some() {
                continue;
            }
            for row in node
                .unigrams
                .iter()
                .filter(|r| r.current != *current)
                .take(k)
            {
                let mut choices = committed.clone();
                choices[slot].1 = row.current.clone();
                let path = self.score_choices(&choices, &right);
                let gap = composition.base_score - path.base_score;
                local.push((gap, node.span, path));
            }
        }
        local.sort_by(|a, b| a.0.total_cmp(&b.0).then(b.1.cmp(&a.1)));
        let mut beam_iter = beam_paths
            .into_iter()
            .map(|path| self.rescore_path(&path, &right));
        let mut phrase = local.iter().filter(|(_, span, _)| *span >= 2);
        let mut chars = local.iter().filter(|(_, span, _)| *span < 2);
        let beam_quota = if k <= 3 { 1 } else { 2 };
        let phrase_quota = if k <= 3 { 1 } else { 2 };
        let mut take_beam = |paths: &mut Vec<PathScore>, seen: &mut HashSet<String>| {
            while let Some(path) = beam_iter.next() {
                let before = paths.len();
                Self::push_unique(paths, seen, path, k);
                if paths.len() > before {
                    return true;
                }
            }
            false
        };
        for _ in 0..beam_quota {
            if paths.len() >= k || !take_beam(&mut paths, &mut seen) {
                break;
            }
        }
        for _ in 0..phrase_quota {
            if paths.len() >= k {
                break;
            }
            if let Some((_, _, path)) = phrase.next() {
                Self::push_unique(&mut paths, &mut seen, path.clone(), k);
            }
        }
        while paths.len() < k {
            let mut progressed = take_beam(&mut paths, &mut seen);
            if paths.len() >= k {
                break;
            }
            if let Some((_, _, path)) = phrase.next() {
                progressed = true;
                Self::push_unique(&mut paths, &mut seen, path.clone(), k);
            }
            if paths.len() >= k {
                break;
            }
            if let Some((_, _, path)) = chars.next() {
                progressed = true;
                Self::push_unique(&mut paths, &mut seen, path.clone(), k);
            }
            if !progressed {
                break;
            }
        }
        let best_alt = paths
            .iter()
            .skip(1)
            .map(|p| p.base_score)
            .fold(f64::NEG_INFINITY, f64::max);
        let margin = paths.get(1).map(|_| paths[0].base_score - best_alt);
        Ranking {
            ambiguous: margin.is_some_and(|m| m < 1.0 || mixed),
            paths,
            margin,
            mixed,
            protected,
        }
    }
}
