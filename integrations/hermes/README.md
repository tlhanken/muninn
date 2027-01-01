# Muninn for Hermes

With this plugin, Muninn is the memory of [Hermes](https://github.com/NousResearch/hermes-agent):

- Every conversation starts with the facts that are always needed.
- Each request brings along what was said about it before, and reminders that fit.
- Every turn is saved, with who wrote it.
- The model gets five tools: `muninn_search`, `muninn_keep`, `muninn_remind`,
  `muninn_finish_reminder` and `muninn_timeline`.

It needs a Hermes with the plugin SDK (`hermes_sdk`). It was tried with Hermes at
commit 2e9eb4e, and with a stand-in for the model, never yet with a real one.

## Install on NixOS or with Home Manager

```nix
imports = [inputs.muninn.nixosModules.default]; # or homeManagerModules.default

services.muninn-hermes.settings = {
  home = "/var/lib/hermes/muninn";
  owner = "p_robin";
  clearance = "private";
};
```

This adds the plugin to `services.hermes-agent` and selects it. All settings below
can stand there. They land in the Nix store, which everybody on the computer can
read. A `muninn.json` in the Hermes home counts before them.

## Install by hand

Copy `muninn/` to `$HERMES_HOME/plugins/muninn/`, set `memory.provider` to `muninn`
in `config.yaml`, and write `$HERMES_HOME/muninn.json`:

    {
      "command": "/path/to/muninn",
      "home": "~/muninn",
      "agent": "a_hermes",
      "owner": "p_robin",
      "clearance": "private",
      "people": {"telegram:123456": "p_robin", "telegram:234567": "p_sam"},
      "chats": {"telegram:-100200": ["p_robin", "p_sam"]}
    }

## First steps

Muninn's folder and the people in it are made once, as the user Hermes runs as:

    muninn init --home ~/muninn
    muninn person p_robin Robin --home ~/muninn
    muninn person a_hermes Hermes --home ~/muninn

Until that is done, Hermes works without this memory and tells you why. Back the
folder up by itself. A backup of Hermes does not hold it. Hermes also keeps small notes of
its own, and goes on doing so.

## Settings

- `owner` is who types on the command line.
- `people` gives the Muninn ID of each account that sends messages, as `platform:account`.
  The same account on another platform can be somebody else.
- `chats` lists everyone in each group chat. A chat or speaker that is not listed
  is neither saved nor offered anything, because a wrong guess would show one
  person's memories to another. The same holds for bots, web hooks and scheduled jobs.
- `clearance` says what the model may read. Leave it out, and only entries marked
  `open` are offered. Use `private` for a provider that keeps no data, and
  `keep-local` only for a model on your own hardware.

In a chat app, only a message of a single line counts as typed by you. Hermes puts quotes,
forwarded texts, files and what others said before into the message itself, on lines of
their own, so a longer message is saved as pasted: a search finds it, and nothing becomes a
fact without your `muninn confirm`. One thing cannot be told apart: Telegram says that a
text was forwarded, and Hermes does not pass that on. A forwarded single line counts as yours.

Turns wait in `$HERMES_HOME/muninn-queue/` until Muninn has them. A file that ends
in `.refused` holds a turn that Muninn would not take. The log says why.

## Behind Gate

A Hermes in a sandbox of Gladsheim reaches Muninn through Gate. Its whole
`muninn.json` is then:

    {"gate": "http://127.0.0.1:4000/muninn"}

The key comes from the variable `GATE_KEY`, or the one that `gate_key` names. Gate
says who is present and what the model may read. It cannot tell typed words from
others, so nothing saved this way is trusted until `muninn confirm`, and until then
only a search finds it.

`inputs.muninn.lib.withMuninn` takes the package of Hermes and returns it with this
plugin inside.

## Tests

`test_hermes.py` runs the real `hermes` program, with a stand-in for the model:

    HERMES=/path/to/hermes MUNINN=/path/to/muninn python3 -m unittest discover -s integrations/hermes/tests -p test_hermes.py

`test_provider.py` runs the plugin in Hermes's memory manager and needs the Python of Hermes:

    MUNINN=/path/to/muninn python -m unittest discover -s integrations/hermes/tests -p test_provider.py

After a change to the tools, `hermes plugins manifest integrations/hermes/muninn`
updates the list in `plugin.yaml`.
