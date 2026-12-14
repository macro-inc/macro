/**
 * Makes an account on a site with the agent's own email address: a new
 * login goes into the vault first, with a strong password made there, so
 * the password is pasted and never seen; then the email is confirmed by its
 * link or code from the agent's own mailbox.
 */
import { z } from 'zod';
import { blocked, stop } from '../../behavior/capabilities/skills/outcome.ts';
import { skill } from '../../behavior/capabilities/skills/skill.ts';
import {
  domainOf,
  expectMailFrom,
  hasField,
  hostOf,
  nameOf,
  onSite,
  reach,
  VaultItem,
} from '../common.ts';
import guidance from './guidance.md' with { type: 'text' };

/** Merges explicit profile facts over the teammate's default profile (case-insensitive keys). */
export const mergeProfile = (
  defaults: Readonly<Record<string, string>>,
  given: Readonly<Record<string, string>> | undefined
): Readonly<Record<string, string>> => {
  const result: Record<string, string> = { ...defaults };
  if (given === undefined) return result;
  const keysByLower = new Map(
    Object.keys(result).map((key) => [key.toLowerCase(), key])
  );
  for (const [key, value] of Object.entries(given)) {
    const existing = keysByLower.get(key.toLowerCase());
    if (existing !== undefined && existing !== key) delete result[existing];
    result[key] = value;
  }
  return result;
};

/** The profile facts a goal gives, for the fields that ask for them. */
export const facts = (
  profile: Readonly<Record<string, string>> | undefined
): string => {
  const given = Object.entries(profile ?? {});
  return given.length === 0
    ? ''
    : `, and, where the form asks, ${given.map(([field, value]) => `${field}: ${value}`).join('; ')}`;
};

/**
 * Whether a page only offers third-party / SSO sign-in buttons and has no
 * editable email/account form or email sign-up control. Checked before creating
 * a vault login so provider-only sites don't leave a stray login item behind.
 */
const providerButton =
  /\b(?:continue|sign\s*(?:in|up)|log\s*in)\s+with\s+(?!email\b)[a-z]/i;
const emailOrManualSignUp =
  /\b(?:use\s*(?:your\s*)?email|continue\s+with\s+email|sign\s*(?:up|in)\s+with\s+email|email\s+and\s+password|create\s*(?:an?\s*)?account|sign\s*up|register|get\s*started)\b/i;

export const isProviderOnly = (snapshot: string | undefined): boolean => {
  if (snapshot === undefined || snapshot.trim() === '') return false;
  const lines = snapshot.split('\n');
  let hasProvider = false;
  for (const line of lines) {
    if (/\b(?:textbox|searchbox)\b/.test(line)) return false;
    const isInteractive = /\b(?:button|link)\b/.test(line);
    if (!isInteractive) continue;
    if (providerButton.test(line)) {
      hasProvider = true;
      continue;
    }
    if (emailOrManualSignUp.test(line)) return false;
  }
  return hasProvider;
};

/** Password fields a sign-up form may show in a row: the password, and its confirmation. */
const mostPasswordFields = 2;

export const signUp = skill({
  name: 'sign-up',
  version: 6,
  useWhen:
    'Use when you must make a new account on a website for yourself, with your own email address, and confirm that email.',
  input: z.object({
    site: z.url(),
    /** The plan to pick when the site asks, by its name on the site: "Free". */
    plan: z.string().min(1).optional(),
    /**
     * Facts about you the form may ask for, from your profile, by what a form
     * calls them: `{ "First name": "Sable", "Birthday": "1994-05-17" }`.
     */
    profile: z.record(z.string().min(1), z.string().min(1)).optional(),
  }),
  output: z.object({ item: VaultItem }),
  needs: { browser: true, secrets: ['copy', 'write'], mailbox: ['read'] },
  guidance,
  run: async (s, { site, plan, profile }) => {
    const host = hostOf(site);
    const address = await s.mailbox.address();
    const mergedProfile = mergeProfile(await s.profile(), profile);
    const since = s.now();
    // Before the form is sent: the site's mail may come from a no-reply
    // sender Macro screens out unless the agent expects it.
    await expectMailFrom(s, site);
    const landing = await s.open(site);
    if (isProviderOnly(landing.snapshot))
      throw stop(
        blocked(
          `${host} only offers sign-in through another provider and has no email sign-up form: sign in with a provider you already have, or create a free account with that provider first and return here`
        )
      );
    let step = await reach(
      s,
      {
        goal: `Open the sign-up form of ${host} ("Sign up", "Create account", "Get started")${plan === undefined ? '' : `, choosing the ${plan} plan if it asks`}, and fill it in with the email ${address}${facts(mergedProfile)}; stop when it asks for a password, asks for a code, or the account is made.`,
      },
      ['secret_field']
    );
    if (isProviderOnly(step.page.snapshot))
      throw stop(
        blocked(
          `${host} only offers sign-in through another provider and has no email sign-up form: sign in with a provider you already have, or create a free account with that provider first and return here`
        )
      );
    const created = await s.vault.newLogin({
      name: host,
      url: site,
      username: address,
    });
    const item = {
      teamId: created.teamId,
      itemId: created.itemId,
      name: created.name,
      kind: 'login' as const,
    };
    for (
      let pasted = 0;
      step.reason === 'secret_field' && pasted < mostPasswordFields;
      pasted += 1
    ) {
      // The field it stopped at, by its name on the page: a code waits for mail.
      if (!hasField(step.page, /password/i)) break;
      await s.paste(
        { item, field: 'password' },
        pasted === 0
          ? 'the password field'
          : 'the empty password confirmation field'
      );
      step = await reach(
        s,
        {
          goal: 'Go on with the sign-up (submit the form); stop when it asks for another password, a code, or the account is made.',
        },
        ['secret_field']
      );
    }
    // Only the site's own mail, and only a link to the site itself. A code
    // field still on the page wants the emailed code (the fast loop types
    // one itself, so its page has none left); otherwise a confirmation link
    // may still come, and a site that sends none is checked as it is.
    const mail = { from: nameOf(host), since };
    if (hasField(step.page, /code/i)) {
      const code = await s.mailbox.code(mail);
      if (code === undefined)
        return s.chat.ask(
          `I signed up to ${host} as ${address}, but no confirmation code came. Should I try again later?`
        );
      await s.enter(code, 'the verification code field');
      await reach(s, {
        goal: 'Submit the code; stop when the account shows.',
      });
    } else {
      const found = await s.mailbox.link(mail);
      if (found !== undefined && onSite(found, host)) {
        await s.open(found);
        await reach(s, {
          goal: 'Confirm the email if the page asks you to press a button; stop when it says the email is confirmed or shows the account.',
        });
      }
    }
    return s.verify(
      'signed up',
      { urlIncludes: domainOf(host), noFields: ['password', 'code'] },
      { item }
    );
  },
});
