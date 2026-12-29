# Types

The page types and relations are Rust types, because extraction, dreaming and custom decision logic all depend on them.

- Page types: person, agent, group, place, thing, concept, event, episode, source, relationship, procedure, intention, schema and period.
- An episode is a conversation. An event is something that happened or will happen. Several episodes can mention one event.
- Each relation lists the page types it may join and the name of its inverse.
- Anything that fits no relation is stored as `related_to` with a text label, so nothing is lost and nothing is invented.
