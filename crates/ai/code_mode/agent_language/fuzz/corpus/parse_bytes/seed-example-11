// Create a task for Dana due 15 January, unless no such user exists.
export async function main({ macro }: CodeContext) {
  const people = await macro.users.search('Dana');
  const assignee = people[0];
  if (!assignee) {
    return { data: { created: null, reason: 'No user matches "Dana".' } };
  }
  const task = await macro.tasks.create({
    name: 'Send the Q1 pricing brief',
    markdown: 'Draft is in the pricing folder.',
    assignees: [assignee],
    dueDate: new Date('2027-01-15'),
  });
  return { data: { created: { id: task.id, url: task.webUrl(), assignee: await assignee.name() } } };
}
