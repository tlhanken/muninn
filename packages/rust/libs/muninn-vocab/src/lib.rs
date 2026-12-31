//! Every word Muninn may use in a file, as Rust types.
//!
//! Extraction, nightly work and custom decision logic all build on these types,
//! so a new page type or relation is added here and nowhere else.

mod label;
mod page_type;
mod relation;
mod schema;

pub use label::{Confidence, Flag, Keep, Level, Origin, Trust, Via};
pub use page_type::PageType;
pub use relation::Relation;
pub use schema::extraction_schema;

/// Defines an enum whose variants are each written as one fixed word.
macro_rules! words {
    ($(#[$meta:meta])* $name:ident { $($(#[$vmeta:meta])* $variant:ident => $word:literal,)+ }) => {
        $(#[$meta])*
        #[derive(Clone, Copy, Debug, Eq, Hash, Ord, PartialEq, PartialOrd)]
        pub enum $name { $($(#[$vmeta])* $variant,)+ }

        impl $name {
            /// Every value, in order.
            pub const ALL: &'static [Self] = &[$(Self::$variant,)+];

            /// The word used in files.
            pub const fn as_str(self) -> &'static str {
                match self { $(Self::$variant => $word,)+ }
            }

            /// Reads the word used in files. Matching is exact.
            pub fn parse(word: &str) -> Option<Self> {
                match word { $($word => Some(Self::$variant),)+ _ => None }
            }

            /// The value with this place in [`Self::ALL`].
            pub fn numbered(number: u8, otherwise: Self) -> Self {
                Self::ALL.get(usize::from(number)).copied().unwrap_or(otherwise)
            }
        }

        impl std::fmt::Display for $name {
            fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
                f.write_str(self.as_str())
            }
        }
    };
}
use words;
