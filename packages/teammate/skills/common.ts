/**
 * What the package's skills share: a subgoal that has to get there, and the
 * vault item a skill takes as input.
 */
import { match } from 'ts-pattern';
import { z } from 'zod';
import type { Stepped } from '../behavior/capabilities/browser/browse.ts';
import type {
  Kit,
  Subgoal,
  SubgoalReason,
  SubgoalResult,
} from '../behavior/capabilities/skills/kit.ts';
import {
  blocked,
  failed,
  type Stopped,
  stop,
} from '../behavior/capabilities/skills/outcome.ts';
import { evidenceOf } from '../behavior/capabilities/skills/proof.ts';
import type { Precondition } from '../behavior/capabilities/skills/skill.ts';

/** How a subgoal that came back short ends the run: outside the skill is `blocked`, the rest `failed`. */
export const handedBack = (result: SubgoalResult): Stopped => {
  const evidence = evidenceOf(result.page, result.detail);
  return match(result.reason)
    .with('blocked', 'captcha', 'dialog', 'no_code', () =>
      blocked(`${result.reason}: ${result.detail}`, evidence)
    )
    .otherwise((reason) => failed(`${reason}: ${result.detail}`, evidence));
};

/**
 * Runs a subgoal that has to get there. A human check is solved and the
 * subgoal run again, once; a hand-back the caller expects (`secret_field`
 * when a password comes next) is returned; any other ends the run.
 */
export const reach = async (
  s: Kit,
  request: Subgoal,
  expected: readonly SubgoalReason[] = []
): Promise<SubgoalResult> => {
  const first = await s.subgoal(request);
  const result =
    first.reason === 'captcha'
      ? (await s.captcha(`a human check while: ${request.goal}`))
        ? await s.subgoal(request)
        : first
      : first;
  if (result.status === 'done' || expected.includes(result.reason))
    return result;
  throw stop(handedBack(result));
};

/** A vault item as a skill takes it: what searchSecrets returned for it. */
export const VaultItem = z.object({
  teamId: z.string().min(1),
  itemId: z.string().min(1),
  name: z.string().min(1),
  kind: z.literal('login'),
});
export type VaultItem = z.infer<typeof VaultItem>;

/** The item is in the vault and usable now: not waiting on the owner's approval. */
export const usable = <
  Input extends { readonly item: VaultItem },
>(): Precondition<Input> => ({
  name: 'the vault item is usable',
  check: async (s, { item }) =>
    (await s.vault.usable(item))
      ? undefined
      : `"${item.name}" isn't usable: ask your owner with requestSecretAccess`,
});

/** The host of a site's address, for proof and names. */
export const hostOf = (site: string): string => new URL(site).host;

/** The site's own domain: its host's last two labels (`linear.app` for `www.linear.app`). */
export const domainOf = (host: string): string =>
  host.split('.').slice(-2).join('.');

/** The site's name as its mail's sender shows it: `linear` for `linear.app`. */
export const nameOf = (host: string): string =>
  domainOf(host).split('.')[0] ?? host;

/** How long a skill waits on a site's mail after saying it expects it. */
const mailExpectedFor = 30 * 60 * 1000;

/**
 * Tells Macro the agent expects the site's mail for the next half hour, so
 * its automated mail (a code from a no-reply sender, often on a subdomain)
 * wakes the agent rather than being screened out. Call it before the step
 * that makes the site send the mail.
 */
export const expectMailFrom = (s: Kit, site: string): Promise<void> =>
  s.mailbox.expect({
    fromDomain: domainOf(new URL(site).hostname),
    until: new Date(Date.parse(s.now()) + mailExpectedFor).toISOString(),
  });

/** Whether a link goes to the site itself (its domain or a subdomain). */
export const onSite = (link: string, host: string): boolean => {
  const domain = domainOf(host);
  try {
    const linked = new URL(link).host;
    return linked === domain || linked.endsWith(`.${domain}`);
  } catch {
    return false;
  }
};

/** Whether the page has a text field whose accessible name matches. */
export const hasField = (page: Stepped, name: RegExp): boolean =>
  (page.snapshot ?? '').split('\n').some((line) => {
    const named = /\btextbox\s+"([^"]*)"/i.exec(line);
    return named?.[1] !== undefined && name.test(named[1]);
  });
