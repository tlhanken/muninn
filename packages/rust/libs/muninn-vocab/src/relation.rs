//! The relations that may join two pages.

use crate::PageType::{self, Agent, Concept, Event, Group, Period, Person, Place, Source, Thing};

const PEOPLE: &[PageType] = &[Person];
const ACTORS: &[PageType] = &[Person, Agent, Group];
const GROUPS: &[PageType] = &[Group];
const PLACES: &[PageType] = &[Place];
const THINGS: &[PageType] = &[Thing];
const CONCEPTS: &[PageType] = &[Concept];
const EVENTS: &[PageType] = &[Event];
const PERIODS: &[PageType] = &[Period];
const LOCATED: &[PageType] = &[Person, Agent, Group, Place, Thing, Event];
const ANY: &[PageType] = PageType::ALL;
const CAUSES: &[PageType] = &[Event, Person, Agent, Group, Thing];
const ORIGINS: &[PageType] = &[Person, Agent, Group, Source];

struct Definition {
    name: &'static str,
    inverse: Option<Relation>,
    from: &'static [PageType],
    to: &'static [PageType],
}

macro_rules! relations {
    ($($variant:ident $name:literal: $from:ident => $to:ident $(, inverse $inverse:ident)?;)+) => {
        /// A relation between two pages, read from the page it is written on.
        #[derive(Clone, Copy, Debug, Eq, Hash, Ord, PartialEq, PartialOrd)]
        pub enum Relation { $(#[doc = concat!("Written `", $name, "`.")] $variant,)+ }

        impl Relation {
            /// Every relation.
            pub const ALL: &'static [Self] = &[$(Self::$variant,)+];
        }

        const DEFINITIONS: &[Definition] = &[$(Definition {
            name: $name,
            inverse: relations!(@inverse $($inverse)?),
            from: $from,
            to: $to,
        },)+];
    };
    (@inverse) => { None };
    (@inverse $inverse:ident) => { Some(Relation::$inverse) };
}

relations! {
    ParentOf "parent_of": PEOPLE => PEOPLE, inverse ChildOf;
    ChildOf "child_of": PEOPLE => PEOPLE, inverse ParentOf;
    SpouseOf "spouse_of": PEOPLE => PEOPLE, inverse SpouseOf;
    SiblingOf "sibling_of": PEOPLE => PEOPLE, inverse SiblingOf;
    GuardianOf "guardian_of": PEOPLE => PEOPLE, inverse WardOf;
    WardOf "ward_of": PEOPLE => PEOPLE, inverse GuardianOf;
    Knows "knows": ACTORS => ACTORS;
    FriendOf "friend_of": ACTORS => ACTORS, inverse FriendOf;
    MemberOf "member_of": ACTORS => GROUPS, inverse HasMember;
    HasMember "has_member": GROUPS => ACTORS, inverse MemberOf;
    ReportsTo "reports_to": ACTORS => ACTORS, inverse Manages;
    Manages "manages": ACTORS => ACTORS, inverse ReportsTo;
    WorksFor "works_for": ACTORS => ACTORS, inverse Employs;
    Employs "employs": ACTORS => ACTORS, inverse WorksFor;
    RoleIn "role_in": ACTORS => ANY;
    LivesAt "lives_at": ACTORS => PLACES;
    LocatedIn "located_in": LOCATED => PLACES;
    PartOf "part_of": ANY => ANY;
    Owns "owns": ACTORS => ANY, inverse OwnedBy;
    OwnedBy "owned_by": ANY => ACTORS, inverse Owns;
    Uses "uses": ANY => ANY;
    DependsOn "depends_on": ANY => ANY;
    RunsOn "runs_on": THINGS => THINGS, inverse Hosts;
    Hosts "hosts": THINGS => THINGS, inverse RunsOn;
    Broader "broader": CONCEPTS => CONCEPTS, inverse Narrower;
    Narrower "narrower": CONCEPTS => CONCEPTS, inverse Broader;
    Related "related": CONCEPTS => CONCEPTS, inverse Related;
    Participant "participant": EVENTS => ACTORS;
    LocatedAt "located_at": EVENTS => PLACES;
    OccurredOn "occurred_on": EVENTS => PERIODS;
    SubEventOf "sub_event_of": EVENTS => EVENTS;
    CausedBy "caused_by": EVENTS => CAUSES;
    Likes "likes": ACTORS => ANY;
    Dislikes "dislikes": ACTORS => ANY;
    Prefers "prefers": ACTORS => ANY;
    ExpertIn "expert_in": ACTORS => ANY;
    CustodianOf "custodian_of": ACTORS => ANY;
    DerivedFrom "derived_from": ANY => ANY;
    AttributedTo "attributed_to": ANY => ORIGINS;
    RelatedTo "related_to": ANY => ANY;
}

impl Relation {
    const fn definition(self) -> &'static Definition {
        &DEFINITIONS[self as usize]
    }

    /// The name used in files.
    pub const fn as_str(self) -> &'static str {
        self.definition().name
    }

    /// Reads the name used in files. Matching is exact.
    pub fn parse(name: &str) -> Option<Self> {
        Self::ALL.iter().copied().find(|r| r.as_str() == name)
    }

    /// The same relation read from the other page, when it has a name.
    pub const fn inverse(self) -> Option<Self> {
        self.definition().inverse
    }

    /// Whether the relation may join these page types, in this direction.
    pub fn allows(self, from: PageType, to: PageType) -> bool {
        let definition = self.definition();
        definition.from.contains(&from) && definition.to.contains(&to)
    }
}

impl std::fmt::Display for Relation {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(self.as_str())
    }
}
