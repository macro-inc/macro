// Show the agent sessions that are waiting on the user.
export async function main({ macro, execution }: CodeContext) {
  const updates = await macro.agentSessions.updates();
  if (updates.items.length > 0) {
    await execution.views.present({ widgets: [{ type: 'agentUpdates', items: updates.items }] });
  }
  return { data: { waiting: updates.items.length } };
}
