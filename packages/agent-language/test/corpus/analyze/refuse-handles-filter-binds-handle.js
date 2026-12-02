// refuse: T5
const open = (await macro.tasks.forPullRequest("pr")).filter((t) => t.id !== "x");
