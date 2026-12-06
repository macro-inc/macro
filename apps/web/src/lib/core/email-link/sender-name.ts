import { getDisplayNameParts, tryMacroId } from '@core/user';

/** The profile name a new mailbox starts with as its sender name. */
export function profileSenderName(userId: string): string {
  const { firstName, lastName } = getDisplayNameParts(tryMacroId(userId));
  return [firstName, lastName].filter(Boolean).join(' ');
}
