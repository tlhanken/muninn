# Schema

Models that extract facts must answer in a fixed shape. That shape is a JSON Schema generated from the Rust types and committed to the repo. A test compares the two, so they cannot drift apart. The Hermes adapter reads the same file.
