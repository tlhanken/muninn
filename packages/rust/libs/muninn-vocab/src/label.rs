//! The words used in the labels of a fact.

use crate::words;

words! {
    /// Which models may read a fact. Later values are stricter.
    Level {
        /// Any model may read it.
        Open => "open",
        /// Only models that promise not to keep data.
        Private => "private",
        /// Only models on the owner's own hardware.
        KeepLocal => "keep-local",
    }
}

impl Level {
    /// The level of a fact resting on evidence with these levels. No evidence
    /// means private.
    pub fn strictest(levels: impl IntoIterator<Item = Self>) -> Self {
        levels.into_iter().max().unwrap_or(Self::Private)
    }
}

words! {
    /// Whether a fact was typed or confirmed by a person who may state it.
    Trust {
        /// Not confirmed. It is never recalled without being asked for.
        Untrusted => "no",
        /// Typed or confirmed by its owner.
        Trusted => "yes",
    }
}

impl Trust {
    /// The trust of a fact resting on evidence with this trust. No evidence
    /// means untrusted.
    pub fn combined(evidence: impl IntoIterator<Item = Self>) -> Self {
        evidence.into_iter().min().unwrap_or(Self::Untrusted)
    }
}

words! {
    /// How likely a fact is to be right. Later values are surer.
    Confidence {
        /// Little support.
        Low => "low",
        /// Mentioned in passing, or untrusted.
        Medium => "medium",
        /// Well supported.
        High => "high",
        /// Confirmed by its owner.
        Confirmed => "confirmed",
    }
}

words! {
    /// How a fact arrived.
    Via {
        /// Said by the person it is about.
        Stated => "stated",
        /// Said by someone else.
        Reported => "reported",
        /// Read in a source.
        Read => "read",
        /// Seen by a tool.
        Observed => "observed",
        /// Worked out by an agent.
        Inferred => "inferred",
    }
}

words! {
    /// A special state of a fact.
    Flag {
        /// Conflicts with another fact and nobody has settled it.
        Contested => "contested",
        /// Repeated from someone else and not established.
        Claim => "claim",
        /// Kept, but only shown when asked for.
        Suppressed => "suppressed",
    }
}

words! {
    /// Whether a fact is known from the start of every conversation. Later
    /// values come first.
    Keep {
        /// While there is room.
        Listed => "yes",
        /// Always, because a person wrote or pinned it.
        Pinned => "pinned",
    }
}

words! {
    /// How a message reached Muninn.
    Origin {
        /// Typed by a person who was present.
        Typed => "typed",
        /// Pasted by a person, so the words may be someone else's.
        Pasted => "pasted",
        /// Returned by a tool.
        Tool => "tool",
        /// Written by an agent.
        Agent => "agent",
        /// Brought in from older notes or another program.
        Imported => "imported",
    }
}

impl Origin {
    /// Only typed words are trusted without a person confirming them.
    pub const fn trust(self) -> Trust {
        match self {
            Self::Typed => Trust::Trusted,
            Self::Pasted | Self::Tool | Self::Agent | Self::Imported => Trust::Untrusted,
        }
    }
}
