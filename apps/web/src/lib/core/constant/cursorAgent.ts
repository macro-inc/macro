/**
 * Identity for the first-party Grok Build (formerly Cursor) system bot.
 * Mirrors `bot_id::CURSOR_BOT_ID` on the backend. Mentioning it opens an
 * agent session served by a Grok Build cloud agent rather than a
 * Macro-managed sandbox (see `macroCoder.ts` for the sandboxed sibling).
 */
export const CURSOR_BOT_ID = '00000000-0000-0000-0000-00000000c5c5';

/**
 * Canonical principal id for the Grok Build bot, matching the `bot|<uuid>` form
 * used for bot senders and participants everywhere else.
 */
export const CURSOR_BOT_PRINCIPAL_ID = `bot|${CURSOR_BOT_ID}`;

/** Display name for the Grok Build bot. */
export const CURSOR_BOT_NAME = 'Grok Build';

/**
 * Its `@` handle, mirroring `bot_id::CURSOR_HANDLE`. A Grok Build mention
 * reads `@build`, whatever name it was written with.
 */
export const CURSOR_BOT_HANDLE = 'build';

/**
 * The handle it had as Cursor (`bot_id::CURSOR_FORMER_HANDLE`): text that
 * still says `@cursor` reaches it, and typing it still finds it.
 */
export const CURSOR_BOT_FORMER_HANDLE = 'cursor';

/**
 * Whether an id refers to the Grok Build bot. Accepts both the bare UUID and the
 * `bot|<uuid>` participant/sender form.
 */
export function isCursorBotId(id: string | undefined): boolean {
  if (!id) return false;
  const bare = id.startsWith('bot|') ? id.slice('bot|'.length) : id;
  return bare === CURSOR_BOT_ID;
}

/**
 * Extra words a search over agents matches the bot `id` by: Grok Build's
 * handles, so typing `@bui` or its former name `@cur` finds it.
 */
export function agentSearchAliases(id: string | undefined): string[] {
  return isCursorBotId(id) ? [CURSOR_BOT_HANDLE, CURSOR_BOT_FORMER_HANDLE] : [];
}
