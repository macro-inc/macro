// calls: Document.comment, tasks.forPullRequest
const note = async (task) => {
  await task.comment("linked to PR");
};
await Promise.all((await macro.tasks.forPullRequest("https://github.com/o/r/pull/1")).map((t) => note(t)));
