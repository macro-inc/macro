/** What was thrown, by kind only: a thrown value can carry message content. */
export function thrownKind(value: unknown): string {
  if (value instanceof Error) return value.name;
  if (value === null) return 'null';
  if (typeof value === 'object') return value.constructor?.name ?? 'object';
  return typeof value;
}
