//! Makes one skill of two that overlap.
//!
//! A model only judges: whether two skills are about the same kind of work,
//! what to call them together, and which parts say the same twice. The text
//! is put together here, from the words that are there already.

use std::collections::BTreeSet;
use std::fs;

use muninn_disk::{Error, Result, file};
use muninn_rank::content_words;
use muninn_store::{Locked, Space};
use muninn_transcript::Timestamp;
use muninn_vocab::{Level, Trust};

use crate::blocks::{blocks, is_heading};
use crate::log::{Event, Log};
use crate::page::{LONGEST_TEXT, Page};
use crate::shelf::{Shelf, Skill, commit, names};
use crate::write::write;

/// Who a merge is by.
const MUNINN: &str = "a_muninn";
/// How many words the names and descriptions of two skills share when they
/// may overlap.
const SHARED: usize = 2;
/// Words that turn a rule around.
const TURNS: &[&str] = &[
    "avoid", "cannot", "didn", "doesn", "don", "except", "instead", "isn", "never", "no", "not",
    "only", "shouldn", "unless", "won", "without",
];

/// Two skills of a space that may be about the same kind of work.
#[derive(Clone, Debug)]
pub struct Overlap {
    /// The one that was used more. Its text stays whole.
    pub first: Skill,
    /// The other.
    pub second: Skill,
}

/// What a model says about two skills.
#[derive(Clone, Debug, Default)]
pub struct Union {
    /// What to call both together. It may be one of their names.
    pub name: String,
    /// One line on when to use it.
    pub description: String,
    /// Parts of the second skill that say the same as one of the first, by
    /// their numbers.
    pub same: Vec<(usize, usize)>,
}

impl Overlap {
    /// Two skills that a person names, or why they cannot be merged.
    pub fn named(shelf: &Shelf<'_>, [one, other]: [&str; 2], by: &str) -> Result<Self> {
        shelf.person(by)?;
        let (one, other) = (shelf.in_use(one)?, shelf.in_use(other)?);
        for skill in [&one, &other] {
            if skill.kept() {
                let message = format!(
                    "a person wrote skill `{}` or wants it kept, so only they change it",
                    skill.page.name
                );
                return Err(Error::Refused("WrittenByAPerson", message));
            }
            if skill.log.count(Event::Merged) > 0 {
                let message = format!(
                    "skill `{}` was part of another and was taken apart, so it stays by itself",
                    skill.page.name
                );
                return Err(Error::Refused("TakenApart", message));
            }
        }
        if !fit(&one, &other) {
            let message = "these two are the same skill, are too long together, or are not for \
                           the same people, models and agents"
                .to_owned();
            return Err(Error::Refused("NotMergeable", message));
        }
        Ok(Self::new(one, other))
    }

    fn new(one: Skill, other: Skill) -> Self {
        // On a tie the older one stays whole.
        let rank = |skill: &Skill| {
            let made = skill.page.created.map_or(0, Timestamp::unix);
            (skill.uses(), std::cmp::Reverse(made))
        };
        let (first, second) = if rank(&one) >= rank(&other) {
            (one, other)
        } else {
            (other, one)
        };
        Self { first, second }
    }

    /// The strictest level of what both say.
    pub fn level(&self) -> Level {
        self.first.page.level
    }

    /// The parts of both, as a model is shown them.
    pub fn parts(&self) -> [Vec<&str>; 2] {
        [&self.first, &self.second].map(|skill| blocks(&skill.page.text))
    }

    /// Names both, with their versions, in the same order each time.
    pub fn key(&self) -> String {
        let mut names = [&self.first, &self.second].map(|skill| version(&skill.page));
        names.sort();
        names.join(" ")
    }

    /// Writes down that these versions are not to be looked at again.
    pub fn leave(&self, _: &Locked<'_>, why: &str, now: Timestamp) -> Result<()> {
        self.note(why, now)?;
        commit(&self.first.space, "Leave two skills apart", MUNINN, now)
    }

    fn note(&self, what: &str, now: Timestamp) -> Result<()> {
        let path = notes(&self.first.space);
        let mut text = if path.exists() {
            file::read(&path)?
        } else {
            "# Skills that a model compared\n\nTwo versions are compared only once. Delete a \
             line to have them compared again.\n\n"
                .to_owned()
        };
        text += &format!("- {now} {}: {what}\n", self.key());
        file::write(&path, text.as_bytes())
    }

