//! Every command, one function each.

use std::collections::BTreeSet;
use std::io::{self, Write};
use std::path::Path;
use std::time::Instant;
use std::{env, fs, process};

use muninn_disk::file::read_toml;
use muninn_eval::{Golden, Helpers};
use muninn_index::{Index, Mode};
use muninn_judge::{Jev, Judge};
use muninn_meaning::{Meaning, MiniLm};
use muninn_model::Model;
use muninn_store::{self as store, Error, Home};

use muninn_vocab::Trust;

use crate::args::Args;
use crate::memory::Memory;
use crate::{Failure, Streams, USAGE, check, hook, mcp, now, serve};

type Outcome = Result<u8, Failure>;

/// Runs the command, whichever group it belongs to.
pub(crate) fn run(args: &Args, streams: &mut Streams<'_>) -> Outcome {
    let words: Vec<&str> = args.words.iter().map(String::as_str).collect();
    for group in [set_up, look_after, measure, talk] {
        if let Some(status) = group(args, &words, streams)? {
            return Ok(status);
        }
    }
    let problem = words.first().map_or_else(
        || "no command was given".to_owned(),
        |command| format!("cannot run `{command}` like that"),
    );
    Err(Failure::Usage(problem))
}

/// The status of a command, or `None` when it belongs to another group.
type Found = Result<Option<u8>, Failure>;

fn set_up(args: &Args, words: &[&str], streams: &mut Streams<'_>) -> Found {
    let out = &mut *streams.out;
    let status = match words {
        ["init"] => init(args, out)?,
        ["person", id, name] => {
            args.home()?.lock()?.add_person(id, name, now())?;
            say(out, format!("registered {id}"))?
        }
        ["space", name, ids @ ..] if !ids.is_empty() => {
            let ids: BTreeSet<_> = ids.iter().map(|id| (*id).to_owned()).collect();
            args.home()?.lock()?.add_space(name, &ids, now())?;
            say(out, format!("made {name}"))?
        }
        ["join", space, id] => {
            args.home()?.lock()?.join(space, id, now())?;
            say(out, format!("{id} can read {space} from now on"))?
        }
        ["import", folder] => import(args, Path::new(folder), out)?,
        _ => return Ok(None),
    };
    Ok(Some(status))
}

fn talk(args: &Args, words: &[&str], streams: &mut Streams<'_>) -> Found {
    let status = match words {
        ["search", question] => search(args, question, streams.out)?,
        ["confirm", ids @ ..] if !ids.is_empty() => {
            let ids = ids.iter().map(|id| (*id).to_owned());
            let is_fact = |id: &String| id.starts_with("f_") || id.starts_with("r_");
            let (facts, entries): (Vec<_>, Vec<_>) = ids.partition(is_fact);
            let (home, by) = (args.home()?, args.require("by")?);
            let home = home.lock()?;
            let mut count = 0;
            if !entries.is_empty() {
                count += store::confirm(&home, &entries, by, now())?;
            }
            if !facts.is_empty() {
                count += muninn_catalog::confirm(&home, &facts, by, now())?;
            }
            say(streams.out, format!("confirmed {count}"))?
        }
        ["catalog"] => catalog(args, streams.out)?,
        ["purge"] => purge(args, streams)?,
        ["mcp"] => mcp::serve(args, streams)?,
        ["serve"] => serve::run(args, streams)?,
        ["hook"] => hook::run(args, streams)?,
        _ => return Ok(None),
    };
    Ok(Some(status))
}

fn look_after(args: &Args, words: &[&str], streams: &mut Streams<'_>) -> Found {
    let out = &mut *streams.out;
    let status = match words {
        ["verify"] => verify(args, out)?,
        ["settle"] => {
            let count = store::settle(&args.home()?.lock()?, now())?;
            say(out, format!("closed {count} episodes"))?
        }
        ["learn"] => learn(args, out)?,
        ["backup", folder] => backup(args, Path::new(folder), out)?,
        ["restore", backup, folder] => {
            store::restore(Path::new(backup), Path::new(folder))?;
            say(out, format!("restored to {folder}"))?
        }
        ["ready"] => ready(args, out)?,
        _ => return Ok(None),
    };
    Ok(Some(status))
}

