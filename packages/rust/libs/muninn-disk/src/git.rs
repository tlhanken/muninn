//! The history of one folder.
//!
//! Commits are made straight from the files, so there is nothing to stage.

use std::collections::{BTreeMap, HashMap};
use std::fs;
use std::path::Path;

use gix::ObjectId;
use gix::objs::tree::{Entry, EntryKind, EntryMode};
use gix::objs::{Commit, Tree};

use crate::{Error, Result};

const NAME: &str = "Muninn";
const EMAIL: &str = "muninn@localhost";
/// The history while it is being replaced.
const NEW: &str = ".git-muninn-new";
const OLD: &str = ".git-muninn-old";

/// Commits the folder as it is now. `seconds` is
/// the time since 1970. Returns whether anything had changed.
///
/// An episode that has gone missing from the folder stays in the history and
/// in every later commit, so that `verify` can name it and it can be restored.
pub fn commit(folder: &Path, message: &str, seconds: i64) -> Result<bool> {
    settle(folder)?;
    let repo = open(folder)?;
    let head = head(&repo)?;
    let old = head.map(|id| tree_of(&repo, id)).transpose()?;
    let tree = snapshot(&repo, folder, old, false)?;
    if old == Some(tree) {
        return Ok(false);
    }
    let time = format!("{} +0000", seconds);
    let who = gix::actor::SignatureRef {
        name: NAME.into(),
        email: EMAIL.into(),
        time: &time,
    };
    repo.commit_as(who, who, "HEAD", message, tree, head)
        .map_err(Error::git)?;
    write_index(&repo, tree)?;
    Ok(true)
}

/// The files of the last commit that `wanted` accepts, by path.
pub fn committed(
    folder: &Path,
    wanted: impl Fn(&str) -> bool,
) -> Result<BTreeMap<String, Vec<u8>>> {
    let repo = open(folder)?;
    let mut files = BTreeMap::new();
    if let Some(head) = head(&repo)? {
        let mut folders = vec![(String::new(), tree_of(&repo, head)?)];
        while let Some((prefix, tree)) = folders.pop() {
            for entry in read_tree(&repo, tree)?.entries {
                let path = format!("{prefix}{}", entry.filename);
                if entry.mode.is_tree() {
                    folders.push((format!("{path}/"), entry.oid));
                } else if wanted(&path) {
                    files.insert(path, read_blob(&repo, entry.oid)?);
                }
            }
        }
    }
    Ok(files)
}

/// Whether the history has been sent somewhere that a purge cannot reach.
pub fn has_remote(folder: &Path) -> Result<bool> {
    let config = crate::file::read(&folder.join(".git/config"))?;
    Ok(config
        .lines()
        .any(|l| l.trim_start().starts_with("[remote")))
}

/// Rewrites every version of every file, and throws the old history away.
/// `change` gets a file's path and content, and returns new content if it
/// differs.
pub fn rewrite(folder: &Path, change: impl Fn(&str, &[u8]) -> Option<Vec<u8>>) -> Result<()> {
    settle(folder)?;
    let old = open(folder)?;
    let Some(tip) = head(&old)? else {
        return Ok(());
    };
    let scratch = folder.join(NEW);
    let new = gix::init(&scratch).map_err(Error::git)?;
    let mut rewriter = Rewriter {
        old: &old,
        new: &new,
        change,
        seen: HashMap::new(),
    };
    let tip = rewriter.commits(tip)?;
    let name = old.head_name().map_err(Error::git)?;
    let name = name.map_or_else(|| "refs/heads/main".to_owned(), |n| n.as_bstr().to_string());
    let branch = scratch.join(".git").join(&name);
    let branches = branch.parent().unwrap_or(&scratch);
    fs::create_dir_all(branches).map_err(Error::io(branches))?;
    crate::file::write(&branch, format!("{tip}\n").as_bytes())?;
    let head = scratch.join(".git/HEAD");
    crate::file::write(&head, format!("ref: {name}\n").as_bytes())?;
    let config = scratch.join(".git/config");
    fs::copy(folder.join(".git/config"), &config).map_err(Error::io(&config))?;

    let (git, aside) = (folder.join(".git"), folder.join(OLD));
    fs::rename(&git, &aside).map_err(Error::io(&git))?;
    fs::rename(scratch.join(".git"), &git).map_err(Error::io(&git))?;
    fs::remove_dir_all(&aside).map_err(Error::io(&aside))?;
    fs::remove_dir_all(&scratch).map_err(Error::io(&scratch))?;
    let repo = open(folder)?;
    let tree = tree_of(&repo, tip)?;
    write_index(&repo, tree)
}

/// Clears up after a rewrite that was cut off. The caller holds the lock of the
/// home, because another program may be in the middle of one.
pub fn settle(folder: &Path) -> Result<()> {
    restore(folder)?;
    // With a history in place, the old one was only waiting to be deleted.
    for rest in [OLD, NEW].map(|name| folder.join(name)) {
        if rest.exists() {
            fs::remove_dir_all(&rest).map_err(Error::io(&rest))?;
        }
    }
    Ok(())
}

/// Goes back to the old history when a rewrite was cut off before the new one
/// was in place.
fn restore(folder: &Path) -> Result<()> {
    let (git, aside) = (folder.join(".git"), folder.join(OLD));
    if aside.exists() && !git.exists() {
        fs::rename(&aside, &git).map_err(Error::io(&git))?;
    }
    Ok(())
}

fn open(folder: &Path) -> Result<gix::Repository> {
    restore(folder)?;
    let git = folder.join(".git");
    if git.exists() {
        gix::open(folder).map_err(Error::git)
    } else {
        gix::init(folder).map_err(Error::git)
    }
}

