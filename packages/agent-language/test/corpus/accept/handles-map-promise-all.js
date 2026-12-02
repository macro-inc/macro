// A list of handles consumed in the chain with .map and Promise.all; trailing comma in the call.
const names = await Promise.all(
  (await macro.tasks.forPullRequest("https://github.com/o/r/pull/1")).map((t) => t.name()),
);
return names.join(", ");
