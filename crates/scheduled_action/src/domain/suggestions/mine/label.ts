export async function main({ macro, trigger, knobs }: StepContext) {
  if (trigger.kind !== 'event' || !trigger.item.email) return { label: null };
  if (!fromSenders(trigger.item.email.from?.email, knobs.senders)) return { label: null };
  const thread = macro.email.byId(trigger.item.entity_id);
  // Labels are per inbox: the one named in the inbox this email arrived in.
  const inbox = (await thread.link()).id;
  const wanted = knobs.label.trim().toLowerCase();
  for (const label of await macro.email.labels()) {
    if ((await label.linkId()) !== inbox) continue;
    if ((await label.name()).trim().toLowerCase() !== wanted) continue;
    await thread.addLabel(label);
    // Archiving takes the whole thread: never one the owner has written in.
    const archived = knobs.skipInbox && !(await thread.latestOutboundAt());
    if (archived) await thread.archive();
    return { label: await label.name(), archived };
  }
  throw new Error(`This inbox has no label named "${knobs.label}".`);
}
