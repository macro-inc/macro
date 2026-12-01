/**
 * Browser use: your own Chromium, on your computer's screen, with a profile
 * that stays signed in to what you sign in to. You see a page as its
 * accessibility snapshot and act on its elements by ref; every action waits
 * for the page and returns what it looks like now.
 */
import { behavior } from '@macro-inc/muppet/core/behavior';
import { module } from '@macro-inc/muppet/core/capability';
import type { Page } from 'playwright-core';
import { fill as fillPrompt } from '../../prompt/fill.ts';
import { solveCaptcha } from '../captcha/index.ts';
import type { Mailbox } from '../mailbox/macro.ts';
import { onPage, type Stepped, type Target } from './browse.ts';
import type { BrowserContext } from './context.ts';
import {
  type Outcome,
  runSubgoal as runFast,
  statusGoal,
} from './fast/loop.ts';
import { beginMail } from './fast/mailbox.ts';
import { decideThroughMacro, writeThroughMacro } from './fast/platform.ts';
import docs from './prompt.md' with { type: 'text' };

type Needs = Pick<BrowserContext, 'browser' | 'trace' | 'join' | 'clock'>;

/** The live status line's signal (the status area), when the context has it. */
type StatusNeeds = {
  readonly status?: {
    readonly signal: (signal: {
      readonly kind: 'subgoal';
      readonly goal: string;
    }) => void;
  };
};

/** The agent's own mailbox, when the context has it: its address and codes go into sign-up forms. */
type MailNeeds = { readonly mailbox?: Mailbox };

/** What `solveCaptcha` needs from the context. */
type SolverNeeds = Parameters<typeof solveCaptcha>[0];

/** Whether the context has the CAPTCHA area: the agent's own does; a test's or a script's of its own may not. */
const hasSolver = <Context extends object>(
  needs: Context
): needs is Context & SolverNeeds =>
  'captcha' in needs &&
  'jobs' in needs &&
  'post' in needs &&
  'agentBoot' in needs &&
  'config' in needs;

type FastNeeds = Needs &
  Pick<BrowserContext, 'macro'> &
  StatusNeeds &
  MailNeeds;

/**
 * Hands a subgoal to your fast browser loop: it looks at the current tab,
 * picks one operation and element at a time with a fast decision model,
 * types what the goal gives, and stops when the subgoal looks done or it
 * needs you. One concrete subgoal with where to stop ("sign up for Slack
 * with ada@example.com; stop when it asks for the code"), never a whole
 * errand. `done` means it believes the subgoal is met: check `page` before
 * relying on it. `handed_back` says why in `reason` and `detail` (a password
 * field, a human check, a value the goal doesn't give, unsure, stuck); do
 * that part yourself, then carry on by hand or with another subgoal. It never
 * types a password (paste it with pasteInto); an email field gets your own
 * address and a code field the code your own mailbox receives.
 */
export const runSubgoal = (
  needs: FastNeeds,
  { goal, maxSteps }: { readonly goal: string; readonly maxSteps?: number }
): Promise<Outcome> => {
  needs.status?.signal({ kind: 'subgoal', goal: statusGoal(goal) });
  const { mailbox } = needs;
  return runFast(
    {
      step: needs.browser.step,
      decide: decideThroughMacro(needs.macro),
      write: writeThroughMacro(needs.macro),
      ...(mailbox === undefined
        ? {}
        : {
            mail: () =>
              beginMail({
                mailbox,
                sleep: needs.clock.sleep,
                now: () => needs.clock.now().epochMilliseconds,
              }),
          }),
      ...(hasSolver(needs)
        ? {
            solve: (reason: string) => solveCaptcha(needs, { reason }),
          }
        : {}),
      trace: needs.trace,
      now: () => needs.clock.now().epochMilliseconds,
    },
    { goal, ...(maxSteps === undefined ? {} : { maxSteps }) }
  );
};

/** Opens a page in your current tab (http or https only) and returns its snapshot. */
export const openPage = (
  needs: Needs,
  { url }: { readonly url: string }
): Promise<Stepped> => needs.browser.step({ kind: 'open', url });

/**
 * Your current tab as its accessibility snapshot: a line per element with its
 * role, name and value, and a `[ref=eN]` on each you can act on.
 */
export const snapshot = (needs: Needs): Promise<Stepped> =>
  needs.browser.step({ kind: 'snapshot' });

/** Clicks an element: `{ ref }` from the latest snapshot, or `{ role, name }`, `{ text }`, `{ label }`, `{ placeholder }`, `{ selector }`. */
export const click = (
  needs: Needs,
  { double, ...target }: Target & { readonly double?: boolean }
): Promise<Stepped> =>
  needs.browser.step({
    kind: 'click',
    target,
    ...(double === undefined ? {} : { double }),
  });

/** Replaces what is in a field with `value`. Never a password or a code: paste those (pasteInto). */
export const fill = (
  needs: Needs,
  { value, ...target }: Target & { readonly value: string }
): Promise<Stepped> =>
  needs.browser.step({ kind: 'fill', target, text: value });

/** Replaces what is in a field with `value`, typed key by key: for fields that react to each key (autocompletes, comboboxes). */
export const type = (
  needs: Needs,
  { value, ...target }: Target & { readonly value: string }
): Promise<Stepped> =>
  needs.browser.step({ kind: 'type', target, text: value });

/**
 * Pastes the clipboard into a field: how a password or a one-time code from
 * the vault goes into a login form. Copy it first (copySecret or
 * copySecretCode); the clipboard holds it for one paste.
 */
