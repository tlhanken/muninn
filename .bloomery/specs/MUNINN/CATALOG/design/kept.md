# Kept facts

Search finds what fits a request, so it can miss a wish that always holds, such as "Always use metric". A few facts are therefore handed out at the start of every conversation.

- They are ordinary lines on the page of the person who said them, with the label `keep:yes` or `keep:pinned`. The list is worked out from the pages each time and is stored nowhere.
- An agent can keep a fact at once, without waiting for the cataloger. The text has to be whole sentences that a person typed in that conversation. An agent may have been misled, and this list stands in front of everything, so its own wording is refused. What is stored are the words of the message, not those of the agent, so case and end marks may differ in what it sends. A question is refused.
- What is cut out of a message can mean the opposite. So a sentence goes on when its end is not clear: at a new line, because "Never do this:" may come before it, after "e.g.", "Mr.", "..." or a number such as "10." or "ii.", and when the next word has no capital. If the message has quotation marks of any kind, only the whole message counts. Two whole sentences can still depend on each other. That is why the person is told what was kept.
- Words that a tool or a paste brought in first are refused, in any spelling of the same letters.
- Behind Gate, and wherever nobody vouches for who typed something, a kept fact is untrusted. It waits for `muninn confirm`, at most 20 of them on a page. It changes nothing about a fact with the same words that is trusted already.
- An agent can put a new one in the place of an old one, but not when a person wrote, pinned or confirmed the old one. Cataloging never replaces a kept fact and marks the contradiction instead.
- The list has room for 1,200 bytes. Pinned facts come first, then those that were heard or confirmed last. The rest stay on their pages and are found like any other fact.
- `muninn forget` takes a kept fact back, and what it had replaced is true again. The same message cannot bring back what was forgotten, replaced or taken off the list, nor a part of it, but the person can say it again.
- What `muninn keep` writes down is pinned.

The limits, 200 letters for one fact, 1,200 bytes for the list and 20 that wait, are assumed.