    /// Makes them one. Both must still say what they did when they were read.
    /// The old ones are put away and keep all of their files.
    pub fn merge(&self, _: &Locked<'_>, union: &Union, now: Timestamp) -> Result<String> {
        let space = &self.first.space;
        for skill in [&self.first, &self.second] {
            let today = Skill::read(space, &skill.page.name)?;
            if !today.is_some_and(|today| today.page == skill.page && may_merge(&today)) {
                let message = format!("skill `{}` changed meanwhile", skill.page.name);
                return Err(Error::Refused("Changed", message));
            }
        }
        let page = self.union(union)?;
        let both = [&self.first, &self.second];
        let old = both.into_iter().find(|s| s.page.name == page.name);
        let name = page.name.clone();
        // The new one comes first. When this is cut short both are in use,
        // which is what they were.
        write(space, old, page, now)?;
        for skill in both.into_iter().filter(|s| s.page.name != name) {
            Log::add(&skill.folder, Event::Merged, &into(&name), now)?;
        }
        self.note(&format!("merged into {name}"), now)?;
        commit(space, &format!("Merge skills into {name}"), MUNINN, now)?;
        Ok(name)
    }

    /// The new page, if the answer holds up. It repeats the two and says
    /// nothing that neither of them says.
    fn union(&self, union: &Union) -> Result<Page> {
        let (one, other) = (&self.first.page, &self.second.page);
        let refuse = |why: &str| Err(Error::Refused("BadMerge", why.to_owned()));
        let all = [one, other].map(|p| format!("{} {} {}", p.name, p.description, p.text));
        let known = content_words(&all.join(" "));
        let own = content_words(&format!("{} {}", union.name, union.description));
        if own.iter().any(|word| !known.contains(word)) {
            return refuse("its name or description has a word that is in neither skill");
        }
        let [stay, parts] = self.parts();
        let mut left_out = BTreeSet::new();
        for (gone, by) in &union.same {
            let (Some(gone_text), Some(by)) = (parts.get(*gone), stay.get(*by)) else {
                return refuse("it names a part that is not there");
            };
            if !alike(gone_text, by) {
                return refuse("it leaves out a part that no other part repeats");
            }
            left_out.insert(*gone);
        }
        let rest = parts.iter().enumerate();
        let rest = rest.filter(|(n, _)| !left_out.contains(n));
        let rest: Vec<_> = rest.map(|(_, part)| *part).collect();
        let mut text = one.text.trim_end().to_owned();
        // A heading with nothing below it says nothing.
        if rest.iter().any(|part| !is_heading(part)) {
            text += &format!(
                "\n\n## {}\n\n{}",
                other.description,
                rest.concat().trim_end()
            );
        } else {
            left_out.extend(0..parts.len());
        }
        text.push('\n');
        let mut because = one.because.clone();
        because.extend(
            other
                .because
                .iter()
                .filter(|q| !one.because.contains(q))
                .cloned(),
        );
        Ok(Page {
            name: union.name.clone(),
            description: union.description.trim().to_owned(),
            text,
            version: 0,
            replaces: None,
            by: Some(MUNINN.to_owned()),
            at: None,
            // Whoever may not see the older one may not see what it said.
            created: one.created.min(other.created),
            level: one.level.max(other.level),
            // Both are trusted alike, or they would not be merged.
            trust: if self.first.trusted() {
                Trust::Trusted
            } else {
                Trust::Untrusted
            },
            key: None,
            because,
            merged: [one, other].map(version).to_vec(),
            left_out: left_out
                .into_iter()
                .filter_map(|n| parts.get(n).map(|part| part.trim().to_owned()))
                .collect(),
        })
    }
}

fn into(name: &str) -> String {
    format!("{MUNINN} into:{name}")
}

pub(crate) fn version(page: &Page) -> String {
    format!("{}@{}", page.name, page.version)
}

fn notes(space: &Space) -> std::path::PathBuf {
    space.path().join("skills").join("compared.md")
}