export const pasteInto = (needs: Needs, target: Target): Promise<Stepped> =>
  needs.browser.step({ kind: 'paste', target });

/** Picks options of a native `<select>` by value or label. */
export const select = (
  needs: Needs,
  { values, ...target }: Target & { readonly values: readonly string[] }
): Promise<Stepped> => needs.browser.step({ kind: 'select', target, values });

/** Checks (or with `checked: false` unchecks) a checkbox, radio or switch. */
export const check = (
  needs: Needs,
  { checked, ...target }: Target & { readonly checked?: boolean }
): Promise<Stepped> =>
  needs.browser.step({ kind: 'check', target, checked: checked ?? true });

export const hover = (needs: Needs, target: Target): Promise<Stepped> =>
  needs.browser.step({ kind: 'hover', target });

/** Presses a key or chord (`Enter`, `Tab`, `ArrowDown`, `Control+A`) where the focus is, or `on` an element. */
export const press = (
  needs: Needs,
  { key, on }: { readonly key: string; readonly on?: Target }
): Promise<Stepped> =>
  needs.browser.step({
    kind: 'press',
    key,
    ...(on === undefined ? {} : { target: on }),
  });

/** Uploads files: the target is the file input, or the button that opens the file chooser. */
export const upload = (
  needs: Needs,
  { paths, ...target }: Target & { readonly paths: readonly string[] }
): Promise<Stepped> => needs.browser.step({ kind: 'upload', target, paths });

/** Answers the open alert, confirm or prompt: accept (with `text` for a prompt) or dismiss. */
export const answerDialog = (
  needs: Needs,
  input: { readonly accept: boolean; readonly text?: string }
): Promise<Stepped> => needs.browser.step({ kind: 'dialog', ...input });

/** Waits until `text` shows on the page (up to `ms`, 15 s by default), or for `ms`; then the snapshot. */
export const waitFor = (
  needs: Needs,
  input: { readonly text?: string; readonly ms?: number }
): Promise<Stepped> => needs.browser.step({ kind: 'wait', ...input });

/** Goes back in the current tab. */
export const back = (needs: Needs): Promise<Stepped> =>
  needs.browser.step({ kind: 'back' });

/** Your open tabs, the current one marked, in `tabs`. */
export const tabs = (needs: Needs): Promise<Stepped> =>
  needs.browser.step({ kind: 'tabs' });

/** Makes the tab at `index` (from tabs) current and returns its snapshot. */
export const switchTab = (
  needs: Needs,
  { index }: { readonly index: number }
): Promise<Stepped> => needs.browser.step({ kind: 'switchTab', index });

/** The visible text of the page, or `on` one element, up to 12000 characters. */
export const readPage = (
  needs: Needs,
  { on }: { readonly on?: Target } = {}
): Promise<Stepped> =>
  needs.browser.step({
    kind: 'read',
    ...(on === undefined ? {} : { target: on }),
  });

/**
 * Saves a PNG of the current tab (under your private state unless `path` is
 * given) and returns its `path`: Read it to see what the snapshot can't show.
 */
export const screenshotPage = (
  needs: Needs,
  input: { readonly path?: string; readonly fullPage?: boolean } = {}
): Promise<Stepped> =>
  needs.browser.step({
    kind: 'screenshot',
    path:
      input.path ??
      needs.join(
        needs.browser.config.screenshots,
        `${needs.clock.now().epochMilliseconds}.png`
      ),
    ...(input.fullPage === undefined ? {} : { fullPage: input.fullPage }),
  });

/**
 * Runs `run` with your current tab as a Playwright `Page`, for what the
 * other functions don't do: loops over many elements, `page.evaluate`,
 * reading a widget's HTML. Refused while someone else drives your screen,
 * like every step. What `run` returns comes back as JSON, wrapped as
 * untrusted page data. Don't close the page or the browser.
 */
export const withPage = (
  needs: Needs,
  { run }: { readonly run: (page: Page) => Promise<unknown> }
): Promise<string> =>
  onPage(
    {
      step: needs.browser.step,
      attach: needs.browser.attach,
      driver: needs.browser.driving.driver,
      sleep: needs.clock.sleep,
      deadline: (milliseconds) => {
        let timer: ReturnType<typeof setTimeout> | undefined;
        const elapsed = new Promise<void>((resolve) => {
          timer = setTimeout(resolve, milliseconds);
        });
        return { elapsed, cancel: () => clearTimeout(timer) };
      },
      trace: needs.trace,
    },
    run
  );

/** `browser` is the context's own value, so the module can't have the name. */
export const browserModule = module({
  name: 'browser',
  summary:
    'Your own browser, on your screen, signed in to what you sign in to: hand a page subgoal to the fast loop (runSubgoal), or open pages, see them as snapshots, click, fill, upload, answer dialogs, switch tabs, paste a vault secret into a login form, screenshot, and withPage for anything else. Use it for anything on a web page.',
  docs: fillPrompt(docs),
  file: import.meta.path,
  functions: {
    runSubgoal,
    openPage,
    snapshot,
    click,
    fill,
    type,
    pasteInto,
    select,
    check,
    hover,
    press,
    upload,
    answerDialog,
    waitFor,
    back,
    tabs,
    switchTab,
    readPage,
    screenshotPage,
    withPage,
  },
});

export const browserCapabilities =
  behavior<BrowserContext>().capability(browserModule);
