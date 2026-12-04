const NAMES: Record<string, string> = {
  'macro|viewer@example.com': 'Vera Viewer',
  'macro|busy@example.com': 'Blake Busy',
  'macro|open@example.com': 'Olive Open',
  'macro|ada@example.com': 'Ada Lovelace',
  'macro|chris.montgomery-whitfield@example.com':
    'Christopher Montgomery-Whitfield',
  'macro|dana@example.com': 'Dana Diaz',
  'macro|riley@example.com': 'Riley Reed',
};

export function tryMacroId(id: string) {
  return id;
}
export function idToEmail(id: string) {
  return id.replace(/^macro\|/, '');
}
export function macroIdToEmail(id: string) {
  return idToEmail(id);
}
export function idToDisplayName(id: string) {
  return NAMES[id] ?? idToEmail(id).split('@')[0] ?? id;
}
export function emailToId(email: string) {
  return `macro|${email}`;
}
export function useAugmentUserWithDmActivity() {
  return <T>(user: T) => user;
}
export function emailToMacroId(email: string) {
  return `macro|${email}`;
}
export function getDisplayName(id?: string) {
  return NAMES[id ?? ''] ?? idToEmail(id ?? '');
}
export function getDisplayNameParts(id?: string) {
  const fullName = getDisplayName(id);
  return { firstName: fullName.split(' ')[0] ?? '', lastName: '', fullName };
}
export function getInitials(id?: string) {
  return getDisplayName(id).slice(0, 1);
}
export function isAgentAccount() {
  return false;
}
export function getShownEmailFor(id?: string | null, email?: string | null) {
  return id ? idToEmail(id) : (email ?? undefined);
}
