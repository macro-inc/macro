/**
 * The solver's context: its settings, the agent's current tab, the
 * browser's driver lease, and the page-submit watch's process, built once.
 * With that process (`submit-process.ts`), the only file of the area that
 * touches the world.
 */

import { join } from 'node:path';
import { behavior, type ContextOf } from '@macro-inc/muppet/core/behavior';
import type { Base } from '../../context/index.ts';
import type { SideRun } from '../../context/side.ts';
import {
  agentTelemetryId,
  telemetryEnvironment,
} from '../../context/telemetry.ts';
import type { BrowserPorts } from '../browser/context.ts';
import { screenPorts } from '../screen/context.ts';
import { type WorkLogPorts, workLogPorts } from '../work-log/context.ts';
import { captchaConfig } from './config.ts';
import type { FallbackPorts } from './fallback.ts';
import { type Page, withTargetPage } from './page.ts';
import type { SubmitWatch } from './submit.ts';
import type { SubmitProcessInput } from './submit-process.ts';
import { fileTries, type Tries } from './tries.ts';

/** The watch's own process (`submit-process.ts`). */
const submitProcess = join(import.meta.dir, 'submit-process.ts');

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
  /** Marks the browser busy while the solver drives it. */
  readonly busy: BrowserPorts['busy'];
  /** Which network the browser runs on, for the solve's span. */
  readonly exit: BrowserPorts['exit'];
  readonly fetch: (request: Request) => Promise<Response>;
  /** The model-driven fallback (`fallback.ts`); none leaves every check the plain solve can't clear to a person. */
  readonly fallback?: FallbackPorts;
  /** Where the checks it meets are logged for people. */
  readonly workLog: WorkLogPorts;
  /**
   * Starts watching a solved tab for the page's own submit, in the
   * background (`submit.ts`), under the span `parent`. Returns at once.
   */
  readonly watchSubmit: (watch: SubmitWatch, parent?: string) => void;
  /** How often each page's check was tried lately (`tries.ts`). */
  readonly tries: Tries;
  /** Notes that the agent asked a person to take over its screen, for the hand-back's wake. */
  readonly askTakeOver: () => Promise<void>;
};

const captchaPorts = (
  base: Base,
  browser: BrowserPorts,
  sideRun: SideRun | undefined
): CaptchaPorts => {
  const config = captchaConfig(base);
  return {
    config,
    currentTab: async () => {
      const { attach } = await browser.step({ kind: 'page' });
      if (attach === undefined)
        throw new Error('the browser has no current tab');
      return attach.targetId;
    },
    withTab: (targetId, use) =>
      withTargetPage(browser.config.endpoint, targetId, use),
    driving: browser.driving,
    busy: browser.busy,
    exit: browser.exit,
    fetch: (request) => fetch(request),
    ...(sideRun === undefined ? {} : { fallback: { run: sideRun } }),
    workLog: workLogPorts(base),
    askTakeOver: () => screenPorts(base).ask(),
    tries: fileTries({
      disk: base.disk,
      file: base.join(base.state.run('captcha'), 'tries.json'),
      clock: base.clock,
    }),
    // Its own detached process: a script's process exits once it returns.
    watchSubmit: (watch, parent) => {
      const input: SubmitProcessInput = {
        endpoint: browser.config.endpoint,
        watchMs: config.submitWatchMs,
        agentId: agentTelemetryId(base.config.me),
        ...(parent === undefined ? {} : { traceparent: parent }),
        watch,
      };
      base.shell.start(
        [process.execPath, submitProcess, JSON.stringify(input)],
        {
          cwd: base.config.root,
          env: telemetryEnvironment(process.env),
          detached: true,
        }
      );
    },
  };
};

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
