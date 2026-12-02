/**
 * The solver's context: its settings, the agent's current tab, and the
 * browser's driver lease, built once. The only file of the area that
 * touches the world.
 */
import { behavior, type ContextOf } from '@macro-inc/muppet/core/behavior';
import type { Base } from '../../context/index.ts';
import type { SideRun } from '../../context/side.ts';
import type { BrowserPorts } from '../browser/context.ts';
import { type WorkLogPorts, workLogPorts } from '../work-log/context.ts';
import { captchaConfig } from './config.ts';
import type { FallbackPorts } from './fallback.ts';
import { type Page, withTargetPage } from './page.ts';

export type CaptchaPorts = {
  readonly config: ReturnType<typeof captchaConfig>;
  /**
   * The DevTools target id of the tab the agent is working in: the browser
   * session's current tab (the one `switchTab` and a page's own new tab
   * make current), never whichever tab a fresh connection lists first.
   */
  readonly currentTab: () => Promise<string>;
  /** Runs `use` on the tab with this target id; undefined when that tab is gone. */
  readonly withTab: <Value>(
    targetId: string,
    use: (page: Page) => Promise<Value>
  ) => Promise<Value | undefined>;
  readonly driving: BrowserPorts['driving'];
  readonly fetch: (request: Request) => Promise<Response>;
  /** The model-driven fallback (`fallback.ts`); none leaves every check the plain solve can't clear to a person. */
  readonly fallback?: FallbackPorts;
  /** Where the checks it meets are logged for people. */
  readonly workLog: WorkLogPorts;
};

const captchaPorts = (
  base: Base,
  browser: BrowserPorts,
  sideRun: SideRun | undefined
): CaptchaPorts => ({
  config: captchaConfig(base),
  currentTab: async () => {
    const { attach } = await browser.step({ kind: 'page' });
    if (attach === undefined) throw new Error('the browser has no current tab');
    return attach.targetId;
  },
  withTab: (targetId, use) =>
    withTargetPage(browser.config.endpoint, targetId, use),
  driving: browser.driving,
  fetch: (request) => fetch(request),
  ...(sideRun === undefined ? {} : { fallback: { run: sideRun } }),
  workLog: workLogPorts(base),
});

export const captchaContext = (
  base: Base,
  browser: BrowserPorts,
  /** Short model runs (`context/side.ts`), for the fallback. */
  sideRun?: SideRun
) =>
  behavior<Base>().decorate({
    captcha: captchaPorts(base, browser, sideRun),
  });

export type CaptchaContext = ContextOf<ReturnType<typeof captchaContext>>;
