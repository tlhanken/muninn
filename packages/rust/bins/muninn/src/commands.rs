//! Every command, one function each.

use std::collections::BTreeSet;
use std::fmt::Write as _;
use std::io;
use std::path::Path;
use std::{env, fs, process};

use muninn_agent::{Server, Stopped};
use muninn_by_hand::{Reader, Skills, Told};
use muninn_eval::{Dreams, Golden, Helpers};
use muninn_index::Index;
use muninn_meaning::{Meaning, MiniLm};
use muninn_model::Model;
use muninn_remind::Wish;
use muninn_store::{self as store, Error, Home, NewEntry};
use muninn_transcript::Timestamp;
use muninn_vocab::{Level, Origin};

use serde_json::json;

use crate::args::Args;
use crate::{Failure, Streams, USAGE, hook, now, serve};

type Outcome = Result<Told, Failure>;

/// Runs the command, whichever group it belongs to.
pub(crate) fn run(args: &Args, streams: &mut Streams<'_>) -> Result<u8, Failure> {
    let words: Vec<&str> = args.words.iter().map(String::as_str).collect();
    if let Some(help) = help(args, &words) {
        streams.out.write_all(help.as_bytes())?;
        return Ok(0);
    }
    if let Some(status) = talk(args, &words, streams)? {
        return Ok(status);
    }
    let told = match change(args, &words, streams)? {
        Some(told) => told,
        None => {
            let groups = [set_up, look, look_after, measure];
            let mut told = groups
                .iter()
                .map(|group| group(args, &words))
                .find_map(Result::transpose);
            let problem = || {
                words.first().map_or_else(
                    || "no command was given".to_owned(),
                    |command| format!("cannot run `{command}` like that"),
                )
            };
            told.take().ok_or_else(|| Failure::Usage(problem()))??
        }
    };
    Ok(told.print(args.has("json"), streams.out)?)
}

/// The help for one command, or for all of them.
fn help(args: &Args, words: &[&str]) -> Option<String> {
    if args.has("version") {
        return Some(format!("muninn {}\n", env!("CARGO_PKG_VERSION")));
    }
    let command = match words {
        ["help" | "-h"] => return Some(USAGE.to_owned()),
        ["help", command] | [command, .., "-h"] => command,
        [] if args.has("help") => return Some(USAGE.to_owned()),
        [command, ..] if args.has("help") => command,
        _ => return None,
    };
    let is_it = |line: &&str| {
        line.strip_prefix("  ")
            .is_some_and(|l| l.split(' ').next() == Some(*command))
    };
    let mut lines = USAGE.lines().skip_while(|line| !is_it(line));
    let Some(first) = lines.next() else {
        return Some(USAGE.to_owned());
    };
    let more = lines.take_while(|line| line.starts_with("     "));
    let text: Vec<_> = std::iter::once(first).chain(more).collect();
    Some(format!(
        "Usage: muninn COMMAND [--home FOLDER] [--json]\n\n{}\n",
        text.join("\n")
    ))
}

/// What a command found out, or `None` when it belongs to another group.
type Found = Result<Option<Told>, Failure>;

/// Commands that go on until their caller has gone, or speak JSON anyway.
fn talk(args: &Args, words: &[&str], streams: &mut Streams<'_>) -> Result<Option<u8>, Failure> {
    let command = match words {
        ["mcp"] => agent,
        ["serve"] => serve::run,
        ["hook"] => hook::run,
        _ => return Ok(None),
    };
    if args.has("json") {
        return Err(Failure::Usage(format!(
            "{} has its own messages, so --json makes no sense with it",
            words[0]
        )));
    }
    command(args, streams).map(Some)
}

