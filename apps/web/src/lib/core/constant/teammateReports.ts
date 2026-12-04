/**
 * Identity for "Teammate Reports", which posts the problems agent teammates
 * report about Macro into the engineers' channel. Mirrors
 * `bot_id::TEAMMATE_REPORTS_BOT_ID` on the backend.
 */
export const TEAMMATE_REPORTS_BOT_ID = '00000000-0000-0000-0000-000000007e3a';

/** Display name for the teammate reports bot. */
export const TEAMMATE_REPORTS_NAME = 'Teammate Reports';

/**
 * Whether an id refers to the teammate reports bot. Accepts both the bare
 * UUID and the `bot|<uuid>` sender form.
 */
export function isTeammateReportsId(id: string | undefined): boolean {
  if (!id) return false;
  const bare = id.startsWith('bot|') ? id.slice('bot|'.length) : id;
  return bare === TEAMMATE_REPORTS_BOT_ID;
}
