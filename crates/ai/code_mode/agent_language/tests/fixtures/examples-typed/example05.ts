// Summarize the four newest inbox threads: subject, sender, start of the latest message.
async function summarize(thread: EmailThread) {
  const [subject, messages] = await Promise.all([thread.subject(), thread.messages()]);
  const latest = messages[messages.length - 1];
  return {
    id: thread.id,
    subject,
    from: latest ? await latest.from() : null,
    preview: latest ? ((await latest.body()) ?? '').slice(0, 300) : '',
    url: thread.webUrl(),
  };
}

export async function main({ macro }: CodeContext) {
  const threads: EmailThread[] = [];
  for await (const thread of macro.email.inbox({ pageSize: 4 })) {
    threads.push(thread);
    if (threads.length === 4) break;
  }
  const outcomes = await Promise.allSettled(threads.map(summarize));
  return {
    data: outcomes.map((outcome, index) =>
      outcome.status === 'fulfilled'
        ? outcome.value
        : { id: threads[index].id, error: String(outcome.reason) },
    ),
  };
}
