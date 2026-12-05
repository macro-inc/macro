// Prepare personalized launch-update drafts for review; nothing is sent.
export async function main({ execution, module }: CodeContext) {
  const recipients = [
    { name: 'Alex', email: 'alex@example.com', team: 'Design' },
    { name: 'Sam', email: 'sam@example.com', team: 'Sales' },
  ];
  const drafts = await Promise.all(
    recipients.map(async (person) => ({
      subject: 'Launch update',
      body: await module.render({ name: person.name, team: person.team }),
      to: [{ email: person.email, name: person.name }],
      cc: [],
      bcc: [],
      attachments: [],
    })),
  );
  const review = await execution.reviews.create({ kind: 'email', title: 'Launch updates', drafts });
  return { data: { prepared: drafts.length }, reviews: [await review.reference()] };
}
