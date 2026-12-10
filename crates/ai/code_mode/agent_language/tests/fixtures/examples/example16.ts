// Count a pull request's linked tasks by owner.
export async function main({ macro }: CodeContext) {
  const tasks = await macro.tasks.forPullRequest('https://github.com/acme/app/pull/42');
  const summaries = await macro.tasks.summaries(tasks);
  const counts = new Map<string, number>();
  for (const summary of summaries) {
    const owner = summary.owner.id;
    counts.set(owner, (counts.get(owner) ?? 0) + 1);
  }
  const owners = [...counts].map(([owner, tasksOwned]) => ({ owner, tasksOwned }));
  return { data: { owners, total: summaries.length } };
}
