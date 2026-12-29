# Facts

Facts have to earn their cost. They are judged on `golden-hard`: 100 made-up questions, all held out, about the things search is bad at.

- People who are only called "she" or "he" where the answer is, among many others with a birthday or a shoe size too.
- Answers that need a link, such as somebody's sister's husband.
- Things that changed, where the old words fit the question better than the new ones. The new ones have to come first, and no fact may still say what is over.
- Questions with several answers, and twenty without any.

The rule was written down before QMD or any model was run on these questions. Facts stay only if they fix at least half of the questions with an answer that QMD gets wrong, with no leaks, and do no worse when there is no answer. Facts cannot help with the last kind, because they only ever add. This rule is an assumed default.

QMD was then run once and got 50 right, without a leak: 41 of the 72 with an answer, all 8 about privacy, and 1 of the 20 without an answer. It misses 31 with an answer, so facts have to bring the total to at least 66.

`golden-hard-practice` has 41 other questions, about other people, to tune with. Ideal facts, written by hand, raise it from 20 right to 29, so good facts can pass and the questions can tell them apart. That trial also found that Muninn listed old words before new ones even when it knew better, which was fixed before any model was measured.

`golden-100` stays as a test of search alone. QMD gets 94 of it, which leaves too little for facts to add.
