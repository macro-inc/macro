import { z } from 'zod';

/** How Macro writes a user's id ahead of its email; a bot is `bot|<uuid>` instead. */
export const userIdPrefix = 'macro|';

/** How Macro writes a bot's id ahead of its uuid. */
export const botIdPrefix = 'bot|';

/**
 * A Macro user's id, `macro|<email>`, as the SDK reads a principal: the
 * prefix and something after it. `|` is legal in an email, so
 * `macro|bot|ada@example.com` is a user.
 */
export const MacroUserId = z
  .string()
  .regex(/^macro\|\S+$/, `must start with "${userIdPrefix}" and name a user`)
  .brand<'MacroUserId'>();
export type MacroUserId = z.infer<typeof MacroUserId>;

/** `text` as a Macro user id, or a throw naming `field`, e.g. `userId: must start with "macro|" and name a user`. */
export const parseUserId = (text: string, field: string): MacroUserId => {
  const parsed = MacroUserId.safeParse(text);
  if (!parsed.success)
    throw new Error(
      `${field}: must start with "${userIdPrefix}" and name a user`
    );
  return parsed.data;
};

/** Whether `id` is a bot's, `bot|<uuid>`. `macro|bot|ada@example.com` is a user. */
export const isBotId = (id: string): boolean => id.startsWith(botIdPrefix);

/** The id Macro gives the user signed in as `email`, or a throw naming `field`. */
export const userIdOf = (email: string, field: string): MacroUserId =>
  parseUserId(`${userIdPrefix}${email}`, field);

/** The email a Macro user id is of; any other id as it is. */
export const emailOf = (id: string): string =>
  id.startsWith(userIdPrefix) ? id.slice(userIdPrefix.length) : id;