fn head(repo: &gix::Repository) -> Result<Option<ObjectId>> {
    let head = repo.head().map_err(Error::git)?;
    if head.is_unborn() {
        return Ok(None);
    }
    Ok(Some(repo.head_id().map_err(Error::git)?.detach()))
}

fn read_commit(repo: &gix::Repository, id: ObjectId) -> Result<Commit> {
    let object = repo.find_object(id).map_err(Error::git)?;
    let commit = object.try_into_commit().map_err(Error::git)?;
    let commit = commit.decode().map_err(Error::git)?;
    commit.into_owned().map_err(Error::git)
}

fn tree_of(repo: &gix::Repository, commit: ObjectId) -> Result<ObjectId> {
    Ok(read_commit(repo, commit)?.tree)
}

fn read_tree(repo: &gix::Repository, id: ObjectId) -> Result<Tree> {
    let object = repo.find_object(id).map_err(Error::git)?;
    let tree = object.try_into_tree().map_err(Error::git)?;
    let tree = tree.decode().map_err(Error::git)?;
    Ok(tree.into())
}

fn read_blob(repo: &gix::Repository, id: ObjectId) -> Result<Vec<u8>> {
    Ok(repo.find_object(id).map_err(Error::git)?.detach().data)
}

fn write_tree(repo: &gix::Repository, mut entries: Vec<Entry>) -> Result<ObjectId> {
    entries.sort();
    let tree = Tree { entries };
    Ok(repo.write_object(&tree).map_err(Error::git)?.detach())
}

/// Lets `git status` and `git diff` work in the folder.
fn write_index(repo: &gix::Repository, tree: ObjectId) -> Result<()> {
    let mut index = repo.index_from_tree(&tree).map_err(Error::git)?;
    let options = gix::index::write::Options::default();
    index.write(options, Default::default()).map_err(Error::git)
}

/// Stores the files under `folder`. With `keep`, whatever is in the `old` tree
/// and missing from the folder is stored again.
fn snapshot(
    repo: &gix::Repository,
    folder: &Path,
    old: Option<ObjectId>,
    keep: bool,
) -> Result<ObjectId> {
    let old = old.map(|id| read_tree(repo, id)).transpose()?;
    let old = old.map_or_else(Vec::new, |tree| tree.entries);
    let mut entries = Vec::new();
    for file in fs::read_dir(folder).map_err(Error::io(folder))? {
        let file = file.map_err(Error::io(folder))?;
        let name = file.file_name();
        let Some(name) = name.to_str().filter(|name| !name.starts_with('.')) else {
            continue;
        };
        let kind = file.file_type().map_err(Error::io(folder))?;
        let before = old.iter().find(|e| e.filename == name && e.mode.is_tree());
        let (mode, oid) = if kind.is_dir() {
            let keep = keep || name == "episodes";
            let tree = snapshot(repo, &file.path(), before.map(|e| e.oid), keep)?;
            (EntryKind::Tree, tree)
        } else if kind.is_file() {
            let bytes = crate::file::read_bytes(&file.path())?;
            let blob = repo.write_blob(bytes).map_err(Error::git)?.detach();
            (EntryKind::Blob, blob)
        } else {
            continue;
        };
        entries.push(Entry {
            mode: EntryMode::from(mode),
            filename: name.into(),
            oid,
        });
    }
    for entry in old {
        let missing = !entries.iter().any(|e| e.filename == entry.filename);
        if missing && (keep || entry.filename == "episodes") {
            entries.push(entry);
        }
    }
    write_tree(repo, entries)
}

struct Rewriter<'a, F> {
    old: &'a gix::Repository,
    new: &'a gix::Repository,
    change: F,
    /// Commits that are done, and their new IDs.
    seen: HashMap<ObjectId, ObjectId>,
}

impl<F: Fn(&str, &[u8]) -> Option<Vec<u8>>> Rewriter<'_, F> {
    /// Rewrites a commit after all of its ancestors.
    fn commits(&mut self, tip: ObjectId) -> Result<ObjectId> {
        let mut waiting = vec![tip];
        while let Some(id) = waiting.last().copied() {
            let mut commit = read_commit(self.old, id)?;
            let parents = commit.parents.iter().copied();
            let ready = waiting.len();
            waiting.extend(parents.filter(|parent| !self.seen.contains_key(parent)));
            if waiting.len() > ready {
                continue;
            }
            waiting.pop();
            commit.tree = self.tree("", commit.tree)?;
            for parent in &mut commit.parents {
                if let Some(new) = self.seen.get(parent) {
                    *parent = *new;
                }
            }
            let bytes = commit.message.to_vec();
            if let Some(message) = (self.change)("", &bytes) {
                commit.message = message.into();
            }
            // A signature would no longer match.
            commit.extra_headers.clear();
            let new = self.new.write_object(&commit).map_err(Error::git)?;
            self.seen.insert(id, new.detach());
        }
        Ok(self.seen[&tip])
    }

    fn tree(&self, prefix: &str, id: ObjectId) -> Result<ObjectId> {
        let mut entries = read_tree(self.old, id)?.entries;
        for entry in &mut entries {
            let path = format!("{prefix}{}", entry.filename);
            if entry.mode.is_tree() {
                entry.oid = self.tree(&format!("{path}/"), entry.oid)?;
            } else if !entry.mode.is_commit() {
                let bytes = read_blob(self.old, entry.oid)?;
                let bytes = (self.change)(&path, &bytes).unwrap_or(bytes);
                entry.oid = self.new.write_blob(bytes).map_err(Error::git)?.detach();
            }
        }
        write_tree(self.new, entries)
    }
}
