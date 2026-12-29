# Muninn

Plain-text memory for people and agents. Every fact lives in a Markdown file
you can read, edit and compare. This branch is version 2, written in Rust.
Version 1 is on `main`.

Version 2 is at Phase 0: the page format and a command that checks it. It does
not save conversations, search or run agents yet.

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

## Use it

    muninn check FOLDER   # list problems; never changes a file
    muninn schema         # print the JSON Schema for extraction

`muninn check` exits with 1 when it finds an error and 2 when it cannot run.
Pages without a format number are read as version 1: only their links are checked.

## Build it

The workspace uses [Bloomery](https://github.com/actionable-work/bloomery) and Nix.

    nix develop
    bloomery check

The requirements are in `.bloomery/specs`, and each one names its tests.
