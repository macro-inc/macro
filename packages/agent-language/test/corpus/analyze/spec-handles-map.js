// calls: Document.name, tasks.forPullRequest
const names = await Promise.all(
  (await macro.tasks.forPullRequest("https://github.com/o/r/pull/1")).map((t) => t.name()),
);
return names.join(", ");
