// Create the login-redirect task unless a similar task already exists.
export async function main({ macro }: CodeContext) {
  const title = 'Fix login redirect loop';
  const body = 'Signing in from a deep link returns to the login page.';
  const similar = await macro.tasks.findSimilar({ title, body });
  const duplicates = similar.filter((match) => match.similarity >= 0.85);
  if (duplicates.length > 0) {
    return {
      data: {
        created: null,
        duplicates: duplicates.map((match) => ({
          id: match.task.id,
          name: match.name,
          similarity: match.similarity,
        })),
      },
    };
  }
  const task = await macro.tasks.create({ name: title, markdown: body });
  return { data: { created: { id: task.id, name: title }, duplicates: [] } };
}