fn measure(args: &Args, words: &[&str], streams: &mut Streams<'_>) -> Found {
    let out = &mut *streams.out;
    let status = match words {
        ["check", folder] => check::run(Path::new(folder), out, streams.err)?,
        ["schema"] => say(out, format!("{:#}", muninn_vocab::extraction_schema()))?,
        ["eval", folder] => eval(args, Path::new(folder), out)?,
        ["help" | "--help" | "-h"] => {
            out.write_all(USAGE.as_bytes())?;
            0
        }
        _ => return Ok(None),
    };
    Ok(Some(status))
}

fn say(out: &mut dyn Write, message: String) -> Outcome {
    writeln!(out, "{message}")?;
    Ok(0)
}

fn init(args: &Args, out: &mut dyn Write) -> Outcome {
    let folder = args.home_folder()?;
    Home::create(&folder, now())?;
    say(out, format!("made a home in {}", folder.display()))
}

fn import(args: &Args, folder: &Path, out: &mut dyn Write) -> Outcome {
    let source = args.require("source")?;
    if !source.starts_with("s_") {
        return Err(Failure::Usage(
            "--source should be s_ and a name".to_owned(),
        ));
    }
    let home = args.home()?;
    let done = store::import(&home.lock()?, folder, source, &args.people()?, now())?;
    for path in &done.skipped {
        writeln!(out, "skipped {}: it is not text", path.display())?;
    }
    let (files, stored, duplicates) = (done.files, done.stored, done.duplicates);
    let known = format!("{duplicates} were there already");
    say(
        out,
        format!("{files} files, {stored} new untrusted entries, {known}"),
    )
}

fn search(args: &Args, question: &str, out: &mut dyn Write) -> Outcome {
    let memory = args.memory()?;
    let home = memory.home.lock()?;
    let visit = args.visit("command line".to_owned())?;
    let index = memory.index(&home)?;
    let found = index.recall(&home, &visit, question, args.limit()?, Mode::Search, now())?;
    for fact in &found.facts {
        let trust = match fact.trust {
            Trust::Trusted => "",
            Trust::Untrusted => " (untrusted)",
        };
        let (path, line, id) = (&fact.path, fact.line, &fact.id);
        writeln!(out, "{path}:{line}  {id} {}{trust}", fact.confidence)?;
        writeln!(out, "    {}: {}", fact.about, fact.text)?;
    }
    for hit in &found.entries {
        let trust = if hit.trust == Trust::Trusted {
            ""
        } else {
            " (untrusted)"
        };
        writeln!(
            out,
            "{}:{}  {} {}{trust}",
            hit.path, hit.line, hit.at, hit.by
        )?;
        for line in hit.text.lines() {
            writeln!(out, "    {line}")?;
        }
    }
    say(
        out,
        format!("{} found", found.facts.len() + found.entries.len()),
    )
}

/// Files facts from closed conversations.
fn catalog(args: &Args, out: &mut dyn Write) -> Outcome {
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
    for (episode, reason) in &done.failed {
        writeln!(out, "not cataloged: {episode}: {reason}")?;
    }
    let (kept, repeated, refused) = (done.kept, done.repeated, done.refused);
    let cost = muninn_catalog::dollars(done.cost);
    let filed = format!("{kept} new facts, {repeated} known already, {refused} refused");
    say(out, format!("{} episodes, {filed}, {cost}", done.episodes))?;
    Ok(u8::from(!done.failed.is_empty()))
}

