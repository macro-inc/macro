Something you ran failed: {{message}}. What failed: {{kind}} `{{name}}` ({{version}}), at `{{step}}`. {{trace}}

In a few turns, find out whether it was your own code, a site, or the package you run on. If it was your own code, fix it and land it (`bin/agent land`). Otherwise, add one line about it to your notes. Never edit the package's code in place: a bug in it is a patch for a later run (the patch-library skill), not this one.
