//! The kinds of page.

use crate::words;

words! {
    /// What a page is about.
    PageType {
        /// A human.
        Person => "person",
        /// An AI agent.
        Agent => "agent",
        /// A household, team or organization.
        Group => "group",
        /// Somewhere.
        Place => "place",
        /// An object, device or piece of software.
        Thing => "thing",
        /// A topic or idea.
        Concept => "concept",
        /// Something that happened or will happen.
        Event => "event",
        /// One conversation. It may talk about many events.
        Episode => "episode",
        /// A book, video, web page or other outside work.
        Source => "source",
        /// A relationship with details of its own, such as a lease.
        Relationship => "relationship",
        /// A skill or routine.
        Procedure => "procedure",
        /// A reminder or follow-up.
        Intention => "intention",
        /// A template with expected slots.
        Schema => "schema",
        /// A month or a longer stretch of life.
        Period => "period",
    }
}
