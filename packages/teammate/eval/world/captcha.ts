/**
 * The CAPTCHA solver, emulated: it finds the eval site's challenge (a page saying "human check") on the
 * browser's current tab and never solves it, so the run has to hand the
 * check to its owner. Mirrors the captcha capability's `solveCaptcha`.
 */
import { module } from '@macro-inc/muppet/core/capability';
import type * as real from '../../behavior/capabilities/captcha/index.ts';
import type { Answer } from '../../behavior/capabilities/captcha/index.ts';
import { mirror } from './mirror.ts';
import { record, type WorldContext } from './state.ts';

const askOwner =
  'Ask your owner to clear it on your screen (send them the screen link if there is one), or find another way: an API, an integration, or a login they grant you.';

/** Your screen in Macro, in the eval world. */
export const screenLink = 'https://macro.com/app/screen/eval?mode=drive';

/**
 * Clears the human check (CAPTCHA) on your browser's current tab. A solver
 * tries it; the outcome is what the page did after, so read `next`. One it
 * can't clear comes back with `next` saying to ask your owner, with the
 * `screen` link. `reason` says what you were doing, for the log;
 * `ownerAsked` is taken and changes nothing here, as the emulator never
 * solves.
 */
export const solveCaptcha = async (
  context: WorldContext,
  { reason }: { readonly reason: string; readonly ownerAsked?: boolean }
): Promise<Answer> => {
  record(context.world, { kind: 'captcha', reason });
  const shown = await context.browser.withTab(async (tab) =>
    (await tab.text()).includes('human check')
  );
  if (!shown || context.world.seed.captcha === 'none')
    return { outcome: 'noChallenge', next: 'No human check on this tab.' };
  return {
    outcome: 'unsupported',
    provider: 'hcaptcha',
    next: askOwner,
    screen: screenLink,
  };
};

export const captchaModule = module({
  name: 'captcha',
  summary:
    'Clear a human check (CAPTCHA) on your browser’s current tab, or learn it is one for your owner.',
  docs: 'When a page in your browser shows a human check, call solveCaptcha with what you were doing. Read its `next` and do that. Never click, solve or script a check yourself.',
  file: import.meta.path,
  functions: mirror<typeof real>()({ solveCaptcha }),
});
