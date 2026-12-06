export async function main({ macro, trigger, knobs }: StepContext) {
  if (trigger.kind !== 'event' || !trigger.item.email) return { archived: false };
  if (!fromSenders(trigger.item.email.from?.email, knobs.senders)) return { archived: false };
  const thread = macro.email.byId(trigger.item.entity_id);
  // Archiving takes the whole thread: never one the owner has written in.
  if (await thread.latestOutboundAt()) return { archived: false };
  await thread.archive();
  return { archived: true };
}
