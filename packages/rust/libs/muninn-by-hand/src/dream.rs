//! What Muninn did in its dreams.

use std::fmt::Write as _;

use muninn_dream::{Asked, Done, Item, Seen, Shown};
use muninn_index::Index;
use muninn_librarian::{State, Waits};
use muninn_store::{Locked, Result, Visit};
use serde_json::{Value, json};

use crate::describe::describe_fact;
use crate::look;
use crate::told::Told;

/// What one dream did.
pub fn dream(done: &Done) -> Told {
    let names: Vec<_> = done.put_away.iter().map(|(_, name)| name).collect();
    let mut text = format!("put away {} skills\n", names.len());
    for name in &names {
        let _ = writeln!(text, "  {name}");
    }
    let Some(dream) = &done.asked else {
        text += "no model is set up, so nothing else was done\n";
        return Told::new(text, json!({"put away": names, "model": null}));
    };
    let filed = &dream.filed;
    let (episodes, kept) = (filed.episodes, filed.kept);
    let _ = writeln!(text, "{episodes} conversations filed, {kept} new facts");
    let summed = dream.summed_up.iter();
    let summed: Vec<_> = summed.map(|(space, p)| format!("{p} in {space}")).collect();
    for period in &summed {
        let _ = writeln!(text, "summed up {period}");
    }
    let proposed: Vec<_> = dream.proposed.iter().map(|(_, id)| id).collect();
    if !proposed.is_empty() {
        let count = proposed.len();
        let _ = writeln!(text, "{count} new proposals, see `muninn review`");
    }
    for (_, [one, other], into) in &dream.merged {
        let _ = writeln!(text, "merged skills {one} and {other} into {into}");
    }
    let failed = filed.failed.iter();
    let failed = failed.map(|(file, why)| format!("{file}: {why}"));
    let others = dream.left.iter().map(|left| {
        let what = match &left.what {
            Waits::Period(period) => period,
            Waits::Pages => "double pages",
            Waits::Skills => "skills that overlap",
        };
        format!("{what} in {}: {}", left.space, left.why)
    });
    let left: Vec<_> = failed.chain(others).collect();
    for problem in &left {
        let _ = writeln!(text, "left for another dream: {problem}");
    }
    let cost = dream.cost();
    let _ = writeln!(text, "{}", muninn_catalog::dollars(cost));
    let json = json!({
        "put away": names, "episodes": episodes, "new": kept, "summed up": summed,
        "proposed": proposed, "left": left, "cost_micros": cost,
        "merged skills": dream.merged.iter().map(|(_, both, into)| merged(both, into))
            .collect::<Vec<_>>(),
    });
    Told::new(text, json).unless(!left.is_empty())
}

fn merged([one, other]: &[String; 2], into: &str) -> Value {
    json!({"one": one, "other": other, "into": into})
}

/// The latest dreams, as far as these people may see what they did.
pub fn dream_log(
    index: &Index<'_>,
    home: &Locked<'_>,
    visit: &Visit,
    limit: usize,
) -> Result<Told> {
    let last = muninn_dream::last(home)?;
    let all = muninn_dream::read(index, home, visit, limit)?;
    let mut text = match &last {
        Some((at, word)) => format!("The last dream was at {at}: {word}\n"),
        None => "Muninn has not dreamed yet. `muninn dream` starts one.\n".to_owned(),
    };
    for shown in &all {
        let _ = writeln!(text, "\n{}  {}", shown.at, shown.space);
        if let Some(Asked { model, used, .. }) = &shown.asked {
            let (input, output) = (used.input, used.output);
            let cost = muninn_catalog::dollars(used.cost);
            let _ = writeln!(
                text,
                "  {model} read {input} and wrote {output} tokens, {cost}"
            );
        }
        for seen in &shown.items {
            for line in told(seen).lines() {
                let _ = writeln!(text, "  {line}");
            }
        }
    }
    if all.is_empty() && last.is_some() {
        text += "It did nothing that these people may see at this clearance.\n";
    }
    text += &undo(&all);
    let last = last.map(|(at, word)| json!({"at": at.to_string(), "ended": word}));
    let dreams: Vec<_> = all.iter().map(describe).collect();
    Ok(Told::new(text, json!({"last": last, "dreams": dreams})))
}

const fn state(state: State) -> &'static str {
    match state {
        State::Open => "open",
        State::Accepted => "accepted",
        State::Refused => "refused",
    }
}

