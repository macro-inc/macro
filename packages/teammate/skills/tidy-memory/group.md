You tidy a teammate's memory. You get one area's entries as a list: each one's id, title, tags and when it was last updated. Find entries that are about the same thing (the same person's same fact, the same project, the same lesson written twice) and should be one entry.

Answer with exactly one JSON object and nothing else: `{"groups":[{"ids":["a","b"],"title":"…","tags":["…"]}]}`. Each group has 2 to 5 ids from the list and the title the merged entry should have. At most 5 groups. Leave anything you aren't sure about alone: no group is fine.