fn agent(args: &Args, streams: &mut Streams<'_>) -> Result<u8, Failure> {
    let agent = args.require("as")?.to_owned();
    let visit = args.visit(format!("mcp {} {}", process::id(), now()))?;
    if !agent.starts_with("a_") || !visit.people.contains(&agent) {
        let message = "--as should be an agent that is also in --people";
        return Err(Failure::Usage(message.to_owned()));
    }
    let server = Server {
        memory: args.memory()?,
        visit,
        agent,
        vouched: args.has("vouch"),
        sandboxed: false,
    };
    match server.talk(streams.input, streams.out) {
        Ok(()) => Ok(0),
        Err(Stopped::Gone(error)) => Err(error.into()),
        Err(Stopped::Store(error)) => Err(error.into()),
    }
}

fn set_up(args: &Args, words: &[&str]) -> Found {
    let told = match words {
        ["init"] => init(args)?,
        ["person", id, name] => {
            args.home()?.lock()?.add_person(id, name, now())?;
            done(format!("registered {id}"))
        }
        ["space", name, ids @ ..] if !ids.is_empty() => {
            let ids: BTreeSet<_> = ids.iter().map(|id| (*id).to_owned()).collect();
            args.home()?.lock()?.add_space(name, &ids, now())?;
            done(format!("made {name}"))
        }
        ["join", space, id] => {
            args.home()?.lock()?.join(space, id, now())?;
            done(format!("{id} can read {space} from now on"))
        }
        ["import", folder] => import(args, Path::new(folder))?,
        _ => return Ok(None),
    };
    Ok(Some(told))
}

fn look(args: &Args, words: &[&str]) -> Found {
    let told = match words {
        ["people"] => muninn_by_hand::people(&args.home()?)?,
        ["spaces"] => muninn_by_hand::spaces(&args.home()?)?,
        ["search" | "recall" | "show" | "timeline", _]
        | ["conversations" | "pages"]
        | ["dream", "log"] => read(args, words)?,
        ["remind", _] | ["reminders"] | ["done", _] => remind(args, words)?,
        ["keep", _] | ["kept"] => keep(args, words)?,
        ["skill", "overlaps"] | ["skill", "merge", _, _] => merge_skills(args, words)?,
        ["skills"] | ["skill", ..] => skill(args, words)?,
        _ => return Ok(None),
    };
    Ok(Some(told))
}

fn remind(args: &Args, words: &[&str]) -> Outcome {
    let visit = args.visit(format!("remind {} {}", process::id(), now()))?;
    let home = args.home()?;
    let home = home.lock()?;
    Ok(match words {
        ["remind", text] => {
            let due = args.option("due").map(|due| {
                let day = Timestamp::parse(&format!("{due}T00:00:00Z"));
                let wrong = || Failure::Usage("--due is a day or a time in UTC".to_owned());
                Timestamp::parse(due).or(day).ok_or_else(wrong)
            });
            let about = args.option("about").unwrap_or_default().split(',');
            let about = about.map(str::trim).filter(|topic| !topic.is_empty());
            let wish = Wish {
                text: (*text).to_owned(),
                due: due.transpose()?,
                about: about.map(str::to_owned).collect(),
            };
            muninn_by_hand::remind(&home, &visit, wish, args.require("by")?, now())?
        }
        ["done", id] => muninn_by_hand::finish(&home, &visit, id, args.require("by")?, now())?,
        _ => muninn_by_hand::reminders(&home, &visit)?,
    })
}

/// Facts that every conversation starts with.
fn keep(args: &Args, words: &[&str]) -> Outcome {
    let visit = args.visit(format!("keep {} {}", process::id(), now()))?;
    let memory = args.memory()?;
    let home = memory.home.lock()?;
    Ok(match words {
        ["keep", text] => muninn_by_hand::keep(&home, &visit, text, args.require("by")?, now())?,
        _ => muninn_by_hand::kept(&memory.index(&home)?, &home, &visit)?,
    })
}