/// Reads everything that search by meaning has not read yet. Others can use
/// the home in between.
fn learn(args: &Args, out: &mut dyn Write) -> Outcome {
    let memory = args.memory()?;
    loop {
        let home = memory.home.lock()?;
        let left = memory.index(&home)?.learn(&home)?;
        if left == 0 {
            return say(out, "everything has been read".to_owned());
        }
        writeln!(out, "{left} left")?;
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
    writeln!(
        streams.out,
        "removed from {files} files, all history and {backups} backups"
    )?;
    for place in &purged.unreachable {
        writeln!(streams.out, "NOT REACHED: {place}")?;
    }
    writeln!(
        streams.out,
        "Change the password or key too. Someone may have seen it."
    )?;
    Ok(u8::from(!purged.unreachable.is_empty()))
}

fn verify(args: &Args, out: &mut dyn Write) -> Outcome {
    let problems = store::verify(&args.home()?)?;
    for problem in &problems {
        write!(out, "{}/{}", problem.space, problem.path)?;
        if let Some(line) = problem.line {
            write!(out, ":{line}")?;
        }
        write!(out, ": {}", problem.code)?;
        if let Some(entry) = problem.entry {
            write!(out, " m_{entry}")?;
        }
        writeln!(out)?;
    }
    writeln!(out, "{} problems", problems.len())?;
    Ok(u8::from(!problems.is_empty()))
}

fn backup(args: &Args, folder: &Path, out: &mut dyn Write) -> Outcome {
    let drill = store::backup(&args.home()?.lock()?, folder, now())?;
    for id in &drill.missing {
        writeln!(out, "not in the copy: {id}")?;
    }
    writeln!(
        out,
        "{} entries and spaces are the same in the copy",
        drill.same
    )?;
    Ok(u8::from(!drill.missing.is_empty()))
}

/// What has to be true before real conversations go in.
fn ready(args: &Args, out: &mut dyn Write) -> Outcome {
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
    writeln!(out, "{}  every entry is whole", mark(sound))?;
    writeln!(out, "{}  a backup holds every entry", mark(backed_up))?;
    for unknown in [
        "?    the disk is encrypted: Muninn cannot tell, so check this yourself",
        "?    agents reach private spaces only through Gate: Muninn cannot tell",
    ] {
        writeln!(out, "{unknown}")?;
    }
    if let Some(judge) = Memory::open(home)?.judge() {
        let start = Instant::now();
        // Made-up words, so that any judge may read them.
        let answers = judge.judge(
            "Notes:\n1. A kite is red.",
            &["Does note 1 help?".to_owned()],
        );
        let told = answers.map_or_else(
            |error| format!("NO   the judge answers, so nothing is left out: {error}"),
            |_| format!("yes  the judge answers, in {:.1?}", start.elapsed()),
        );
        writeln!(out, "{told}")?;
    }
    Ok(u8::from(!(sound && backed_up)))
}

fn eval(args: &Args, folder: &Path, out: &mut dyn Write) -> Outcome {
    let golden = Golden::load(folder)?;
    let scratch = env::temp_dir().join(format!("muninn-eval-{}-{}", process::id(), now().unix()));
    let file = |name| args.option(name).map(Path::new);
    let model = file("model").map(|path| args.model(path)).transpose()?;
    let meaning = file("meaning").map(MiniLm::open).transpose()?;
    let qmd = file("qmd").map(read_toml).transpose()?;
    let judge = file("judge").map(read_toml).transpose()?;
    let judge = judge.map(Jev::new).transpose()?;
    let helpers = Helpers {
        qmd: qmd.as_ref(),
        judge: judge.as_ref().map(|judge| judge as &dyn Judge),
        meaning: meaning.as_ref().map(|meaning| meaning as &dyn Meaning),
        model: model.as_ref().map(|model| model as &dyn Model),
    };
    let report = muninn_eval::run(&golden, &scratch, args.limit()?, args.has("gate"), helpers);
    // The folder is new and holds only what the evaluation made.
    let removed = fs::remove_dir_all(&scratch);
    let report = report?;
    removed.map_err(|error: io::Error| Error::Io(scratch, error))?;
    write!(out, "{report}")?;
    Ok(u8::from(!report.leaks().is_empty()))
}
