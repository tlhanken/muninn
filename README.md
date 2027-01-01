# Muninn

Plain-text memory for people and agents. Every fact lives in a Markdown file
you can read, edit and compare. This branch is version 2, written in Rust.
Version 1 is on `main`.

Version 2 is at Phase 2. It saves conversations word for word, connects to agents,
and can use a language model to file facts on pages. Every fact quotes the words
it comes from. So far it has only been tested with made-up data and a stand-in
for the model, so keep real conversations out for now.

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

## Facts from conversations

`muninn catalog` asks a language model for facts in conversations that have ended.
The model only proposes. Code checks each quote, works out who said it, and
decides what is trusted. What is refused is listed in `catalog.md` next to the
conversation, and every cost is in `registry/spending.md`.

The model is named in `registry/model.toml` in the home. For a cloud model:

    address = "https://openrouter.ai/api/v1"
    model = "deepseek/deepseek-v4.1-flash-1214"
    key_file = "/home/robin/.config/muninn/key"
    clearance = "open"
    daily_limit_usd = 0.50
    # For when a reply does not say what it cost. Look the prices up.
    input_usd = 0.15
    output_usd = 0.60

    [extra.provider]
    zdr = true

`clearance` is the strictest level the model may read, and `keep-local` belongs only
to a model on your own computer. The key file holds just the key and has to be
`chmod 600`. For another model, change this file.

Agents may learn two skills about the same work. With `merge_skills = true`, a dream asks the
model about pairs that look alike and makes one of two. It is off until you turn it on.
`muninn skill overlaps` lists the pairs without a model, and `muninn skill undo` takes two apart
again.

To find out why an answer was bad, add `keep_questions = true`. Full questions and answers
are then kept for 14 days in `questions.kept` in the home, and hold what people said.
Each prompt is in `registry/prompts`.

    muninn catalog
    muninn catalog --again ep_20261018_b5606cce
    muninn confirm f_1 --by p_robin

## Search by meaning

Word search misses a question that uses other words. A small open model can find those too. It
runs on your own computer and sends nothing anywhere. This fetches it (90 MB) and prints the
line for `registry/meaning.toml` that turns it on:

    scripts/get-meaning-model.sh

After a large import, `muninn learn` reads everything at once instead of a little each time.

## Search with QMD

[QMD](https://github.com/tobi/qmd) finds more than either of the above, and runs on your own
computer too. It needs Node 22 or later. This installs it with its search model (330 MB) and
prints the lines for `registry/qmd.toml` that turn it on:

    scripts/get-qmd.sh

QMD only searches. Muninn decides what it may look at and checks every result, and your files
stay the only place where anything is kept. It has not been tried on NixOS yet, where the
programs that npm downloads may not start.

## Use it

    export MUNINN_HOME=~/muninn
    muninn init
    muninn person p_robin Robin
    muninn person a_claude Claude
    muninn search "when is piano" --people p_robin --clearance private

    muninn remember "Piano is on Tuesday" --by p_robin --people p_robin
    muninn conversations --people p_robin --clearance private
    muninn recall "when is piano" --people p_robin --clearance private
    muninn correct f_1 "Piano is on Wednesday" --by p_robin
    muninn forget f_1 --by p_robin
    muninn timeline Robin --on 2024 --people p_robin --clearance private

`recall` shows what an agent would be offered. `correct` keeps the old fact in History,
and `forget` hides a fact but keeps its line. Every command prints one JSON document with
`--json`, and exits with 0 when all is well, 1 when it found a problem and 2 when it could
not run. `muninn COMMAND --help` explains one command.

`timeline` tells how something changed, and with `--on` what was true in a year, month or day.

`muninn dream` files new conversations, sums up months and looks for double pages.
`muninn dream log --people p_robin --clearance private` shows what the latest dreams did and how
to undo it. To dream every night at 4:00, see [integrations/systemd](integrations/systemd/README.md).

`muninn --help` lists the rest. To give an agent memory tools over the Model
Context Protocol, start this from the agent's settings:

    muninn mcp --home ~/muninn --people p_robin,a_claude --as a_claude --clearance private

`--people` and `--clearance` decide what the agent can find, and it cannot change
them. `muninn serve` does the same for many agents at once, for a program called
Gate that vouches for each of them; see
[the design](.bloomery/specs/MUNINN/MCP/design/gate.md). For Hermes, see [integrations/hermes](integrations/hermes/README.md).

`muninn check FOLDER` lists problems in pages and changes nothing. Pages without a
format number are read as version 1: only their links are checked.

## Measure it

    muninn eval packages/rust/libs/muninn-eval/golden --gate
    muninn eval packages/rust/libs/muninn-eval/golden-hard --gate --qmd FILE --model model.toml

`--qmd FILE` measures QMD, where FILE is a copy of `registry/qmd.toml`.
`scripts/compare-models.sh` does the second one with three cheap cloud models.

The second one files facts with a model first and compares them with the best search that needs none.
`muninn eval packages/rust/libs/muninn-eval/golden-dreams --gate --model model.toml` measures the
two questions that only a dream asks.
[docs/baseline.md](docs/baseline.md) holds the results that later layers have to beat.

## Build it

The workspace uses [Bloomery](https://github.com/actionable-work/bloomery) and Nix.

    nix develop
    just build
    just check
    just help
    just run people

The requirements are in `.bloomery/specs`, and each one names its tests.
