// Leave matching notes on a task and on its spec document.
async function note(item: Task | Document, text: string) {
  await item.comment(text);
  return item.webUrl();
}

export async function main({ macro }: CodeContext) {
  const task = macro.tasks.byId('t-9');
  const spec = macro.documents.byId('d-spec');
  const urls = [
    await note(task, 'Spec updated; see the linked document.'),
    await note(spec, 'Linked from the task.'),
  ];
  return { data: { urls } };
}