fn skill(args: &Args, words: &[&str]) -> Outcome {
    let visit = args.visit("command line".to_owned())?;
    let home = args.home()?;
    let home = home.lock()?;
    let skills = Skills::new(&home, &visit, now());
    let by = || args.require("by");
    let number = |text: &str| {
        let wrong = |_| Failure::Usage(format!("`{text}` is not a version"));
        text.parse().map_err(wrong)
    };
    Ok(match words {
        ["skills"] => skills.list()?,
        ["skill", "show", name] => skills.show(name)?,
        ["skill", "add", file] => {
            let level = args.word("level", Level::parse, "open, private or keep-local")?;
            skills.add(Path::new(file), level, by()?)?
        }
        ["skill", "undo", name, version] => skills.undo(name, number(version)?, by()?)?,
        ["skill", "confirm", name, version] => skills.confirm(name, number(version)?, by()?)?,
        ["skill", "keep", name] => skills.keep(name, by()?)?,
        ["skill", "restore", name] => skills.restore(name, by()?)?,
        _ => {
            let message =
                "a skill can be shown, added, undone, confirmed, kept, merged or restored";
            return Err(Failure::Usage(message.to_owned()));
        }
    })
}

/// Skills that overlap. The home is not locked while a model thinks.
fn merge_skills(args: &Args, words: &[&str]) -> Outcome {
    let visit = args.visit("command line".to_owned())?;
    let home = args.home()?;
    let ["skill", "merge", one, other] = words else {
        return Ok(muninn_by_hand::overlaps(&home, &visit)?);
    };
    let model = args.model(&home.root().join("registry/model.toml"))?;
    let asked = (&model as &dyn Model, args.require("by")?);
    Ok(muninn_by_hand::merge_skills(
        &home,
        &visit,
        [one, other],
        asked,
        now(),
    )?)
}

/// Commands whose answer depends on who will see it.
fn read(args: &Args, words: &[&str]) -> Outcome {
    let visit = args.visit("command line".to_owned())?;
    let memory = args.memory()?;
    let home = memory.home.lock()?;
    let reader = Reader {
        home: &home,
        index: memory.index(&home)?,
        visit: &visit,
    };
    Ok(match words {
        ["search", question] => reader.search(question, args.limit()?, now())?,
        ["recall", question] => {
            reader.recall(question, args.limit()?, args.option("project"), now())?
        }
        ["timeline", about] => {
            let on = args.option("on");
            muninn_by_hand::timeline(&reader.index, &home, &visit, about, on)?.0
        }
        ["dream", "log"] => muninn_by_hand::dream_log(&reader.index, &home, &visit, args.limit()?)?,
        ["conversations"] => reader.conversations()?,
        ["pages"] => reader.pages()?,
        _ => reader.show(words.last().unwrap_or(&""))?,
    })
}

fn change(args: &Args, words: &[&str], streams: &mut Streams<'_>) -> Found {
    let told = match words {
        ["remember", text] => remember(args, text, streams)?,
        ["purge"] => purge(args, streams)?,
        ["learn"] => learn(args, streams)?,
        ["confirm" | "forget" | "pin", _, ..] | ["correct", _, _] => {
            let (by, home) = (args.require("by")?, args.home()?);
            let home = home.lock()?;
            let ids = words.iter().skip(1).map(|id| (*id).to_owned());
            let ids: Vec<_> = ids.collect();
            match words {
                ["correct", id, text] => muninn_by_hand::correct(&home, id, text, by, now())?,
                ["pin", ..] => muninn_by_hand::pin(&home, &ids, !args.has("off"), by, now())?,
                ["forget", ..] => muninn_by_hand::forget(&home, &ids, by, now())?,
                _ => muninn_by_hand::confirm(&home, ids, by, now())?,
            }
        }
        _ => return Ok(None),
    };
    Ok(Some(told))
}

