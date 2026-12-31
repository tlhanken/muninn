# Kept facts

Search finds what fits a request, so it can miss a wish that always holds, such as "Always use metric". A few facts are therefore handed out at the start of every conversation.

- They are ordinary lines on the page of the person who said them, with the label `keep:yes` or `keep:pinned`. The list is worked out from the pages each time and is stored nowhere.
- An agent can keep a fact at once, without waiting for the cataloger. The text has to be whole sentences that a person typed in that conversation. An agent may have been misled, and this list stands in front of everything, so its own wording is refused. Case and end marks do not count. A new line does not end a sentence, because "Never do this:" may come before it. If the message has quotation marks, only the whole message counts.
- Words that a tool or a paste brought in first are refused.
- Behind Gate, and wherever nobody vouches for who typed something, a kept fact is untrusted. It waits for `muninn confirm`.
- An agent can put a new one in the place of an old one, but not when a person wrote, pinned or confirmed the old one. Cataloging never replaces a kept fact and marks the contradiction instead.
- The list has room for 1,200 bytes. Pinned facts come first, then those that were heard or confirmed last. The rest stay on their pages and are found like any other fact.
- `muninn forget` takes a kept fact back, and what it had replaced is true again. The same message cannot bring it back, but the person can say it again.
- What `muninn keep` writes down is pinned.

The limits, 200 letters for one fact and 1,200 bytes for the list, are assumed.
