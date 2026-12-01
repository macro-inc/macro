/**
 * The solver's context: its settings, the agent's current tab, and the
 * browser's driver lease, built once. The only file of the area that
 * touches the world.
 */
import { behavior, type ContextOf } from '@macro-inc/muppet/core/behavior';
import type { Base } from '../../context/index.ts';
import type { SideRun } from '../../context/side.ts';
import type { BrowserPorts } from '../browser/context.ts';
import { captchaConfig } from './config.ts';
import type { FallbackPorts } from './fallback.ts';
import { type Page, withCurrentPage } from './page.ts';

export type CaptchaPorts = {
  readonly config: ReturnType<typeof captchaConfig>;
  /** The browser's DevTools, where the solver finds the challenge's tab again. */
  readonly browserEndpoint: string;
  readonly withPage: <Value>(
    use: (page: Page) => Promise<Value>
  ) => Promise<Value>;
  readonly driving: BrowserPorts['driving'];
  readonly fetch: (request: Request) => Promise<Response>;
  /** The model-driven fallback (`fallback.ts`); none leaves every check the plain solve can't clear to a person. */
  readonly fallback?: FallbackPorts;
};

const captchaPorts = (
  base: Base,
  browser: BrowserPorts,
  sideRun: SideRun | undefined
): CaptchaPorts => ({
  config: captchaConfig(base),
  browserEndpoint: browser.config.endpoint,
  withPage: (use) => withCurrentPage(browser.config.endpoint, use),
  driving: browser.driving,
  fetch: (request) => fetch(request),
  ...(sideRun === undefined ? {} : { fallback: { run: sideRun } }),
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
