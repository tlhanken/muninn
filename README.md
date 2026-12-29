# Muninn

Plain-text memory for people and agents. Every fact lives in a Markdown file
you can read, edit and compare. This branch is version 2, written in Rust.
Version 1 is on `main`.

Version 2 is at Phase 1. It saves conversations word for word, searches them by
words and connects to agents. It does not pull facts out of conversations yet.
It has only been used with made-up data, so keep real conversations out for now.

## A page

    ---
    id: p_robin
    format: 1
    type: person
    title: Robin
    ---

    # Robin

    ## Facts

    - [f_1] drinks tea in the morning {since:2026-10 learned:2026-10-18 by:p_robin via:stated conf:high level:private trust:yes ev:ep_0518#L42-43}

    ## Relations

    - [r_1] child_of → [[Sam]] {learned:2026-10-18 by:p_robin via:stated conf:high level:private trust:yes ev:ep_0518#L44}

- A fact with no `level` is private. A fact with no `trust` is untrusted.
- An untrusted fact can be `medium` at most.
- Links work as in Obsidian and are written once. Sam's page finds this one as
  a backlink.

## A conversation

    ## m_1 p_robin {at:2026-10-18T08:00:00Z source:typed level:private trust:yes sum:…}
    > drinks tea

Every conversation is saved in the space of exactly the people who heard it. A
space is a folder and a Git repository of its own. The search index is one file
that is rebuilt from the folders whenever it is missing.

## Use it

    export MUNINN_HOME=~/muninn
    muninn init
    muninn person p_robin Robin
    muninn person a_claude Claude
    muninn search "when is piano" --people p_robin --clearance private

`muninn --help` lists the rest. To give an agent memory tools over the Model
Context Protocol, start this from the agent's settings:

    muninn mcp --home ~/muninn --people p_robin,a_claude --as a_claude --clearance private

`--people` and `--clearance` decide what the agent can find, and it cannot change
them. `muninn serve` does the same for many agents at once, for a program called
Gate that vouches for each of them. Gate is not built yet; see
[its design](.bloomery/specs/MUNINN/MCP/design/gate.md). For Hermes, see [integrations/hermes](integrations/hermes/README.md).

`muninn check FOLDER` lists problems in pages and changes nothing. Pages without a
format number are read as version 1: only their links are checked.

## Measure it

    muninn eval packages/rust/libs/muninn-eval/golden --gate

[docs/baseline.md](docs/baseline.md) holds the result that later layers have to beat.

## Build it

The workspace uses [Bloomery](https://github.com/actionable-work/bloomery) and Nix.

    nix develop
    bloomery check

The requirements are in `.bloomery/specs`, and each one names its tests.
