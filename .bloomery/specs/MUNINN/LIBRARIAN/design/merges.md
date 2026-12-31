# Merges

Two pages are candidates when they are of the same kind and one name is part of the other or a slip of the pen away. Names with different numbers are not, and neither are two registered people, nor pages with a relation between them. A model sees up to twelve trusted facts of each and says whether anything tells them apart. Only its yes becomes a proposal, a plain file in `proposals/`.

Accepting moves the facts and relations to the page that stays, which also gets the other name. Links are changed to lead there. The old page is kept unchanged in `merged/`, with a list of the links that led to it.

Undoing gives back what came from the other page, as it is now. What was learned after the merge stays where it is, because nothing says which of the two it is about.
