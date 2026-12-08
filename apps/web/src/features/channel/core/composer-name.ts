/**
 * How a 1:1 DM's composer names the other side: a person's "First Last"
 * shortens to "First", as one says a colleague's name; an agent teammate's
 * name is its whole name ("QA Teammate"), which has no first name to keep.
 */
export function directMessageComposerName(
  name: string,
  other: { agent: boolean }
): string {
  if (other.agent) return name;
  const parts = name.split(' ');
  return parts.length === 2 && !parts[0]?.endsWith(',')
    ? (parts[0] ?? name)
    : name;
}
