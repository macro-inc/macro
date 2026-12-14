/**
 * The real session: one Playwright connection to the agent's Chromium, kept
 * for as long as the agent's process runs (reconnected if it drops), so the
 * refs of a snapshot stay good from one step to the next. It follows the
 * current tab (a tab the page opens becomes current), keeps what happened
 * (tabs, downloads, dialogs) until the next step reports it, holds a dialog
 * until it is answered, and after each action waits for the page to settle
 * and takes its snapshot. Only `context.ts` uses it.
 */
import { mkdir, rename, writeFile } from 'node:fs/promises';
import { dirname } from 'node:path';
import {
  type Browser,
  type BrowserContext,
  type Dialog,
  type ElementHandle,
  errors,
  type Locator,
  type Page,
  chromium as playwright,
} from 'playwright-core';
import { match } from 'ts-pattern';
import { z } from 'zod';
import { type MaskOptions, maskSecrets } from '../../redaction/index.ts';
import { navigatedAway } from '../captcha/isolated.ts';
import {
  type AriaRole,
  type FastAct,
  maskSeen,
  mostSnapshot,
  mostText,
  nothingFilled,
  nothingPasted,
  type Places,
  type Seen,
  type Step,
  staleMark,
  type TabInfo,
  type Target,
  wrapped,
} from './browse.ts';
import {
  type Activation,
  type Clearance,
  type Control,
  ControlSchema,
  type Danger,
  DangerousAction,
  dangerOf,
  verdictOf,
} from './danger.ts';
import type { BrowserEvent } from './events.ts';
import {
  type FieldKind,
  fieldRefs,
  type Observed,
  observe,
} from './fast/observe.ts';
import { readWithin, writeWithin } from './files.ts';
import {
  cardFields,
  maskColor,
  maskStyle,
  pngSize,
  secretMark,
  secretSelector,
} from './shot.ts';

/** How long an action waits for its element before it fails with the page as it is. */
export const actionTimeoutMs = 5_000;
const navigationTimeoutMs = 30_000;
const loadedWithinMs = 10_000;
/** How long the network must have been quiet for a page to count as settled, at most. */
const quietWithinMs = 2_500;
const snapshotWithinMs = 10_000;
/** How long after an action settles a tab it opened may still appear. */
const popupGraceMs = 300;
/** How long a page with no dialog takes to answer a probe, at most. */
const dialogProbeMs = 500;

type Live = {
  readonly browser: Browser;
  readonly context: BrowserContext;
  page: Page;
  readonly events: BrowserEvent[];
  dialog: Dialog | undefined;
  /** The tab the open dialog is on. */
  dialogPage: Page | undefined;
  /** Resolves the wait of a step that a dialog interrupts. */
  dialogShown: (() => void) | undefined;
  snapshots: number;
};

export type SessionPorts = {
  /** The browser's DevTools endpoint. */
  readonly endpoint: string;
  /** Where downloads are saved. */
  readonly downloads: string;
  /** Where a snapshot too long to return whole is written. */
  readonly snapshots: string;
  readonly join: (...parts: readonly string[]) => string;
  /** Where a screenshot and an upload may really be, for a sandboxed script; anywhere when absent. */
  readonly places?: Places;
  /** A PNG of the whole screen, as the display shows it now. */
  readonly captureScreen: () => Promise<Uint8Array>;
  /** The milliseconds between keys when typing key by key: the agent's `typingKeyDelayMs` setting, read at each typing. */
  readonly keyDelayMs: () => Promise<number>;
  /**
   * Uses up an approval people gave (`confirmWithPeople`) for one action of
   * `danger`: true only when it was approved for that danger, unexpired and
   * unused. Absent, no approval is usable, so every dangerous step refuses.
   */
  readonly useApproval?: (approval: string, danger: Danger) => Promise<boolean>;
};

/** A code split over one box per character moves focus on each key: never type it faster than this. */
const splitCodeKeyDelayMs = 40;

/** An error for a browser that never answered: the step didn't reach it. */
const unreachable = (error: unknown): Error =>
  Object.assign(
    new Error(
      `your browser isn't answering: ${error instanceof Error ? error.message : String(error)}`
    ),
    { reached: false }
  );

const locate = (page: Page, target: Target): Locator => {
  if ('ref' in target) return page.getByRef(target.ref);
  if ('role' in target)
    return page.getByRole(target.role, {
      ...(target.name === undefined ? {} : { name: target.name }),
      ...(target.exact === undefined ? {} : { exact: target.exact }),
    });
  if ('text' in target)
    return page.getByText(target.text, { exact: target.exact ?? false });
  if ('label' in target) return page.getByLabel(target.label);
  if ('placeholder' in target) return page.getByPlaceholder(target.placeholder);
  return page.locator(target.selector);
};

const control = 2;

/** How long a fast-loop action waits for its element: the loop decides again rather than wait. */
const fastActionMs = 2_500;
/** How long after a paste the field is read again: a page's own paste handler may set the value a moment late. */
const pasteSettleMs = 300;
/** How long after typing into a combobox the loop waits for its suggestions, at most. */
const suggestionsWithinMs = 400;
/** Brief transition wait after a fast-loop CLICK so SPA step transitions finish before re-observing. */
const clickTransitionMs = 350;
/** How long a fast-loop WAIT waits. */
const fastWaitMs = 500;
/** How far a fast-loop scroll goes, as a share of the viewport's height. */
const scrollShare = 0.8;

/** A wait that may run out: the loop goes on with the page as it is. Anything else is an error. */
const unlessTimedOut = (error: unknown): void => {
  if (!(error instanceof errors.TimeoutError)) throw error;
};

/** A navigation the action started destroys the page's scripts mid-wait: the page has moved on, which is settled enough. */
const unlessNavigated = (error: unknown): void => {
  if (!navigatedAway(error)) throw error;
};

/** What a snapshot shows in place of a hidden value: the code the fast loop typed. */
const hiddenValue = '…[hidden: the code from your mailbox]';

/** Mask options for a vault secret injected by fillSecret (CS-74). */
const vaultSecretMask = (value: string): MaskOptions | undefined =>
  value === ''
    ? undefined
    : { known: [{ name: 'vault secret', value }], shortestKnown: 1 };