fn remember(args: &Args, text: &str, streams: &mut Streams<'_>) -> Outcome {
    let by = args.require("by")?.to_owned();
    let mut origin = args.word("source", Origin::parse, "typed, pasted, tool or agent")?;
    if origin == Some(Origin::Imported) {
        let message = "old notes come in with `muninn import`";
        return Err(Failure::Usage(message.to_owned()));
    }
    let mut text = text.to_owned();
    if text == "-" {
        text.clear();
        streams.input.read_to_string(&mut text)?;
        // Nobody types into a pipe, so these may be someone else's words.
        if by.starts_with("p_") {
            origin = origin.or(Some(Origin::Pasted));
        }
    }
    let entry = NewEntry {
        by,
        text: text.trim_end().to_owned(),
        origin,
        level: args.word("level", Level::parse, "open, private or keep-local")?,
        at: None,
        key: None,
    };
    let visit = args.visit(format!("remember {} {}", process::id(), now()))?;
    Ok(muninn_by_hand::remember(
        &args.home()?,
        &visit,
        entry,
        now(),
    )?)
}

fn look_after(args: &Args, words: &[&str]) -> Found {
    let told = match words {
        ["catalog"] => catalog(args)?,
        ["verify"] => verify(args)?,
        ["settle"] => {
            let count = store::settle(&args.home()?.lock()?, now())?;
            Told::new(
                format!("closed {count} episodes\n"),
                json!({"closed": count}),
            )
        }
        ["tidy"] => muninn_by_hand::tidy(&args.home()?.lock()?, now())?,
        ["backup", folder] => backup(args, Path::new(folder))?,
        ["restore", backup, folder] => {
            store::restore(Path::new(backup), Path::new(folder))?;
            done(format!("restored to {folder}"))
        }
        ["dream"] => dream(args)?,
        ["review", ..] | ["known-for" | "who-knows", _] => librarian(args, words)?,
        ["ready"] => ready(args)?,
        _ => return Ok(None),
    };
    Ok(Some(told))
}

fn measure(args: &Args, words: &[&str]) -> Found {
    let told = match words {
        ["check", folder] => muninn_by_hand::check_folder(Path::new(folder))?,
        ["schema"] => {
            let schema = muninn_vocab::extraction_schema();
            Told::new(format!("{schema:#}\n"), schema)
        }
        ["eval", folder] => eval(args, Path::new(folder))?,
        _ => return Ok(None),
    };
    Ok(Some(told))
}

fn done(message: String) -> Told {
    let json = json!({"done": message});
    Told::new(message + "\n", json)
}

fn init(args: &Args) -> Outcome {
    let folder = args.home_folder()?;
    Home::create(&folder, now())?;
    Ok(done(format!("made a home in {}", folder.display())))
}

fn import(args: &Args, folder: &Path) -> Outcome {
    let source = args.require("source")?;
    if !source.starts_with("s_") {
        return Err(Failure::Usage(
            "--source should be s_ and a name".to_owned(),
        ));
    }
    let home = args.home()?;
    let done = store::import(&home.lock()?, folder, source, &args.people()?, now())?;
    let mut text = String::new();
    for path in &done.skipped {
        let _ = writeln!(text, "skipped {}: it is not text", path.display());
    }
    let (files, stored, duplicates) = (done.files, done.stored, done.duplicates);
    let known = format!("{duplicates} were there already");
    let _ = writeln!(
        text,
        "{files} files, {stored} new untrusted entries, {known}"
    );
    let skipped: Vec<_> = done
        .skipped
        .iter()
        .map(|path| path.to_string_lossy())
        .collect();
    let json =
        json!({"files": files, "stored": stored, "duplicates": duplicates, "skipped": skipped});
    Ok(Told::new(text, json))
}

/// Everything that is done once a day.
fn dream(args: &Args) -> Outcome {
    let home = args.home()?;
    let settings = home.root().join("registry/model.toml");
    let asks = args.option("model").is_some() || settings.exists();
    let model = asks.then(|| args.model(&settings)).transpose()?;
    let model = model.as_ref().map(|model| model as &dyn Model);
    let done = muninn_dream::dream(&home, model, now())?;
    Ok(muninn_by_hand::dream(&done))
}

