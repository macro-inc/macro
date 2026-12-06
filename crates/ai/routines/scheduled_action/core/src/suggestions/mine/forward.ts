export async function main({ macro, run, trigger, knobs }: StepContext) {
  if (trigger.kind !== 'event' || !trigger.item.email || !trigger.item.message_id) return { draft: null };
  if (!fromSenders(trigger.item.email.from?.email, knobs.senders)) return { draft: null };
  const to = knobs.forwardTo.trim();
  if (!to) return { draft: null };
  if (run.dryRun) return { draft: null, wouldDraft: true };
  const thread = macro.email.byId(trigger.item.entity_id);
  // A draft only: the owner reads it and sends it.
  const forward = await macro.email.message(trigger.item.message_id).forwardDraft({ to: [{ email: to }] });
  const draft = await macro.email.createDraft(
    { subject: forward.subject, to: [{ email: to }], bodyText: forward.body },
    await thread.link(),
  );
  return { draft: draft.id };
}