type FieldInspection = {
  readonly kind: FieldKind | undefined;
  readonly editable: boolean;
  readonly detached: boolean;
};

const FieldAttrsSchema = z.object({
  tag: z.string(),
  type: z.string(),
  autocomplete: z.string(),
  inputMode: z.string(),
  contentEditable: z.boolean(),
});

/**
 * Reads a field's kind (`password`, `code`, `email`) and whether it is a real
 * text-editable input in one DOM evaluate. Transient detached nodes are skipped
 * instead of mislabeled as passwords; still-attached unreadable nodes fail
 * closed as passwords.
 */
const inspectField = async (field: Locator): Promise<FieldInspection> => {
  try {
    const raw = await field.evaluate(
      (element: {
        readonly tagName: string;
        readonly getAttribute: (name: string) => string | null;
        readonly isContentEditable?: boolean;
      }) => ({
        tag: element.tagName.toLowerCase(),
        type: (element.getAttribute('type') ?? '').toLowerCase(),
        autocomplete: element.getAttribute('autocomplete') ?? '',
        inputMode: (element.getAttribute('inputmode') ?? '').toLowerCase(),
        contentEditable: element.isContentEditable === true,
      }),
      undefined,
      { timeout: fastActionMs }
    );
    const attrs = FieldAttrsSchema.parse(raw);
    const editable =
      attrs.tag === 'input' ||
      attrs.tag === 'textarea' ||
      attrs.contentEditable;
    let kind: FieldKind | undefined;
    if (
      attrs.type === 'password' ||
      /current-password|new-password/.test(attrs.autocomplete)
    )
      kind = 'password';
    else if (/one-time-code/.test(attrs.autocomplete)) kind = 'code';
    else if (
      attrs.type === 'email' ||
      /\bemail\b/.test(attrs.autocomplete) ||
      attrs.inputMode === 'email'
    )
      kind = 'email';
    return { kind, editable, detached: false };
  } catch (error) {
    if (navigatedAway(error) || (await field.count().catch(() => 0)) === 0)
      return { kind: undefined, editable: false, detached: true };
    return { kind: 'password', editable: true, detached: false };
  }
};

/**
 * Fills an editable field: tries Playwright's `fill()` first, then verifies
 * the value took (or falls back to click + select-all + insertText when a
 * floating-label / Wiz overlay intercepts pointer events or drops `.value`).
 */
const fillField = async (
  page: Page,
  target: Locator,
  text: string,
  timeout: number
): Promise<void> => {
  const fallback = async (): Promise<void> => {
    await target.click({ force: true, timeout });
    await page.keyboard.press('ControlOrMeta+a');
    await page.keyboard.press('Backspace');
    if (text !== '') await page.keyboard.insertText(text);
  };
  try {
    await target.fill(text, { timeout });
  } catch (error) {
    const message = error instanceof Error ? error.message : String(error);
    if (
      /not an <input>|cannot be filled|not attached|strict mode/i.test(message)
    )
      throw error;
    await fallback();
    return;
  }
  if (text === '') return;
  const length = await target
    .evaluate(
      (field: {
        readonly value?: unknown;
        readonly textContent: string | null;
      }) =>
        typeof field.value === 'string'
          ? field.value.length
          : (field.textContent ?? '').length,
      undefined,
      { timeout: fastActionMs }
    )
    .catch(() => undefined);
  if (length === 0) await fallback();
};

const ViewportSchema = z.object({ width: z.number(), height: z.number() });

/** A role the snapshot named, as Playwright's getByRole takes it. */
const RoleSchema = z.custom<AriaRole>((value) => typeof value === 'string');

/**
 * Marks a field the agent pasted a vault value into, or read one from, so
 * every screenshot blacks it out (`shot.ts`), whatever kind of field it is.
 */
const markSecret = (field: Locator): Promise<void> =>
  field.evaluate(
    (
      element: { readonly setAttribute: (name: string, value: string) => void },
      name: string
    ) => element.setAttribute(name, ''),
    secretMark,
    { timeout: actionTimeoutMs }
  );

/** As much of an element as `controlOf` reads in the page. */
type PageControl = {
  readonly tagName: string;
  readonly getAttribute: (name: string) => string | null;
  readonly innerText?: string;
  readonly value?: unknown;
  readonly form?: PageForm | null;
  readonly labels?: ArrayLike<{ readonly innerText: string }> | null;
  readonly closest: (selector: string) => PageForm | null;
  readonly ownerDocument: PageForm;
};

/** A form, or the document outside one. */
type PageForm = {
  readonly querySelector: (selector: string) => PageControl | null;
};

/** What a step would activate, read from the page (`danger.ts`). */
const controlOf = async (
  field: Locator,
  activation: Activation
): Promise<Control> =>
  ControlSchema.parse(
    await field.evaluate(
      (element: PageControl, { card, enter }) => {
        const clean = (text: string) =>
          text.replace(/\s+/g, ' ').trim().slice(0, 200);
        const said = (node: PageControl) =>
          clean(
            node.getAttribute('aria-label') ??
              (node.tagName === 'INPUT' && typeof node.value === 'string'
                ? node.value
                : (node.innerText ?? ''))
          ) || clean(node.getAttribute('title') ?? '');
        const tag = element.tagName.toLowerCase();
        const type = (element.getAttribute('type') ?? '').toLowerCase();
        const form = element.form ?? element.closest('form');
        const submitButton =
          (tag === 'button' && (type === '' || type === 'submit')) ||
          (tag === 'input' && (type === 'submit' || type === 'image'));
        // Enter in a form's field submits it, as its submit button would.
        const submitter =
          enter && !submitButton && form !== null
            ? form.querySelector(
                'button:not([type]), button[type="submit" i], input[type="submit" i], input[type="image" i]'
              )
            : null;
        const label = element.labels?.[0]?.innerText;
        const name =
          submitter !== null
            ? said(submitter)
            : (label === undefined ? '' : clean(label)) || said(element);
        return {
          tag,
          type,
          name,
          submits:
            form !== null &&
            (submitButton ||
              (enter && (submitter !== null || tag === 'input'))),
          cardForm:
            (form ?? element.ownerDocument).querySelector(card) !== null,
        };
      },
      { card: cardFields.join(', '), enter: activation === 'enter' },
      { timeout: actionTimeoutMs }
    )
  );