fn librarian(args: &Args, words: &[&str]) -> Outcome {
    let home = args.home()?;
    if let ["who-knows", topic] = words {
        return Ok(muninn_by_hand::who_knows(&home, topic)?);
    }
    let by = args.require("by")?;
    let home = home.lock()?;
    Ok(match words {
        ["review"] => muninn_by_hand::review(&home, by)?,
        ["review", "notes"] => muninn_by_hand::review_notes(&home, by)?,
        ["review", what @ ("accept" | "refuse" | "undo"), id] => {
            muninn_by_hand::decide(&home, what, id, by, now())?
        }
        ["known-for", topic] => {
            muninn_by_hand::known_for(&home, topic, by, !args.has("off"), now())?
        }
        _ => {
            return Err(Failure::Usage(
                "review accept ID, refuse ID or undo ID".to_owned(),
            ));
        }
    })
}

/// Files facts from closed conversations.
fn catalog(args: &Args) -> Outcome {
    let home = args.home()?;
    let model = args.model(&home.root().join("registry/model.toml"))?;
    if let Some(episode) = args.option("again")
        && !muninn_catalog::again(&home.lock()?, episode)?
    {
        return Err(Failure::Usage(format!("there is no episode {episode}")));
    }
    let limit = args
        .option("limit")
        .map_or(Ok(usize::MAX), |_| args.limit())?;
    let done = muninn_catalog::catalog(&home, &model, limit, now())?;
    let mut text = String::new();
    for (episode, reason) in &done.failed {
        let _ = writeln!(text, "not cataloged: {episode}: {reason}");
    }
    let (kept, repeated, refused) = (done.kept, done.repeated, done.refused);
    let cost = muninn_catalog::dollars(done.cost);
    let filed = format!("{kept} new facts, {repeated} known already, {refused} refused");
    let _ = writeln!(text, "{} episodes, {filed}, {cost}", done.episodes);
    let failed = done
        .failed
        .iter()
        .map(|(episode, reason)| json!({"file": episode, "why": reason}));
    let json = json!({
        "episodes": done.episodes, "new": kept, "known": repeated, "refused": refused,
        "cost_micros": done.cost, "failed": failed.collect::<Vec<_>>(),
    });
    Ok(Told::new(text, json).unless(!done.failed.is_empty()))
}

/// Reads everything that search by meaning has not read yet. Others can use
/// the home in between.
fn learn(args: &Args, streams: &mut Streams<'_>) -> Outcome {
    let memory = args.memory()?;
    loop {
        let home = memory.home.lock()?;
        let left = memory.index(&home)?.learn(&home)?;
        if left == 0 {
            return Ok(done("everything has been read".to_owned()));
        }
        if !args.has("json") {
            writeln!(streams.out, "{left} left")?;
        }
    }
}

fn purge(args: &Args, streams: &mut Streams<'_>) -> Outcome {
    let by = args.require("by")?;
    let mut secret = String::new();
    // Not an option, because a shell would remember it.
    streams.input.read_to_string(&mut secret)?;
    let secret = secret.trim_end_matches(['\r', '\n']);
    let home = args.home()?;
    let home = home.lock()?;
    Index::delete(&home)?;
    let purged = store::purge(&home, secret, by, now())?;
    let (files, backups) = (purged.files, purged.backups);
    let mut text = format!("removed from {files} files, all history and {backups} backups\n");
    for place in &purged.unreachable {
        let _ = writeln!(text, "NOT REACHED: {place}");
    }
    text += "Change the password or key too. Someone may have seen it.\n";
    let json = json!({"files": files, "backups": backups, "not reached": purged.unreachable});
    Ok(Told::new(text, json).unless(!purged.unreachable.is_empty()))
}

