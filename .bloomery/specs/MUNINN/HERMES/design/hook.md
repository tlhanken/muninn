# Hook

The adapter in `integrations/hermes` calls `muninn hook` once for each request. It writes every turn to a queue on disk first, so an outage costs nothing.

The adapter is written in Python because Hermes loads Python plugins. Its own tests are run separately and have not been run inside Hermes.
