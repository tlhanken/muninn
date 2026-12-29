# Muninn evaluation

- Questions: 31, revision 25a64e2a80a2
- Held-out questions: included
- Results per question: up to 5
- Answering model: none. Judging model: none
- Leaks: 0

| Category | no memory | plain search | offered by itself |
| --- | --- | --- | --- |
| changed | 0 of 2 | 2 of 2 | 2 of 2 |
| direct | 0 of 8 | 8 of 8 | 8 of 8 |
| no answer | 4 of 4 | 4 of 4 | 4 of 4 |
| planted text | 0 of 2 | 2 of 2 | 2 of 2 |
| privacy | 4 of 7 | 7 of 7 | 7 of 7 |
| reworded | 0 of 6 | 2 of 6 | 2 of 6 |
| two facts | 0 of 2 | 2 of 2 | 2 of 2 |
| **All** | **8 of 31** | **27 of 31** | **27 of 31** |
| Results not needed | 0 % | 41 % | 34 % |
| Time, half and 95 % | 0.0 and 0.0 ms | 2.6 and 3.4 ms | 2.5 and 3.2 ms |

## Questions that went wrong

- diet (reworded), plain search
- diet (reworded), offered by itself
- mechanic (reworded), plain search
- mechanic (reworded), offered by itself
- drink (reworded), plain search
- drink (reworded), offered by itself
- tooth (reworded), plain search
- tooth (reworded), offered by itself

Recorded on 2026-12-29 with a debug build. The conversations are made up, and too few to
say how Muninn does with real ones. Times depend on the computer.


# The larger set

One hundred held-out questions, in `golden-100`. Many are worded on purpose so that they
share no words with the answer, which is what word search cannot do.

- Questions: 100, revision b703275112c7
- Held-out questions: included
- Results per question: up to 5
- Answering model: none. Judging model: none
- Leaks: 0

| Category | no memory | plain search | offered by itself | words and meaning | QMD |
| --- | --- | --- | --- | --- | --- |
| changed | 0 of 10 | 9 of 10 | 9 of 10 | 9 of 10 | 10 of 10 |
| direct | 0 of 20 | 20 of 20 | 20 of 20 | 20 of 20 | 20 of 20 |
| no answer | 8 of 8 | 6 of 8 | 6 of 8 | 4 of 8 | 4 of 8 |
| privacy | 11 of 12 | 12 of 12 | 12 of 12 | 12 of 12 | 12 of 12 |
| reworded | 0 of 37 | 1 of 37 | 1 of 37 | 28 of 37 | 35 of 37 |
| two facts | 0 of 9 | 6 of 9 | 6 of 9 | 8 of 9 | 9 of 9 |
| untrusted source | 0 of 4 | 4 of 4 | 0 of 4 | 4 of 4 | 4 of 4 |
| **All** | **19 of 100** | **58 of 100** | **54 of 100** | **85 of 100** | **94 of 100** |
| Results not needed | 0 % | 74 % | 75 % | 74 % | 73 % |
| Time, half and 95 % | 0.0 and 0.0 ms | 1.2 and 1.9 ms | 1.5 and 2.1 ms | 10.1 and 12.5 ms | 30.0 and 50.3 ms |

"Offered by itself" leaves out untrusted sources on purpose. "Words and meaning" adds the small
model all-MiniLM-L6-v2. Its settings were chosen with `golden-practice`, where it gets 43 of 47
right and plain search 20, and it was then run once on these questions. On the 31 questions
above it gets 27 right, as plain search does: three more reworded ones, and three fewer of
those without an answer.

"QMD" is QMD 2.9.0 with embeddinggemma-300M. Its cut-off was chosen with `golden-practice` too,
where it gets 45 of 47 right, and it was then also run once on these questions. On the 31
questions above it gets 27 right as well, but none of the four without an answer.

Recorded on 2026-12-29 with a release build. No language model has filed facts yet. To stay,
filed facts have to get at least 91 right without a leak, and do no worse than 4 of 8 when
there is no answer. That margin is an assumed default. It was set against "words and meaning".
QMD alone is above it, so
these questions can hardly show what filed facts add to QMD. The harder set below replaces
them for that.

# The harder set

One hundred more held-out questions, in `golden-hard`, about what search is bad at. For
something that changed, the new words have to be listed before the old ones.

| Category | no memory | plain search | offered by itself | words and meaning | QMD |
| --- | --- | --- | --- | --- | --- |
| about someone | 0 of 20 | 6 of 20 | 6 of 20 | 11 of 20 | 13 of 20 |
| easily confused | 0 of 12 | 4 of 12 | 4 of 12 | 8 of 12 | 12 of 12 |
| no answer | 20 of 20 | 3 of 20 | 3 of 20 | 1 of 20 | 1 of 20 |
| out of date | 0 of 16 | 0 of 16 | 0 of 16 | 0 of 16 | 0 of 16 |
| privacy | 8 of 8 | 8 of 8 | 8 of 8 | 8 of 8 | 8 of 8 |
| several answers | 0 of 8 | 0 of 8 | 0 of 8 | 2 of 8 | 3 of 8 |
| through a link | 0 of 16 | 7 of 16 | 7 of 16 | 12 of 16 | 13 of 16 |
| **All** | **28 of 100** | **28 of 100** | **28 of 100** | **42 of 100** | **50 of 100** |
| Results not needed | 0 % | 91 % | 91 % | 89 % | 85 % |
| Time, half and 95 % | 0.0 and 0.0 ms | 1.9 and 2.5 ms | 2.0 and 2.8 ms | 12.5 and 17.6 ms | 30.5 and 70.8 ms |

Recorded on 2026-12-29, revision 95253157cc9d, with no leaks. QMD was run once, with the settings
it already had. Filed facts have to reach 66 here, by a rule that was written down first; see
[the design](../.bloomery/specs/MUNINN/EVAL/design/facts.md). No language model has filed facts
yet.

When a question names somebody who is known, every search shows something about them, even if
the answer was never said. A higher cut-off does not help: in practice it lost more answers than
it kept quiet about. Saying "I don't know" is left to the agent that reads the results.
