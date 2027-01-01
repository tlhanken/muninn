# Hook

`muninn hook` answers a program on the same computer that Muninn trusts, such as the
Hermes plugin in `integrations/hermes`. It reads one JSON request per line and writes
one answer per line, until its input ends. One process serves a whole Hermes, so the
search engine is loaded once.

    {"op":"call","session":"s1","people":["a_hermes","p_robin"],"agent":"a_hermes",
     "clearance":"private","tool":"recall","arguments":{"question":"..."}}
    {"op":"end","session":"s1","people":["a_hermes","p_robin"]}

- `call` uses a tool as the MCP server would. The difference is trust: who typed a
  message is believed here, and never from an agent behind Gate.
- `end` closes a conversation.
- An answer is `{"ok":true,"result":...}` or `{"ok":false,"error":{"code","message","retry"}}`.
  `retry` says whether the same request could work later, as when a file is locked.
  The plugin keeps those and sets the others aside. Over MCP the same is said in
  `_meta`, as `muninn/retry`.
- Saving does not need the search engine, so a broken one costs no words.

The plugin writes each turn to a queue on disk first, so an outage costs nothing. It
is in Python because Hermes loads Python. `bloomery check` does not run its tests: see
its README.

`nix/hermes.nix` installs the plugin on NixOS and with Home Manager.
