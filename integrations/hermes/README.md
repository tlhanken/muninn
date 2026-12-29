# Muninn for Hermes

This adapter has been tested against a stand-in for Hermes, not yet against
Hermes itself.

Copy `muninn/` to `$HERMES_HOME/plugins/muninn/` and write
`$HERMES_HOME/muninn.json`:

    {
      "command": "/path/to/muninn",
      "home": "~/muninn",
      "agent": "a_hermes",
      "owner": "p_robin",
      "clearance": "private",
      "people": {"123456": "p_robin", "234567": "p_sam"},
      "chats": {"-100200": ["p_robin", "p_sam"]}
    }

- `owner` is who types on the command line.
- `people` gives the Muninn ID of each account that sends direct messages.
- `chats` lists everyone in each group chat. A chat or speaker that is not listed
  is neither saved nor offered anything, because a wrong guess would show one
  person's memories to another.
- `clearance` says what the model may read. Leave it out, and only entries marked
  `open` are offered. Use `private` for a provider that keeps no data, and
  `keep-local` only for a model on your own hardware.

Turns wait in `$HERMES_HOME/muninn-queue/` until Muninn has them. A file that ends
in `.refused` holds a turn that Muninn would not take. The log says why.

To run the tests:

    MUNINN=/path/to/muninn python3 -m unittest discover integrations/hermes/tests