/// Whether Muninn may merge this one at all. What a person wrote, kept or
/// took out of a merge stays as it is.
fn may_merge(skill: &Skill) -> bool {
    !skill.kept() && !skill.put_away() && skill.log.count(Event::Merged) == 0
}

/// Whether two are for the same people, models and agents. They are in one
/// space, so the people are the same.
fn fit(one: &Skill, other: &Skill) -> bool {
    may_merge(one)
        && may_merge(other)
        && one.page.name != other.page.name
        && one.space.name() == other.space.name()
        && one.page.level == other.page.level
        && one.trusted() == other.trusted()
        && one.page.text.len() + other.page.text.len() + 300 <= LONGEST_TEXT
}

/// Whether one part may stand for the other: they share most of their words,
/// and the same numbers and words such as `never`.
fn alike(gone: &str, by: &str) -> bool {
    let exact = gone.contains('`') || gone.contains("~~~");
    let sets = [gone, by].map(|text| content_words(text).into_iter().collect::<BTreeSet<_>>());
    let [gone, by] = &sets;
    let turns = |words: &BTreeSet<String>| -> BTreeSet<String> {
        let telling = |w: &&String| TURNS.contains(&&***w) || w.chars().any(|c| c.is_ascii_digit());
        words.iter().filter(telling).cloned().collect()
    };
    let shared = gone.intersection(by).count();
    // A command counts to the last word.
    let enough = if exact {
        gone.len()
    } else {
        gone.len().div_ceil(2)
    };
    turns(gone) == turns(by) && shared >= enough
}

/// Pairs of skills that share enough words to ask a model about, the most
/// alike first. Those that were compared before are left out.
pub fn overlaps(home: &Locked<'_>, clearance: Level) -> Result<Vec<Overlap>> {
    let mut found = Vec::new();
    for space in home.spaces()? {
        let path = notes(&space);
        let compared = if path.is_file() {
            fs::read_to_string(&path).map_err(Error::io(&path))?
        } else {
            String::new()
        };
        let mut skills = Vec::new();
        for name in names(&space)? {
            // One damaged file must not stop the others.
            if let Ok(Some(skill)) = Skill::read(&space, &name)
                && may_merge(&skill)
                && skill.page.level <= clearance
            {
                skills.push(skill);
            }
        }
        for (n, one) in skills.iter().enumerate() {
            for other in &skills[n + 1..] {
                let near = closeness(&one.page, &other.page);
                if near == 0 || !fit(one, other) {
                    continue;
                }
                let pair = Overlap::new(one.clone(), other.clone());
                let key = format!(" {}: ", pair.key());
                if !compared.lines().any(|line| line.contains(&key)) {
                    found.push((near, pair));
                }
            }
        }
    }
    found.sort_by_key(|(near, _)| std::cmp::Reverse(*near));
    Ok(found.into_iter().map(|(_, pair)| pair).collect())
}

/// How much two skills have in common, in hundredths, or 0 when that is not
/// worth a question.
fn closeness(one: &Page, other: &Page) -> usize {
    let top = |p: &Page| content_words(&format!("{} {}", p.name, p.description));
    let all = |p: &Page| content_words(&format!("{} {} {}", p.name, p.description, p.text));
    let shared = |a: &[String], b: &[String]| a.iter().filter(|w| b.contains(w)).count();
    let (one_all, other_all) = (all(one), all(other));
    let most = one_all.len().min(other_all.len()).max(1);
    let share = shared(&one_all, &other_all) * 100 / most;
    if shared(&top(one), &top(other)) >= SHARED || share >= 50 {
        share.max(1)
    } else {
        0
    }
}

impl Shelf<'_> {
    /// Brings back what became part of this version, before it is undone.
    pub(crate) fn part(&self, merged: &Skill, by: &str, now: Timestamp) -> Result<Vec<String>> {
        let mut back = Vec::new();
        for of in &merged.page.merged {
            let Some((name, _)) = of.rsplit_once('@') else {
                continue;
            };
            let Some(skill) = Skill::read(&merged.space, name)? else {
                continue;
            };
            if skill.log.put_away() == Some(Event::Merged) {
                Log::add(&skill.folder, Event::Restored, by, now)?;
                back.push(name.to_owned());
            }
        }
        Ok(back)
    }
}
