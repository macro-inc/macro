// Tell the launch channel that the weekly notes are ready.
export async function main({ macro }: CodeContext) {
  const channel = macro.channels.byId('c-launch');
  const notes = macro.documents.byId('d-weekly-notes');
  const part = notes.toMention();
  const message = await channel.send({
    content: `The weekly notes are ready: ${part.tag}`,
    mentions: [part.mention],
  });
  return { data: { messageId: message.id, url: message.webUrl() } };
}
