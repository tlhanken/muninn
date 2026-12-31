//! What is offered beyond what fits the question's words.

use std::fs;

use muninn_format::{Fact, FactDate, Labels, Page, RelationLine};
use muninn_index::{Engine, Found, Index, Item, Work};
use muninn_store::{Home, NewEntry, Visit, end, save};
use muninn_transcript::Timestamp;
use muninn_vocab::{Confidence, Level, Origin, PageType, Trust, Via};
use tempfile::TempDir;

fn at(minutes: i64) -> Timestamp {
    Timestamp::from_unix(1_792_310_400 + minutes * 60)
}

fn visit(session: &str, people: &[&str], clearance: Level) -> Visit {
    Visit {
        session: session.to_owned(),
        people: people.iter().map(|id| (*id).to_owned()).collect(),
        clearance,
    }
}

struct Desk {
    _folder: TempDir,
    home: Home,
}

impl Desk {
    fn new() -> Self {
        let folder = TempDir::new().expect("a folder");
        let home = Home::create(&folder.path().join("home"), at(0)).expect("a home");
        let lock = home.lock().expect("the lock");
        for id in ["p_robin", "p_sam"] {
            lock.add_person(id, id, at(0)).expect("a person");
        }
        drop(lock);
        Self {
            _folder: folder,
            home,
        }
    }

    fn say(&self, session: &str, text: &str, level: Level, origin: Option<Origin>) -> String {
        let entry = NewEntry {
            by: "p_robin".to_owned(),
            text: text.to_owned(),
            origin,
            level: Some(level),
            at: None,
            key: None,
        };
        let lock = self.home.lock().expect("the lock");
        let talk = visit(session, &["p_robin"], Level::KeepLocal);
        let saved = save(&lock, &talk, vec![entry], at(0)).expect("saved");
        end(&lock, &talk, at(0)).expect("closed");
        saved.stored.first().expect("an entry").clone()
    }

    /// A page with one fact and maybe one relation, resting on one entry.
    fn page(&self, id: &str, title: &str, link: Option<&str>, evidence: &str) {
        let labels = Labels {
            since: None,
            until: None,
            learned: FactDate::parse("2026-10-18").expect("a date"),
            by: "p_robin".to_owned(),
            via: Via::Stated,
            conf: Confidence::High,
            written_level: Some(Level::Open),
            written_trust: Some(Trust::Trusted),
            ev: vec![evidence.to_owned()],
            seen: None,
            replaced_by: None,
            keep: None,
            flag: None,
        };
        let mut page = Page::create(id, PageType::Thing, title).expect("a page");
        let fact = Fact::new(format!("f_{id}"), format!("fact of {id}"), labels.clone());
        page.add_fact(&fact.expect("a fact"));
        if let Some(target) = link {
            let link = RelationLine::new(format!("r_{id}"), "part_of", None, target, labels);
            page.add_relation(&link.expect("a relation"));
        }
        let folder = self.home.spaces().expect("spaces")[0].pages_folder();
        fs::create_dir_all(&folder).expect("a folder");
        fs::write(folder.join(format!("{id}.md")), page.to_string()).expect("a page");
    }

    fn offer(&self, visit: &Visit, work: &Work<'_>) -> Found {
        let lock = self.home.lock().expect("the lock");
        let index = Index::open(&lock, Engine::Words).expect("an index");
        index.preview(&lock, visit, work).expect("an answer")
    }
}

/// Each recommendation as `REASON: ID`.
fn lines(found: &Found) -> Vec<String> {
    let recommended = found.recommended.iter();
    recommended
        .map(|one| format!("{}: {}", one.why, one.item.id()))
        .collect()
}

fn robin() -> Visit {
    visit("now", &["p_robin"], Level::Open)
}

fn work<'a>(question: &'a str, project: Option<&'a str>) -> Work<'a> {
    Work {
        question,
        limit: 2,
        project,
        ..Work::default()
    }
}

#[cfg_attr(any(), bloomery("MUNINN-RECALL-RECOMMEND-001"))]
#[test]
fn earlier_requests_give_a_short_one_its_meaning() {
    let desk = Desk::new();
    let place = desk.say("1", "The greenhouse pump leaks", Level::Open, None);
    let earlier = ["Look at the greenhouse".to_owned()];
    let mut ask = work("Now do the other one", None);
    assert_eq!(desk.offer(&robin(), &ask), Found::default());
    ask.earlier = &earlier;
    let found = desk.offer(&robin(), &ask);
    assert_eq!(found.entries, []);
    assert_eq!(
        lines(&found),
        [format!("fits what was asked before: {place}")]
    );
}