/** A page's host name, without its port, for a mandate's site. */
const hostnameOf = (url: string): string => {
  try {
    return new URL(url).hostname;
  } catch {
    return '';
  }
};

/** `seen`, with the dangerous control the step was let activate, for its span. */
const withCleared = (cleared: Seen['cleared'], seen: Seen): Seen =>
  cleared === undefined ? seen : { ...seen, cleared };

/** Keys that activate the focused control. */
const activatingKeys: Readonly<Record<string, Activation>> = {
  Enter: 'enter',
  NumpadEnter: 'enter',
  ' ': 'click',
  Space: 'click',
};

/** Elements whose value is their `value`, not their text. */
const formFields: readonly string[] = ['input', 'textarea', 'select'];

/** Opens the session; nothing connects until the first step. */
export const browserSession = ({
  endpoint,
  downloads,
  snapshots,
  join,
  places,
  captureScreen,
  keyDelayMs,
  useApproval,
}: SessionPorts) => {
  let live: Promise<Live> | undefined;
  let liveBrowser: Browser | undefined;

  const watch = (session: Live, page: Page) => {
    page.on('dialog', (dialog) => {
      session.dialog = dialog;
      session.dialogPage = page;
      session.events.push({
        name: 'computer.browser.dialog',
        type: dialog.type(),
      });
      session.dialogShown?.();
    });
    // Answered elsewhere (the owner, a script's own connection): only that dialog.
    page.on('dialogclosed', (dialog) => {
      if (session.dialog !== dialog) return;
      session.dialog = undefined;
      session.dialogPage = undefined;
    });
    page.on('close', () => {
      session.events.push({
        name: 'computer.browser.tab',
        change: 'closed',
        url: page.url(),
      });
      if (session.dialogPage === page) {
        session.dialog = undefined;
        session.dialogPage = undefined;
      }
      if (session.page !== page) return;
      const last = session.context.pages().at(-1);
      if (last !== undefined) session.page = last;
    });
  };

  const connect = async (): Promise<Live> => {
    const browser = await playwright
      .connectOverCDP(endpoint)
      .catch((error: unknown) => {
        throw unreachable(error);
      });
    try {
      return await prepare(browser);
    } catch (error) {
      // A connection nobody listens on would dismiss every dialog the page shows.
      await browser.close().catch(() => undefined);
      throw error;
    }
  };

  const prepare = async (browser: Browser): Promise<Live> => {
    const [context] = browser.contexts();
    if (context === undefined) throw unreachable('the browser has no window');
    const page = context.pages().at(-1) ?? (await context.newPage());
    const session: Live = {
      browser,
      context,
      page,
      events: [],
      dialog: undefined,
      dialogPage: undefined,
      dialogShown: undefined,
      snapshots: 0,
    };
    for (const each of context.pages()) watch(session, each);
    context.on('page', (opened) => {
      watch(session, opened);
      session.page = opened;
      session.events.push({
        name: 'computer.browser.tab',
        change: 'opened',
        url: opened.url(),
      });
    });
    // Playwright doesn't take over downloads in a browser it attached to, so
    // the browser saves them itself, here, and says when each is done.
    await mkdir(downloads, { recursive: true });
    const cdp = await browser.newBrowserCDPSession();
    const names = new Map<string, string>();
    cdp.on('Browser.downloadWillBegin', ({ guid, suggestedFilename }) => {
      names.set(guid, suggestedFilename);
    });
    cdp.on('Browser.downloadProgress', async ({ guid, state }) => {
      const name = names.get(guid);
      if (name === undefined || state === 'inProgress') return;
      names.delete(guid);
      if (state !== 'completed') {
        session.events.push({
          name: 'computer.browser.download',
          change: 'canceled',
          file: name,
        });
        return;
      }
      // Saved under its guid; named so two downloads of one file never collide.
      const path = join(
        downloads,
        `${guid.slice(0, 8)}-${name.replace(/[/\\]/g, '_')}`
      );
      const moved = await rename(join(downloads, guid), path).then(
        () => true,
        () => false
      );
      session.events.push(
        moved
          ? {
              name: 'computer.browser.download',
              change: 'saved',
              file: name,
              path,
            }
          : { name: 'computer.browser.download', change: 'failed', file: name }
      );
    });
    await cdp.send('Browser.setDownloadBehavior', {
      behavior: 'allowAndName',
      downloadPath: downloads,
      eventsEnabled: true,
    });
    return session;
  };

  const session = (): Promise<Live> => {
    if (live !== undefined) return live;
    const connecting: Promise<Live> = connect().then(
      (made) => {
        liveBrowser = made.browser;
        made.browser.on('disconnected', () => {
          // Only this connection's: a newer one may have replaced it.
          if (live === connecting) {
            live = undefined;
            liveBrowser = undefined;
          }
        });
        if (!made.browser.isConnected() && live === connecting) {
          live = undefined;
          liveBrowser = undefined;
        }
        return made;
      },
      (error: unknown) => {
        if (live === connecting) {
          live = undefined;
          liveBrowser = undefined;
        }
        throw error;
      }
    );
    live = connecting;
    return connecting;
  };

  /** The current tab, or another if it closed, or a new one if none is left. */
  const current = async (live: Live): Promise<void> => {
    if (!live.page.isClosed()) return;
    live.page =
      live.context.pages().find((page) => !page.isClosed()) ??
      (await live.context.newPage());
  };

  /**
   * Whether the dialog the session holds is still open: another connection
   * (the owner's, a script's own) may have answered it. A page with a dialog
   * open runs no script, so one that answers has none.
   */
  const stillOpen = async (live: Live): Promise<boolean> => {
    const page = live.dialogPage;
    if (live.dialog === undefined || page === undefined) return false;
    const answers = await Promise.race([
      page.evaluate('1').then(
        () => true,
        () => false
      ),
      Bun.sleep(dialogProbeMs).then(() => false),
    ]);
    if (!answers) return true;
    live.dialog = undefined;
    live.dialogPage = undefined;
    return false;
  };

  /** Waits for the page to settle after an action: its load, then a short quiet network. */
  const settle = async (page: Page) => {
    await page
      .waitForLoadState('domcontentloaded', { timeout: loadedWithinMs })
      .catch(() => undefined);
    await page
      .waitForLoadState('networkidle', { timeout: quietWithinMs })
      .catch(() => undefined);
  };

  /** Resolves when a dialog opens, and stops listening when `done` is called. */
  const dialogOpens = (live: Live) => {
    const shown = new Promise<'dialog'>((resolve) => {
      live.dialogShown = () => resolve('dialog');
    });
    const done = () => {
      live.dialogShown = undefined;
    };
    return { shown, done };
  };

  const seen = async (
    live: Live,
    more: Partial<Seen> = {},
    {
      snapshot = true,
      from = live.page,
      hidden = [],
      mask,
    }: {
      readonly snapshot?: boolean;
      /** The tab the result describes: the one its data came from. */
      readonly from?: Page;
      /** Values the snapshot shows as `hiddenValue`. */
      readonly hidden?: readonly string[];
      /** Known-secret mask options (e.g. a vault secret injected by fillSecret). */
      readonly mask?: MaskOptions;
    } = {}
  ): Promise<Seen> => {
    const page = from;
    const title = await page.title().catch(() => '');
    const dialog =
      live.dialog === undefined
        ? undefined
        : {
            type: live.dialog.type(),
            message: live.dialog.message(),
            defaultValue: live.dialog.defaultValue(),
          };
    const pages = live.context.pages();
    const tab = { index: pages.indexOf(page), count: pages.length };
    const base = { url: page.url(), title, tab, ...more };
    const events = () => ({ events: live.events.splice(0) });
    const finalize = (result: Seen): Seen => {
      if (mask === undefined) return result;
      const redacted = maskSeen(result, mask);
      return { ...redacted.value, snapshotMasked: redacted.count };
    };
    if (dialog !== undefined) return finalize({ ...base, ...events(), dialog });
    if (!snapshot) return finalize({ ...base, ...events() });
    // A dialog that opens while the snapshot is taken would hang it.
    const opens = dialogOpens(live);
    const taken = await Promise.race([
      page.ariaSnapshot({ mode: 'ai', timeout: snapshotWithinMs }),
      opens.shown,
    ]).finally(opens.done);
    if (taken === 'dialog')
      return seen(live, more, { snapshot: false, from: page, mask });
    // Masked before it is cut or written: a cut can't split a token, and the
    // file the agent reads has none either. `step` counts them on its span.
    const { value: masked, count: snapshotMasked } = maskSecrets(taken, mask);
    const full = hidden.reduce(
      (text, value) => text.replaceAll(value, hiddenValue),
      masked
    );
    live.snapshots++;
    if (full.length <= mostSnapshot)
      return finalize({ ...base, ...events(), snapshot: full, snapshotMasked });
    await mkdir(snapshots, { recursive: true });
    const path = join(snapshots, `${Date.now()}-${live.snapshots}.yaml`);
    await writeFile(path, full);
    return finalize({
      ...base,
      ...events(),
      snapshot: `${full.slice(0, mostSnapshot)}\n… (cut at ${mostSnapshot} of ${full.length} characters: the whole snapshot is in fullSnapshot)`,
      fullSnapshot: path,
      snapshotMasked,
    });
  };

  /** How an action settles: input steps use two frames with no networkidle/popup sleep. */
  type SettleMode = 'navigate' | 'click' | 'input';

  /**
   * Does an action on the current tab, stopping early if it raised a dialog,
   * then waits for the page and returns what it saw. A failed action's error
   * carries the page as it is now, so the next step can use fresh refs.
   */
  const act = async (
    live: Live,
    run: (page: Page) => Promise<unknown>,
    {
      mask,
      settleMode = 'click',
    }: {
      readonly mask?: MaskOptions;
      readonly settleMode?: SettleMode;
    } = {}
  ): Promise<Seen> => {
    await refuseWhileDialog(live);
    const opens = dialogOpens(live);
    // A tab the action opens becomes current: wait for it rather than the old one.
    const opened =
      settleMode === 'input'
        ? undefined
        : live.context
            .waitForEvent('page', { timeout: loadedWithinMs })
            .catch(() => undefined);
    try {
      await Promise.race([run(live.page), opens.shown]);
    } catch (error) {
      opens.done();
      throw await failed(live, error, mask);
    }
    opens.done();
    if (live.dialog === undefined) {
      if (settleMode === 'input') {
        await settleQuickly(live.page, {});
      } else {
        const before = live.page;
        await Promise.race([
          settle(before),
          ...(opened === undefined ? [] : [opened]),
        ]);
        // A tab opens a moment after a click/press that opened it, often after the old page settled.
        if (
          settleMode === 'click' &&
          live.page === before &&
          opened !== undefined
        )
          await Promise.race([opened, Bun.sleep(popupGraceMs)]);
        if (live.page !== before) await settle(live.page);
      }
    }
    return seen(live, {}, { mask });
  };

  /**
   * A failed step's error, carrying the page as it is now so the next step
   * can use fresh refs, with the secrets in both masked like a result's.
   */
  const failed = async (
    live: Live,
    error: unknown,
    mask?: MaskOptions
  ): Promise<Error> => {
    const now = await seen(live, {}, { mask }).catch(() => undefined);
    const why = maskSecrets(
      error instanceof Error
        ? (error.message.split('\n')[0] ?? '')
        : String(error),
      mask
    ).value;
    return new Error(
      `${why}\nThe page may have changed: use the refs of the page as it is now.${now === undefined ? '' : `\n${JSON.stringify(wrapped(maskSeen(now, mask).value))}`}`
    );
  };

  /**
   * Lets a dangerous control by only with the step's clearance (`danger.ts`):
   * a mandate that covers it here, or an approval used up for it now.
   * Otherwise refuses, before anything is activated.
   */
  const clear = async (
    live: Live,
    danger: Danger | undefined,
    clearance: Clearance
  ): Promise<Seen['cleared']> => {
    const verdict = verdictOf(danger, clearance, hostnameOf(live.page.url()));
    return match(verdict)
      .with({ kind: 'safe' }, () => undefined)
      .with({ kind: 'mandated' }, ({ danger: mandated }) => ({
        danger: mandated,
        by: 'mandated' as const,
      }))
      .with({ kind: 'needs_approval' }, async ({ danger: asked, approval }) => {
        const used =
          useApproval === undefined
            ? false
            : await useApproval(approval, asked);
        if (!used) throw new DangerousAction(asked, 'approval_unusable');
        return { danger: asked, by: 'approved' as const };
      })
      .with({ kind: 'refused' }, ({ danger: refused }) => {
        throw new DangerousAction(refused);
      })
      .exhaustive();
  };

  /** Reads the control a step would activate and clears it (`clear`). */
  const guard = async (
    live: Live,
    field: Locator,
    activation: Activation,
    clearance: Clearance
  ): Promise<Seen['cleared']> => {
    const control = await controlOf(field, activation).catch(
      async (error: unknown) => {
        throw await failed(live, error);
      }
    );
    return clear(live, dangerOf(control, activation), clearance);
  };

  const refuseWhileDialog = async (live: Live) => {
    if (await stillOpen(live))
      throw new Error(
        'a dialog is open: answer it (answerDialog) before anything else'
      );
  };

  const tabs = async (live: Live): Promise<readonly TabInfo[]> =>
    Promise.all(
      live.context.pages().map(async (page, index) => ({
        index,
        url: page.url(),
        title: await page.title().catch(() => ''),
        current: page === live.page,
      }))
    );

  /** Only the field's length is read, never its value. */
  const fieldLength = (locator: Locator) =>
    locator.evaluate(
      (field: {
        readonly value?: unknown;
        readonly textContent: string | null;
      }) =>
        typeof field.value === 'string'
          ? field.value.length
          : (field.textContent ?? '').length,
      undefined,
      { timeout: actionTimeoutMs }
    );

  /**
   * Reads the field's length again after `pasteSettleMs`; returns undefined
   * when the element disconnected or the page navigated away (which counts as
   * accepting the value).
   */
  const settledLength = (locator: Locator) =>
    locator
      .evaluate(
        (
          field: {
            readonly value?: unknown;
            readonly textContent: string | null;
            readonly isConnected: boolean;
          },
          settleMs: number
        ) =>
          new Promise<number | undefined>((resolve) =>
            setTimeout(() => {
              if (!field.isConnected) return resolve(undefined);
              resolve(
                typeof field.value === 'string'
                  ? field.value.length
                  : (field.textContent ?? '').length
              );
            }, settleMs)
          ),
        pasteSettleMs,
        { timeout: fastActionMs }
      )
      .catch(() => undefined);

  /**
   * Pastes the clipboard into the field, then checks the field grew: a
   * clipboard that held nothing (its 20 seconds up) pastes nothing, and
   * Chromium doesn't say so. Only the field's length is read, never its value.
   * A page may set the value a moment later (its own paste handler), so the
   * field is read again after `pasteSettleMs`; one that is gone by then (a
   * code field that submitted itself, a page that moved on) took the paste.
   * Only a field still there and no longer than before fails.
   */
  const paste = async (page: Page, locator: Locator) => {
    await locator.focus({ timeout: actionTimeoutMs });
    const before = await fieldLength(locator);
    const cdp = await page.context().newCDPSession(page);
    const key = { key: 'v', code: 'KeyV', modifiers: control };
    try {
      await cdp.send('Input.dispatchKeyEvent', {
        type: 'keyDown',
        ...key,
        commands: ['paste'],
      });
      await cdp.send('Input.dispatchKeyEvent', { type: 'keyUp', ...key });
    } finally {
      await cdp.detach().catch(() => undefined);
    }
    const after = await settledLength(locator);
    if (after !== undefined && after <= before) throw new Error(nothingPasted);
    // A field that left the page after the paste can't be in a screenshot.
    if (after !== undefined) await markSecret(locator);
  };

  /**
   * Injects a vault secret directly into the focused field via CDP
   * `Input.insertText` without using the X11 clipboard. Checks that the
   * field's length grew (or disconnected/navigated) and marks it secret so
   * screenshots black it out.
   */
  const insertSecret = async (page: Page, locator: Locator, value: string) => {
    await locator.focus({ timeout: actionTimeoutMs });
    const before = await fieldLength(locator);
    const cdp = await page.context().newCDPSession(page);
    try {
      await cdp.send('Input.insertText', { text: value });
    } finally {
      await cdp.detach().catch(() => undefined);
    }
    const after = await settledLength(locator);
    if (after !== undefined && after <= before) throw new Error(nothingFilled);
    if (after !== undefined) await markSecret(locator);
  };

  const upload = async (
    page: Page,
    locator: Locator,
    paths: readonly string[]
  ) => {
    const isInput =
      (await locator.getAttribute('type', { timeout: actionTimeoutMs })) ===
      'file';
    // For a sandboxed script, read here, where each file really is.
    const files =
      places === undefined
        ? [...paths]
        : await Promise.all(
            paths.map((path) => readWithin(path, places.reads))
          );
    if (isInput) return locator.setInputFiles(files);
    const [chooser] = await Promise.all([
      page.waitForEvent('filechooser', { timeout: actionTimeoutMs }),
      locator.click({ timeout: actionTimeoutMs }),
    ]);
    await chooser.setFiles(files);
  };

  const answer = async (
    live: Live,
    accept: boolean,
    text?: string
  ): Promise<Seen> => {
    const dialog = live.dialog;
    if (dialog === undefined) throw new Error('no dialog is open');
    live.dialog = undefined;
    const opens = dialogOpens(live);
    // Someone else may have answered it already (a script's own Playwright, the owner).
    await (accept ? dialog.accept(text) : dialog.dismiss()).catch(
      () => undefined
    );
    // One dialog can follow another: a confirm, then a prompt.
    await Promise.race([settle(live.page), opens.shown]).finally(opens.done);
    return seen(live);
  };

  const targetOf = async (page: Page): Promise<string> => {
    const cdp = await page.context().newCDPSession(page);
    try {
      const { targetInfo } = await cdp.send('Target.getTargetInfo');
      return targetInfo.targetId;
    } finally {
      await cdp.detach().catch(() => undefined);
    }
  };

  /** The fast loop's view of the current tab: one snapshot with boxes, then the secret fields' types. */
  const observed = async (live: Live): Promise<Observed> => {
    const page = live.page;
    const opens = dialogOpens(live);
    const read = Promise.all([
      page.ariaSnapshot({ mode: 'ai', boxes: true, timeout: snapshotWithinMs }),
      page
        .evaluate('({ width: innerWidth, height: innerHeight })')
        .then((value) => ViewportSchema.parse(value)),
    ]);
    const got = await Promise.race([read, opens.shown]).finally(opens.done);
    if (got === 'dialog')
      throw new Error(
        'a dialog is open: answer it (answerDialog) before anything else'
      );
    const [taken, viewport] = got;
    // Masked before any model reads it: refs and roles stay, so steps still act on the real element.
    const snapshot = maskSecrets(taken).value;
    live.snapshots++;
    const inspected = await Promise.all(
      fieldRefs(snapshot, viewport).map(
        async (ref) => [ref, await inspectField(page.getByRef(ref))] as const
      )
    );
    const of = (kind: FieldKind) =>
      inspected.flatMap(([ref, info]) => (info.kind === kind ? [ref] : []));
    const nonEditable = inspected.flatMap(([ref, info]) =>
      !info.detached && !info.editable ? [ref] : []
    );
    const detached = inspected.flatMap(([ref, info]) =>
      info.detached ? [ref] : []
    );
    return observe({
      url: page.url(),
      title: maskSecrets(await page.title().catch(() => '')).value,
      snapshot,
      viewport,
      secrets: of('password'),
      codes: of('code'),
      emails: of('email'),
      nonEditable,
      detached,
    });
  };

  /** A short settle for the fast loop and input steps: DOM load, brief transition wait after clicks, two frames, or combobox suggestions. */
  const settleQuickly = async (
    page: Page,
    {
      typedInCombobox = false,
      clickedFromUrl,
    }: {
      readonly typedInCombobox?: boolean;
      readonly clickedFromUrl?: string;
    }
  ) => {
    await page
      .waitForLoadState('domcontentloaded', { timeout: loadedWithinMs })
      .catch(unlessTimedOut);
    if (clickedFromUrl !== undefined) {
      await Promise.race([
        page
          .waitForURL((url) => url.href !== clickedFromUrl, {
            timeout: clickTransitionMs,
          })
          .catch(() => undefined),
        page
          .waitForLoadState('networkidle', { timeout: clickTransitionMs })
          .catch(() => undefined),
      ]);
    }
    if (typedInCombobox)
      await page
        .getByRole('option')
        .first()
        .waitFor({ state: 'visible', timeout: suggestionsWithinMs })
        .catch(unlessTimedOut);
    else
      await page
        .evaluate(
          'new Promise((resolve) => requestAnimationFrame(() => requestAnimationFrame(resolve)))'
        )
        .catch(unlessNavigated);
  };

  /**
   * One fast-loop operation on the node it was decided on. It refuses
   * (`Stale`) when the tab moved to another URL or the node is gone or now
   * something else; Playwright's own checks refuse a hidden, disabled or
   * covered one. Then the next observation.
   */
  const fastAct = async (
    live: Live,
    act: FastAct,
    clearance: Clearance
  ): Promise<Seen> => {
    let typed: number | undefined;
    await refuseWhileDialog(live);
    const page = live.page;
    const beforeUrl = page.url();
    if (act.expect !== undefined && beforeUrl !== act.expect.url)
      throw new Error(`${staleMark} the page moved on since the decision`);
    const node = act.ref === undefined ? undefined : page.getByRef(act.ref);
    if (node !== undefined && act.expect !== undefined) {
      // A locator's own ariaSnapshot would forget the page's refs: match by role and name instead.
      // Keep exact matching only for unnamed controls (`""`) so a newly named button still fails stale;
      // named controls match non-exactly so floating-label/whitespace normalization diffs don't spin stale.
      const role = RoleSchema.parse(act.expect.role);
      const same = await node
        .and(
          page.getByRole(role, {
            name: act.expect.name,
            exact: act.expect.name === '',
          })
        )
        .count();
      if (same === 0)
        throw new Error(`${staleMark} the element changed since the decision`);
    }
    const cleared =
      act.operation === 'CLICK' && node !== undefined
        ? await guard(live, node, 'click', clearance)
        : undefined;
    const opens = dialogOpens(live);
    const run = async (): Promise<void> => {
      const target = () => {
        if (node === undefined)
          throw new Error(`${act.operation} needs an element`);
        return node;
      };
      const given = (value: string | undefined, what: string): string => {
        if (value === undefined)
          throw new Error(`${act.operation} needs ${what}`);
        return value;
      };
      switch (act.operation) {
        case 'CLICK':
          return target().click({ timeout: fastActionMs });
        case 'TYPE_TEXT': {
          const text = given(act.text, 'text');
          // A code split over one box per character moves focus on each key.
          if (act.keys === true) {
            await target().click({ timeout: fastActionMs });
            typed = Math.max(await keyDelayMs(), splitCodeKeyDelayMs);
            return target().pressSequentially(text, {
              delay: typed,
              timeout: fastActionMs * 4 + text.length * typed,
            });
          }
          return fillField(page, target(), text, fastActionMs);
        }
        case 'SELECT':
          await target().selectOption(
            { label: given(act.option, 'an option') },
            { timeout: fastActionMs }
          );
          return;
        case 'SCROLL_UP':
        case 'SCROLL_DOWN': {
          // The agent's own browser has no fixed viewport: ask the page.
          const { height } = ViewportSchema.parse(
            await page.evaluate('({ width: innerWidth, height: innerHeight })')
          );
          const sign = act.operation === 'SCROLL_UP' ? -1 : 1;
          return page.mouse.wheel(0, sign * height * scrollShare);
        }
        case 'WAIT':
          return page.waitForTimeout(fastWaitMs);
      }
    };
    try {
      await Promise.race([run(), opens.shown]);
    } catch (error) {
      opens.done();
      throw await failed(live, error);
    }
    opens.done();
    const keys = typed === undefined ? {} : { keyDelayMs: typed };
    if (live.dialog !== undefined)
      return withCleared(cleared, await seen(live, keys, { snapshot: false }));
    await settleQuickly(live.page, {
      typedInCombobox:
        act.operation === 'TYPE_TEXT' && act.expect?.role === 'combobox',
      ...(act.operation === 'CLICK' ? { clickedFromUrl: beforeUrl } : {}),
    });
    return withCleared(
      cleared,
      await seen(
        live,
        { ...keys, observed: await observed(live) },
        { snapshot: false }
      )
    );
  };

  /**
   * Puts the mask style on every frame of every open tab, since the display
   * may show any of them, not only the current one: returns how many secret
   * fields they hold and how to take the styles off. A frame that can't be
   * masked refuses the capture, so nothing is taken unmasked.
   */
  const maskEveryTab = async (
    live: Live
  ): Promise<{
    readonly masked: number;
    readonly unmask: () => Promise<void>;
  }> => {
    const frames = live.browser
      .contexts()
      .flatMap((context) => context.pages())
      .flatMap((page) => page.frames());
    const styles: ElementHandle[] = [];
    const unmask = async (): Promise<void> => {
      await Promise.all(
        styles.map((style) =>
          style
            .evaluate((element: { readonly remove: () => void }) =>
              element.remove()
            )
            .catch(() => undefined)
        )
      );
    };
    let masked = 0;
    try {
      for (const frame of frames) {
        styles.push(await frame.addStyleTag({ content: maskStyle }));
        masked += await frame.locator(secretSelector).count();
      }
    } catch (error) {
      await unmask();
      throw new Error(
        `screen: a tab that may be on the screen could not be masked, so nothing was captured (${error instanceof Error ? error.message : String(error)}); take a screenshot of the page instead`
      );
    }
    return { masked, unmask };
  };

  /**
   * A PNG of what a screenshot step asks for, with every secret field
   * blacked out (`shot.ts`), and how many there were: on the current tab,
   * or for the screen, on every open tab. The screen is read from the
   * display, so for it the pages themselves are masked by a style while the
   * frame is taken, then the style is taken away.
   */
  const shoot = async (
    live: Live,
    action: Extract<Step, { readonly kind: 'screenshot' }>
  ): Promise<{ readonly bytes: Uint8Array; readonly masked: number }> => {
    const page = live.page;
    const secrets = page.locator(secretSelector);
    const masked = await secrets.count();
    const options = {
      mask: [secrets],
      maskColor,
      timeout: actionTimeoutMs,
    };
    if (action.element !== undefined)
      return {
        bytes: await locate(page, action.element).screenshot(options),
        masked,
      };
    const area = action.area ?? { kind: 'page' };
    if (area.kind === 'page')
      return {
        bytes: await page.screenshot({
          ...options,
          fullPage: area.fullPage ?? false,
        }),
        masked,
      };
    if (area.kind === 'region') {
      const { x, y, width, height } = area;
      return {
        bytes: await page.screenshot({
          ...options,
          clip: { x, y, width, height },
        }),
        masked,
      };
    }
    const everyTab = await maskEveryTab(live);
    try {
      return { bytes: await captureScreen(), masked: everyTab.masked };
    } finally {
      await everyTab.unmask();
    }
  };

  const run = async (live: Live, action: Step): Promise<Seen> => {
    switch (action.kind) {
      case 'open':
        return act(
          live,
          (page) => page.goto(action.url, { timeout: navigationTimeoutMs }),
          { settleMode: 'navigate' }
        );
      case 'snapshot':
        return seen(live, {}, { hidden: action.hidden ?? [] });
      case 'click': {
        await refuseWhileDialog(live);
        const cleared = await guard(
          live,
          locate(live.page, action.target),
          'click',
          action
        );
        return withCleared(
          cleared,
          await act(
            live,
            (page) =>
              action.double === true
                ? locate(page, action.target).dblclick({
                    timeout: actionTimeoutMs,
                  })
                : locate(page, action.target).click({
                    timeout: actionTimeoutMs,
                  }),
            { settleMode: 'click' }
          )
        );
      }
      case 'fill':
        return act(
          live,
          (page) =>
            fillField(
              page,
              locate(page, action.target),
              action.text,
              actionTimeoutMs
            ),
          { settleMode: 'input' }
        );
      case 'type': {
        const delay = await keyDelayMs();
        // Like fill, it replaces what the field held.
        const typed = await act(
          live,
          async (page) => {
            const field = locate(page, action.target);
            // Select what it holds and delete it: unlike fill, this works on any focusable widget.
            await field.press('ControlOrMeta+a', { timeout: actionTimeoutMs });
            await field.press('Delete', { timeout: actionTimeoutMs });
            await field.pressSequentially(action.text, {
              delay,
              timeout: actionTimeoutMs + action.text.length * delay,
            });
          },
          { settleMode: 'input' }
        );
        return { ...typed, keyDelayMs: delay };
      }
      case 'paste':
        return act(live, (page) => paste(page, locate(page, action.target)), {
          settleMode: 'input',
        });
      case 'select':
        return act(
          live,
          (page) =>
            locate(page, action.target).selectOption([...action.values], {
              timeout: actionTimeoutMs,
            }),
          { settleMode: 'input' }
        );
      case 'check': {
        await refuseWhileDialog(live);
        const cleared = action.checked
          ? await guard(live, locate(live.page, action.target), 'check', action)
          : undefined;
        return withCleared(
          cleared,
          await act(
            live,
            (page) =>
              locate(page, action.target).setChecked(action.checked, {
                timeout: actionTimeoutMs,
              }),
            { settleMode: 'input' }
          )
        );
      }
      case 'hover':
        return act(
          live,
          (page) =>
            locate(page, action.target).hover({ timeout: actionTimeoutMs }),
          { settleMode: 'input' }
        );
      case 'press': {
        const { key, target } = action;
        const activation = activatingKeys[key];
        let cleared: Seen['cleared'];
        if (activation !== undefined) {
          await refuseWhileDialog(live);
          const focused =
            target === undefined
              ? live.page.locator('*:focus').first()
              : locate(live.page, target);
          // Nothing focused: the key goes to the page itself.
          if (target !== undefined || (await focused.count()) > 0)
            cleared = await guard(live, focused, activation, action);
        }
        return withCleared(
          cleared,
          await act(
            live,
            (page) =>
              target === undefined
                ? page.keyboard.press(key)
                : locate(page, target).press(key, { timeout: actionTimeoutMs }),
            { settleMode: 'click' }
          )
        );
      }
      case 'upload':
        return act(
          live,
          (page) => upload(page, locate(page, action.target), action.paths),
          { settleMode: 'click' }
        );
      case 'dialog':
        return answer(live, action.accept, action.text);
      case 'wait': {
        const { text, ms } = action;
        return act(
          live,
          (page) =>
            text === undefined
              ? page.waitForTimeout(ms ?? 1_000)
              : page
                  .getByText(text)
                  .first()
                  .waitFor({ timeout: ms ?? 15_000 }),
          { settleMode: 'input' }
        );
      }
      case 'back':
        return act(
          live,
          (page) => page.goBack({ timeout: navigationTimeoutMs }),
          { settleMode: 'navigate' }
        );
      case 'tabs':
        return seen(live, { tabs: await tabs(live) }, { snapshot: false });
      case 'switchTab': {
        const page = live.context.pages()[action.index];
        if (page === undefined)
          throw new Error(`there is no tab ${action.index}`);
        live.page = page;
        await page.bringToFront();
        return seen(live);
      }
      case 'read': {
        await refuseWhileDialog(live);
        const page = live.page;
        const text = await (action.target === undefined
          ? page.innerText('body', { timeout: actionTimeoutMs })
          : locate(page, action.target).innerText({
              timeout: actionTimeoutMs,
            })
        ).catch(async (error: unknown) => {
          throw await failed(live, error);
        });
        return seen(
          live,
          { text: text.slice(0, mostText) },
          { snapshot: false, from: page }
        );
      }
      case 'screenshot': {
        await refuseWhileDialog(live);
        const page = live.page;
        const { bytes, masked } = await shoot(live, action);
        if (places === undefined) {
          await mkdir(dirname(action.path), { recursive: true });
          await writeFile(action.path, bytes);
        } else await writeWithin(action.path, places.writes, bytes);
        return seen(
          live,
          {
            path: action.path,
            shot: { ...pngSize(bytes), bytes: bytes.length, masked },
          },
          { snapshot: false, from: page }
        );
      }
      case 'fullscreen': {
        await live.page.bringToFront();
        const cdp = await live.context.newCDPSession(live.page);
        try {
          const { windowId } = await cdp.send('Browser.getWindowForTarget');
          await cdp.send('Browser.setWindowBounds', {
            windowId,
            bounds: { windowState: 'fullscreen' },
          });
        } finally {
          await cdp.detach().catch(() => undefined);
        }
        return seen(live, {}, { snapshot: false });
      }
      case 'observe':
        await refuseWhileDialog(live);
        return seen(
          live,
          { observed: await observed(live) },
          { snapshot: false }
        );
      case 'act':
        return fastAct(live, action.act, action);
      case 'page': {
        const page = live.page;
        // A script's raw page passes no guard: a page that takes payment needs an approval for it.
        const takesPayment =
          (await page.locator(cardFields.join(', ')).count()) > 0;
        const cleared = await clear(
          live,
          takesPayment ? 'payment' : undefined,
          action
        );
        return withCleared(
          cleared,
          await seen(
            live,
            { attach: { endpoint, targetId: await targetOf(page) } },
            { snapshot: false, from: page }
          )
        );
      }
    }
  };

  // One step at a time: two scripts' steps on one tab would take each other's
  // events, dialogs and current tab.
  let queue: Promise<unknown> = Promise.resolve();
  const inTurn = <Value>(
    work: (live: Live) => Promise<Value>,
    ready?: () => Promise<void>
  ): Promise<Value> => {
    const one = async (): Promise<Value> => {
      const live = await session();
      await current(live);
      // Its turn has come: who drives may have changed while it waited.
      await ready?.();
      // The tab the agent works in is the one on its screen, so its owner
      // watches and can take over the real page, never a background tab.
      await live.page.bringToFront();
      return work(live);
    };
    const next = queue.then(one, one);
    queue = next.catch(() => undefined);
    return next;
  };

  /**
   * The value of a field (an input's value, else its text) on the current
   * tab: for the agent's own process to store in the vault, never to return
   * to a script or the model.
   */
  const fieldValue = async (live: Live, target: Target): Promise<string> => {
    await refuseWhileDialog(live);
    const locator = locate(live.page, target);
    // A form field holds its value; anything else (a token shown as text)
    // holds it as its text.
    const element = await locator.evaluate(
      (found: { readonly localName: string }) => found.localName,
      undefined,
      { timeout: actionTimeoutMs }
    );
    await markSecret(locator);
    return formFields.includes(element)
      ? locator.inputValue({ timeout: actionTimeoutMs })
      : locator.innerText({ timeout: actionTimeoutMs });
  };

  return {
    /** Whether the CDP session is currently connected (avoids redundant /json/version probes). */
    connected: (): boolean => liveBrowser?.isConnected() === true,
    /** Does one step on the current tab, after any step already running. */
    step: (action: Step, ready?: () => Promise<void>): Promise<Seen> =>
      inTurn((live) => run(live, action), ready),
    /** Reads one element's value, in turn with the steps. Never for a script or the model. */
    read: (target: Target, ready?: () => Promise<void>): Promise<string> =>
      inTurn((live) => fieldValue(live, target), ready),
    /** Injects a vault secret into a field via CDP Input.insertText, in turn with the steps. */
    fillSecret: (
      target: Target,
      value: string,
      ready?: () => Promise<void>
    ): Promise<Seen> =>
      inTurn(
        (live) =>
          act(live, (page) => insertSecret(page, locate(page, target), value), {
            mask: vaultSecretMask(value),
            settleMode: 'input',
          }),
        ready
      ),
    /** Disconnects; the browser keeps running. */
    close: async () => {
      const current = live;
      live = undefined;
      liveBrowser = undefined;
      if (current !== undefined) await (await current).browser.close();
    },
  };
};

export type BrowserSession = ReturnType<typeof browserSession>;
