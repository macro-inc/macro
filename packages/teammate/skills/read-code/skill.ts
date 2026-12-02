/**
 * The newest verification code or confirmation link in the agent's own
 * mailbox: what a sign-up, a sign-in or a reset sends. Mail can take a
 * while, so it looks for a couple of minutes before it gives up.
 */
import { z } from 'zod';
import { blocked, stop } from '../../behavior/capabilities/skills/outcome.ts';
import { skill } from '../../behavior/capabilities/skills/skill.ts';
import guidance from './guidance.md' with { type: 'text' };

export const readCode = skill({
  name: 'read-code',
  version: 1,
  useWhen:
    'Use when a site has emailed you a verification code, a one-time code or a magic sign-in or confirmation link, and you need it from your own mailbox.',
  input: z.object({
    /** Part of the sender's address or name: "linear", "noreply@github.example". */
    from: z.string().min(1).optional(),
    /** Only mail at or after this instant (ISO): when you asked the site to send it. */
    since: z.iso.datetime({ offset: true }),
    /** A code (the default) or a link. */
    want: z.enum(['code', 'link']).default('code'),
  }),
  output: z.union([
    z.object({ code: z.string().min(1) }),
    z.object({ link: z.url() }),
  ]),
  needs: { mailbox: ['read'] },
  guidance,
  run: async (s, { from, since, want }) => {
    const query = { since, ...(from === undefined ? {} : { from }) };
    if (want === 'link') {
      const link = await s.mailbox.link(query);
      if (link === undefined)
        throw stop(blocked('no link arrived in your mailbox'));
      return { link };
    }
    const code = await s.mailbox.code(query);
    if (code === undefined)
      throw stop(blocked('no code arrived in your mailbox'));
    return { code };
  },
});
