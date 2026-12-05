// Prefix every open task matching "onboarding" with [Q1].
export async function main({ macro }: CodeContext) {
  const renamed = [];
  for await (const task of macro.tasks.search('onboarding', { maxItems: 10 })) {
    if (await task.completed()) continue;
    const name = await task.name();
    if (name.startsWith('[Q1]')) continue;
    await task.rename(`[Q1] ${name}`);
    renamed.push({ id: task.id, name, url: task.webUrl() });
  }
  return { data: { renamed } };
}
