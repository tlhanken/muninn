# Import

Old notes become episodes, one for each file and one entry for each section. The originals are only read.

The day comes from `updated`, `date` or `created` in the header, in that order. Without one, or with one before 1970, it is the day of the import.

A move from Muninn v1 goes in this order, on a copy first: `muninn check FOLDER`, `muninn import`, `muninn review notes`, `muninn confirm` for the notes that are right, and then the first `muninn dream`. Notes that are confirmed after they were cataloged keep their untrusted facts until `muninn catalog --again EPISODE`. This was only tried with made-up notes.
