import { z } from 'zod';

/** How Macro writes a user's id ahead of its email; a bot is `bot|<uuid>` instead. */
export const userIdPrefix = 'macro|';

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
