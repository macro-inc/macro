// Check on the deploy thread in ten minutes.
export async function main({ macro }: CodeContext) {
  const at = new Date(Date.now() + 10 * 60 * 1000).toISOString();
  const routine = await macro.routines.create({
    name: 'Check the 14:00 deploy',
    trigger: { type: 'once', at },
    steps: [
      { type: 'agent', instructions: 'Read the latest messages in the deploys channel and report whether the 14:00 deploy finished.' },
    ],
  });
  return { data: { routineId: routine.id, at } };
}
