// Write a digest of the tasks linked to a pull request and share it in a channel.
export async function main({ macro, module }: CodeContext) {
  const tasks = await macro.tasks.forPullRequest('https://github.com/acme/app/pull/42');
  const summaries = await macro.tasks.summaries(tasks);
  const items = await Promise.all(
    summaries.map(async (summary) => ({
      name: summary.name,
      owner: await summary.owner.name(),
      done: summary.completed,
    })),
  );
  const markdown = await module.digest(items);
  const doc = await macro.documents.create({ name: 'PR 42 task digest', markdown });
  const message = await macro.channels.byId('c-eng').send(`Task digest for PR 42: ${doc.webUrl()}`);
  return { data: { documentId: doc.id, url: doc.webUrl(), messageId: message.id, tasks: items.length } };
}
