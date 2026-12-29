# Recommend

A request such as "now do the other one" says little by itself. A program can therefore also send what the person asked for before, the project's name and what it was offered already. Muninn then recommends up to five more memories, each with a reason. No model decides here. There are four rules:

1. "fits what was asked before": one more search, with the earlier requests and this one together.
2. "about NAME": what is known about a page that is named like the project, or that a request names. Spelling does not matter: `garden-planner` is the page Garden Planner.
3. "linked to NAME": what is known about pages one link away from those, in either direction. The people present are left out, because everything is linked to them.
4. "mentions NAME": the newest conversations that name the project. Folder names such as `src` and `code` are skipped.

One is taken from each rule in turn. All of them follow the rules for what Muninn offers by itself. A link counts only if the conversation may see it, so a reason never shows that a hidden link exists.

These rules are an assumed default. How much they help with real work has not been measured.
