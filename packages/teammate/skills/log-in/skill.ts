/**
 * Signs in to a site with a login from the vault: the username and password
 * are pasted, never seen, and a second step takes a code from the vault
 * (an authenticator) or from the agent's own mailbox.
 */
import { z } from 'zod';
import { skill } from '../../behavior/capabilities/skills/skill.ts';
import {
  domainOf,
  expectMailFrom,
  hasField,
  hostOf,
  nameOf,
  reach,
  usable,
  VaultItem,
} from '../common.ts';
import guidance from './guidance.md' with { type: 'text' };

/** Words on a page whose code was emailed: these win, since such pages often offer an authenticator instead. */
const emailed =
  /\bemail(?:ed)?\b|sent (?:you |a )?(?:a )?code|check your (?:inbox|mail)/i;
/** Words on a page that asks for an authenticator app's code. */
const authenticator = /authenticator|authentication app|2fa app|totp/i;

/** Where the code the page asks for comes from: the mailbox unless only an authenticator is named. */
export const codeSource = (page: string): 'mailbox' | 'authenticator' =>
  !emailed.test(page) && authenticator.test(page) ? 'authenticator' : 'mailbox';

const Input = z.object({ site: z.url(), item: VaultItem });

export const logIn = skill({
  name: 'log-in',
  version: 3,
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
    // Before the form is sent: an emailed code may come from a no-reply
    // sender Macro screens out unless the agent expects it.
    await expectMailFrom(s, site);
    const submitted = await reach(
      s,
      {
        goal: 'Submit the sign-in form; stop when you are signed in, or when it asks for a code.',
      },
      ['secret_field']
    );
    // A password field still on the page is the form again (a refused
    // password, cleared), not a code: verify says so.
    if (
      submitted.reason === 'secret_field' &&
      !hasField(submitted.page, /password/i)
    ) {
      if (codeSource(submitted.page.snapshot ?? '') === 'authenticator')
        await s.paste({ item, code: true }, 'the code field');
      else {
        const code = await s.mailbox.code({ from: nameOf(host), since });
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
      // Signed in: on the site, with no password or code still asked for.
      { urlIncludes: domainOf(host), noFields: ['password', 'code'] },
      { url: page.url, account: item.name }
    );
  },
});
