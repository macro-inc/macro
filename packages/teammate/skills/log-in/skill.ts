/**
 * Signs in to a site with a login from the vault: the username and password
 * are pasted, never seen, and a second step takes a code from the vault
 * (an authenticator) or from the agent's own mailbox.
 */
import { z } from 'zod';
import { skill } from '../../behavior/capabilities/skills/skill.ts';
import { hostOf, reach, usable, VaultItem } from '../common.ts';
import guidance from './guidance.md' with { type: 'text' };

/** Words on a page that asks for an authenticator app's code rather than an emailed one. */
const authenticator = /authenticator|authentication app|2fa app|totp/i;

const Input = z.object({ site: z.url(), item: VaultItem });

export const logIn = skill({
  name: 'log-in',
  version: 1,
  useWhen:
    'Use when you must sign in to a website with a login from your team vault, including a second step with a code from an authenticator or your email.',
  input: Input,
  output: z.object({ url: z.url(), account: z.string() }),
  needs: { browser: true, secrets: ['copy'], mailbox: ['read'] },
  preconditions: [usable<z.output<typeof Input>>()],
  guidance,
  run: async (s, { site, item }) => {
    const host = hostOf(site);
    await s.open(site);
    await reach(
      s,
      {
        goal: `Get to the sign-in form of ${host} (open "Sign in" or "Log in" if you need to); stop when the email or username field shows.`,
      },
      ['secret_field']
    );
    await s.paste({ item, field: 'username' }, 'the email or username field');
    await reach(
      s,
      {
        goal: 'Go on to the password (press Continue or Next if there is no password field yet); stop when the password field shows.',
      },
      ['secret_field']
    );
    await s.paste({ item, field: 'password' }, 'the password field');
    const since = s.now();
    const submitted = await reach(
      s,
      {
        goal: 'Submit the sign-in form; stop when you are signed in, or when it asks for a code.',
      },
      ['secret_field']
    );
    if (submitted.reason === 'secret_field') {
      if (authenticator.test(submitted.page.snapshot ?? ''))
        await s.paste({ item, code: true }, 'the code field');
      else {
        const code = await s.mailbox.code({ since });
        if (code === undefined)
          return s.chat.ask(
            `${host} asked for a sign-in code for ${item.name} and none came to my mailbox. Where does it go?`
          );
        await s.enter(code, 'the code field');
      }
      await reach(s, {
        goal: 'Submit the code; stop when you are signed in.',
      });
    }
    const page = await s.page();
    return s.verify(
      'signed in',
      { urlIncludes: host.replace(/^www\./, ''), noField: 'password' },
      { url: page.url, account: item.name }
    );
  },
});