fn told(seen: &Seen) -> String {
    match seen {
        Seen::Filed(episode, None) => format!("filed {episode}"),
        Seen::Filed(episode, Some((known, refused))) => {
            format!("filed {episode}: {known} known already, {refused} refused")
        }
        Seen::Fact(fact) => format!("new: {}", look::fact(fact)),
        Seen::Proposal(id, proposed) => {
            let state = state(proposed.state);
            format!("proposed {id} ({state}): {}", proposed.question)
        }
        Seen::Other(Item::SummedUp(period)) => format!("summed up {period}"),
        Seen::Other(Item::PutAway(name)) => format!("put away skill {name}"),
        Seen::Other(Item::Merged([one, other], into)) => {
            format!("merged skills {one} and {other} into {into}")
        }
        Seen::Other(Item::LeftSkills(why)) => {
            format!("left skills that overlap for another dream: {why}")
        }
        Seen::Other(Item::Left(what, why) | Item::LeftPeriod(what, why)) => {
            format!("left {what} for another dream: {why}")
        }
        Seen::Other(Item::LeftPairs(why)) => {
            format!("left the search for double pages for another dream: {why}")
        }
        Seen::Other(Item::Asked(question)) => {
            let (prompt, count) = (&question.prompt, question.shown.len());
            format!("asked {prompt} about {count} messages or facts")
        }
        Seen::Other(Item::Filed { .. } | Item::New(..) | Item::Proposed(_)) => String::new(),
    }
}

/// How to take back what was shown.
fn undo(all: &[Shown]) -> String {
    let any = |is: fn(&Seen) -> bool| all.iter().flat_map(|shown| &shown.items).any(is);
    let open = |seen: &Seen| matches!(seen, Seen::Proposal(_, p) if p.state == State::Open);
    let merged = |seen: &Seen| matches!(seen, Seen::Proposal(_, p) if p.state == State::Accepted);
    let hints = [
        (
            any(|seen| matches!(seen, Seen::Fact(_))),
            "`muninn forget ID --by YOU` takes back a fact",
        ),
        (
            any(|seen| matches!(seen, Seen::Other(Item::SummedUp(_)))),
            "`muninn show MONTH` reads a summary, and `forget` takes back a line of it",
        ),
        (
            any(|seen| matches!(seen, Seen::Other(Item::PutAway(_)))),
            "`muninn skill restore NAME --by YOU` brings back a skill",
        ),
        (
            any(|seen| matches!(seen, Seen::Other(Item::Merged(..)))),
            "`muninn skill undo NAME VERSION --by YOU` takes merged skills apart",
        ),
        (
            any(open),
            "`muninn review accept ID --by YOU` or `refuse ID` answers a proposal",
        ),
        (
            any(merged),
            "`muninn review undo ID --by YOU` makes two pages again",
        ),
    ];
    let hints = hints.iter().filter(|(shown, _)| *shown);
    let hints: String = hints.map(|(_, hint)| format!("{hint}\n")).collect();
    if hints.is_empty() {
        hints
    } else {
        format!("\n{hints}")
    }
}

fn describe(shown: &Shown) -> Value {
    let asked = shown.asked.as_ref().map(|asked| {
        json!({
            "model": asked.model, "may read": asked.clearance.to_string(),
            "read": asked.used.input, "wrote": asked.used.output, "cost_micros": asked.used.cost,
        })
    });
    let items: Vec<_> = shown.items.iter().map(item).collect();
    json!({"at": shown.at.to_string(), "space": shown.space, "asked": asked, "did": items})
}

fn item(seen: &Seen) -> Value {
    match seen {
        Seen::Filed(episode, counts) => {
            let (known, refused) = counts.unzip();
            json!({"what": "filed", "id": episode, "known": known, "refused": refused})
        }
        Seen::Fact(fact) => json!({"what": "new fact", "fact": describe_fact(fact)}),
        Seen::Proposal(id, proposed) => json!({
            "what": "proposed", "id": id, "question": proposed.question,
            "state": state(proposed.state),
        }),
        Seen::Other(Item::SummedUp(period)) => json!({"what": "summed up", "period": period}),
        Seen::Other(Item::PutAway(name)) => json!({"what": "put away", "skill": name}),
        Seen::Other(Item::Merged(both, into)) => {
            json!({"what": "merged skills", "skills": merged(both, into)})
        }
        Seen::Other(Item::LeftSkills(why)) => {
            json!({"what": "left", "id": "skills that overlap", "why": why})
        }
        Seen::Other(Item::Left(what, why) | Item::LeftPeriod(what, why)) => {
            json!({"what": "left", "id": what, "why": why})
        }
        Seen::Other(Item::LeftPairs(why)) => {
            json!({"what": "left", "id": "double pages", "why": why})
        }
        Seen::Other(Item::Asked(question)) => json!({
            "what": "asked", "prompt": question.prompt, "fingerprint": question.fingerprint,
            "shown": question.shown,
        }),
        Seen::Other(Item::Filed { .. } | Item::New(..) | Item::Proposed(_)) => Value::Null,
    }
}