#[cfg_attr(any(), bloomery("MUNINN-RECALL-RECOMMEND-002"))]
#[test]
fn the_project_brings_its_facts_its_neighbours_and_its_mentions() {
    let desk = Desk::new();
    let place = desk.say("1", "Zebra", Level::Open, None);
    let told = desk.say("2", "The garden planner needs tests", Level::Open, None);
    desk.page("planner", "Garden Planner", Some("Homestead"), &place);
    desk.page("homestead", "Homestead", None, &place);
    desk.page("pump", "Pump", Some("Garden Planner"), &place);
    desk.page("boat", "Boat", None, &place);
    // The folder's name is spelled in another way than the page's title.
    let found = desk.offer(&robin(), &work("Go on", Some("garden-planner")));
    assert_eq!(
        lines(&found),
        [
            "about Garden Planner: f_planner",
            "linked to Garden Planner: f_homestead",
            &format!("mentions garden planner: {told}"),
            "about Garden Planner: r_planner",
            "linked to Garden Planner: f_pump",
        ]
    );
    // A page that the request names counts in the same way.
    let found = desk.offer(&robin(), &work("Sell the boat!", None));
    assert_eq!(found.facts.len(), 1);
    assert_eq!(found.recommended, []);
    // A folder that could belong to anything says nothing.
    desk.say("3", "The code of the door", Level::Open, None);
    assert_eq!(
        desk.offer(&robin(), &work("Go on", Some("code"))),
        Found::default()
    );
}

#[cfg_attr(any(), bloomery("MUNINN-RECALL-RECOMMEND-003"))]
#[test]
fn recommendations_follow_every_rule_of_recall() {
    let desk = Desk::new();
    let open = desk.say("1", "Zebra", Level::Open, None);
    let private = desk.say("2", "The kiln is broken", Level::Private, None);
    desk.say("3", "The kiln is on sale", Level::Open, Some(Origin::Tool));
    desk.say("now", "The kiln is mine", Level::Open, None);
    // The fact and the link to it rest on private words.
    desk.page("kiln", "Kiln", Some("Shed"), &private);
    desk.page("shed", "Shed", None, &open);
    let ask = |people: &[&str], clearance| {
        let talk = visit("now", people, clearance);
        lines(&desk.offer(&talk, &work("Go on", Some("kiln"))))
    };
    assert_eq!(
        ask(&["p_robin"], Level::Private),
        [
            "about Kiln: f_kiln",
            "linked to Kiln: f_shed",
            &format!("mentions kiln: {private}"),
            "about Kiln: r_kiln",
        ]
    );
    // Not even the link shows that there is something.
    assert_eq!(ask(&["p_robin"], Level::Open), [""; 0]);
    assert_eq!(ask(&["p_robin", "p_sam"], Level::Private), [""; 0]);
}

#[cfg_attr(any(), bloomery("MUNINN-RECALL-RECOMMEND-004"))]
#[test]
fn nothing_is_offered_twice_and_only_a_few_at_once() {
    let desk = Desk::new();
    let mut places = Vec::new();
    for n in 0..9 {
        places.push(desk.say(&n.to_string(), "The kiln again", Level::Open, None));
    }
    let first = desk.offer(&robin(), &work("kiln", Some("kiln")));
    assert_eq!((first.entries.len(), first.recommended.len()), (2, 5));
    let entry = |one: &muninn_index::Recommended| match &one.item {
        Item::Entry(hit) => format!("{}#m_{}", hit.episode, hit.number),
        Item::Fact(fact) => fact.id.clone(),
    };
    let mut seen: Vec<_> = first.recommended.iter().map(entry).collect();
    for hit in &first.entries {
        seen.push(format!("{}#m_{}", hit.episode, hit.number));
    }
    let again = Work {
        seen: &seen,
        ..work("kiln", Some("kiln"))
    };
    let second = desk.offer(&robin(), &again);
    let mut all = seen.clone();
    all.extend(second.recommended.iter().map(entry));
    for hit in &second.entries {
        all.push(format!("{}#m_{}", hit.episode, hit.number));
    }
    all.sort_unstable();
    places.sort_unstable();
    assert_eq!(all, places);
}
