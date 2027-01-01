# Merging

Agents learn one lesson at a time, so after a while two skills are about the same work. Each then holds half of what an agent should know, and every list carries both. Hermes has a merge step for this, which is off by default. Ours is off too, until `merge_skills = true` stands in `registry/model.toml`.

```
two skills share many words ── no ──> nothing is asked
        │ yes
        ▼
a model: is this one kind of work? ── no, or in doubt ──> noted, and not asked again
        │ yes, with a name and the parts that are there twice
        ▼
Muninn checks the answer and puts the text together ── it does not hold up ──> noted
        │
        ▼
one skill in use, the two put away with all of their files
```

## Who does what

The model only judges. It never writes a line of the new skill, because a small mistake in a rewritten rule would go unnoticed. Muninn puts the text together:

1. The skill that was used more stays whole.
2. Below it, under a heading with its description, comes the other one.
3. What the model named as repeated is left out of the second. Muninn checks each part: at least half of its words must be in the part that stands for it, all of them if it holds a command, and the numbers and words such as `never` must be the same.
4. The name and the description may use only words that are in the two skills.

So the result is longer than what a person would write, and two parts that say the same in other words both stay. An agent that uses the skill can tidy it later, like any other.

## What is never merged

- what a person wrote, changed by hand or wants to keep
- two skills that not the same people, models or agents may use
- two that would be longer than 16,000 bytes together
- a skill that was taken out of a merge

## Taking it back

`muninn skill show NAME` lists what was merged and each part that was left out. `muninn skill undo NAME VERSION` brings both back as they were. Whoever opens one of the old names is told the new one.

`skills/compared.md` in the space names the pairs that were compared, with their versions. Two versions are compared once, so a pair that stays apart costs only one question. A dream asks about five pairs at most.

`muninn skill overlaps` lists the pairs without asking a model. `muninn skill merge NAME OTHER` asks about two skills now, also when merging is off in dreams.

## Limits

- Which pairs look alike is a simple rule: two words in common in names and descriptions, or half of all words. It has not been measured, and neither have the answers of a real model.
- A part can be left out although its heading gave it another meaning, such as the same point under "Do" and under "Avoid". `skill show` names every part that was left out.
- Whether the merged skill helps as much as the two did is not tested here. Huginn can compare work with and without a skill.
- Undo is for the version that was merged. If the skill was changed later, undo those changes first.
