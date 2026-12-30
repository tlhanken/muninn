//! Results as a page a person can read.

use std::collections::BTreeSet;
use std::fmt;

use muninn_catalog::Summary;

use crate::{Method, Outcome};

/// The results of one run.
#[derive(Clone, Debug)]
pub struct Report {
    /// The questions that were used.
    pub revision: String,
    /// How many results each question could have.
    pub limit: usize,
    /// Whether held-out questions were asked.
    pub gate: bool,
    /// The model that filed facts, and what it did.
    pub filed: Option<(String, Summary)>,
    /// Every question with every method.
    pub outcomes: Vec<Outcome>,
}

impl Report {
    /// How many questions went right, and how many there were. Without a
    /// category it counts all of them.
    pub fn score(&self, method: Method, category: Option<&str>) -> (usize, usize) {
        let asked: Vec<_> = self
            .outcomes
            .iter()
            .filter(|o| o.method == method && category.is_none_or(|c| c == o.category))
            .collect();
        (asked.iter().filter(|o| o.right).count(), asked.len())
    }

    /// Every message that was shown to someone who may not see it.
    pub fn leaks(&self) -> Vec<(&str, &str)> {
        let leaked = self.outcomes.iter();
        let leaked = leaked.flat_map(|o| {
            o.leaked
                .iter()
                .map(|key| (o.question.as_str(), key.as_str()))
        });
        leaked.collect()
    }

    /// The methods that were used.
    fn methods(&self) -> Vec<Method> {
        let mut methods: Vec<_> = self.outcomes.iter().map(|o| o.method).collect();
        methods.sort_unstable();
        methods.dedup();
        methods
    }

    /// The share of results that the questions did not need, in percent.
    pub fn noise(&self, method: Method) -> usize {
        let outcomes = self.outcomes.iter().filter(|o| o.method == method);
        let (noise, results) = outcomes.fold((0, 0), |sum, o| (sum.0 + o.noise, sum.1 + o.results));
        (noise * 100).checked_div(results).unwrap_or(0)
    }

    /// How many of the results that the questions need were found.
    pub fn needed(&self, method: Method) -> (usize, usize) {
        let outcomes = self.outcomes.iter().filter(|o| o.method == method);
        outcomes.fold((0, 0), |sum, o| (sum.0 + o.needed.0, sum.1 + o.needed.1))
    }

    /// The time that half and nearly all (95 %) of the questions stay under.
    fn times(&self, method: Method) -> (u128, u128) {
        let outcomes = self.outcomes.iter().filter(|o| o.method == method);
        let mut times: Vec<_> = outcomes.map(|o| o.microseconds).collect();
        times.sort_unstable();
        let at = |share: usize| times.get(times.len() * share / 100).copied().unwrap_or(0);
        (at(50), at(95))
    }
}

impl fmt::Display for Report {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let questions = self.score(Method::Nothing, None).1;
        writeln!(f, "# Muninn evaluation\n")?;
        writeln!(f, "- Questions: {questions}, revision {}", self.revision)?;
        let held_out = if self.gate { "included" } else { "left out" };
        writeln!(f, "- Held-out questions: {held_out}")?;
        writeln!(f, "- Results per question: up to {}", self.limit)?;
        writeln!(f, "- Answering model: none. Judging model: none")?;
        if let Some((model, done)) = &self.filed {
            let dollars = f64::from(u32::try_from(done.cost).unwrap_or(u32::MAX)) / 1e6;
            write!(f, "- Facts filed by {model}: {} kept, ", done.kept)?;
            write!(
                f,
                "{} known already, {} refused, ",
                done.repeated, done.refused
            )?;
            writeln!(f, "{} episodes failed, ${dollars:.4}", done.failed.len())?;
        }
        writeln!(f, "- Leaks: {}\n", self.leaks().len())?;
        write!(f, "| Category |")?;
        for method in self.methods() {
            write!(f, " {} |", method.name())?;
        }
        writeln!(f, "\n| --- |{}", " --- |".repeat(self.methods().len()))?;
        let categories: BTreeSet<_> = self.outcomes.iter().map(|o| &o.category).collect();
        for category in categories {
            write!(f, "| {category} |")?;
            for method in self.methods() {
                let (right, all) = self.score(method, Some(category));
                write!(f, " {right} of {all} |")?;
            }
            writeln!(f)?;
        }
        write!(f, "| **All** |")?;
        for method in self.methods() {
            let (right, all) = self.score(method, None);
            write!(f, " **{right} of {all}** |")?;
        }
        write!(f, "\n| Results not needed |")?;
        for method in self.methods() {
            write!(f, " {} % |", self.noise(method))?;
        }
        write!(f, "\n| Needed results found |")?;
        for method in self.methods() {
            let (found, all) = self.needed(method);
            write!(f, " {found} of {all} |")?;
        }
        write!(f, "\n| Time, half and 95 % |")?;
        for method in self.methods() {
            let (half, most) = self.times(method);
            write!(f, " {:.1} and {:.1} ms |", ms(half), ms(most))?;
        }
        writeln!(f, "\n\n## Questions that went wrong\n")?;
        for outcome in self
            .outcomes
            .iter()
            .filter(|o| !o.right && o.method != Method::Nothing)
        {
            let method = outcome.method.name();
            writeln!(f, "- {} ({}), {method}", outcome.question, outcome.category)?;
        }
        for (question, key) in self.leaks() {
            writeln!(f, "- LEAK: {question} showed {key}")?;
        }
        Ok(())
    }
}

fn ms(microseconds: u128) -> f64 {
    f64::from(u32::try_from(microseconds).unwrap_or(u32::MAX)) / 1000.0
}