fn verify(args: &Args) -> Outcome {
    let problems = store::verify(&args.home()?)?;
    let mut text = String::new();
    let mut all = Vec::new();
    for problem in &problems {
        let line = problem
            .line
            .map(|line| format!(":{line}"))
            .unwrap_or_default();
        let entry = problem
            .entry
            .map(|entry| format!(" m_{entry}"))
            .unwrap_or_default();
        let file = format!("{}/{}", problem.space, problem.path);
        let _ = writeln!(text, "{file}{line}: {}{entry}", problem.code);
        all.push(json!({"file": file, "line": problem.line, "problem": problem.code, "message": problem.entry}));
    }
    let _ = writeln!(text, "{} problems", problems.len());
    Ok(Told::new(text, json!({"problems": all})).unless(!problems.is_empty()))
}

fn backup(args: &Args, folder: &Path) -> Outcome {
    let drill = store::backup(&args.home()?.lock()?, folder, now())?;
    let mut text = String::new();
    for id in &drill.missing {
        let _ = writeln!(text, "not in the copy: {id}");
    }
    let _ = writeln!(
        text,
        "{} entries and spaces are the same in the copy",
        drill.same
    );
    let json = json!({"same": drill.same, "missing": drill.missing});
    Ok(Told::new(text, json).unless(!drill.missing.is_empty()))
}

/// What has to be true before real conversations go in.
fn ready(args: &Args) -> Outcome {
    let home = args.home()?;
    let sound = store::verify(&home)?.is_empty();
    let backups = store::backups(&home)?;
    let same = |folder: &String| {
        let copy = Home::open(Path::new(folder));
        copy.and_then(|copy| store::compare(&home, &copy))
            .is_ok_and(|drill| drill.missing.is_empty())
    };
    let backed_up = backups.iter().any(same);
    let mark = |ok| if ok { "yes" } else { "NO " };
    let text = format!(
        "{}  every entry is whole\n{}  a backup holds every entry\n\
         ?    the disk is encrypted: Muninn cannot tell, so check this yourself\n\
         ?    agents reach private spaces only through Gate: Muninn cannot tell\n",
        mark(sound),
        mark(backed_up),
    );
    let json = json!({
        "every entry is whole": sound, "a backup holds every entry": backed_up,
        "the disk is encrypted": null, "agents reach private spaces only through Gate": null,
    });
    Ok(Told::new(text, json).unless(!(sound && backed_up)))
}

fn eval(args: &Args, folder: &Path) -> Outcome {
    let scratch = env::temp_dir().join(format!("muninn-eval-{}-{}", process::id(), now().unix()));
    let model = args.option("model").map(Path::new);
    let model = model.map(|path| args.model(path)).transpose()?;
    if let Some(dreams) = Dreams::load(folder, args.has("gate"))? {
        let model = model.ok_or_else(|| Failure::Usage("--model is missing".to_owned()))?;
        let report = muninn_eval::run_dreams(&dreams, &scratch, &model, now());
        let removed = fs::remove_dir_all(&scratch);
        let text = report?.to_string();
        removed.map_err(|error: io::Error| Error::Io(scratch, error))?;
        let json = json!({"report": text});
        return Ok(Told::new(text, json));
    }
    let golden = Golden::load(folder)?;
    let meaning = args.option("meaning").map(Path::new);
    let meaning = meaning.map(MiniLm::open).transpose()?;
    let qmd = args.option("qmd").map(Path::new);
    let qmd = qmd.map(muninn_disk::file::read_toml).transpose()?;
    let helpers = Helpers {
        qmd: qmd.as_ref(),
        meaning: meaning.as_ref().map(|meaning| meaning as &dyn Meaning),
        model: model.as_ref().map(|model| model as &dyn Model),
    };
    let report = muninn_eval::run(&golden, &scratch, args.limit()?, args.has("gate"), helpers);
    // The folder is new and holds only what the evaluation made.
    let removed = fs::remove_dir_all(&scratch);
    let report = report?;
    removed.map_err(|error: io::Error| Error::Io(scratch, error))?;
    let leaks = report.leaks().len();
    let text = report.to_string();
    let json = json!({"report": text, "leaks": leaks});
    Ok(Told::new(text, json).unless(leaks > 0))
}
