/** The work's answer, or undefined once `budgetMs` has passed without one. */
export async function withinBudget<T>(
  work: Promise<T>,
  budgetMs: number
): Promise<T | undefined> {
  let timer: ReturnType<typeof setTimeout> | undefined;
  const late = new Promise<undefined>((resolve) => {
    timer = setTimeout(() => resolve(undefined), budgetMs);
  });
  try {
    return await Promise.race([work, late]);
  } finally {
    clearTimeout(timer);
  }
}
