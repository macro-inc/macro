/**
 * The page side of a solve, over the agent's own browser (CDP): read the
 * facts `detect` needs, put a solved token where the widget keeps it and run
 * the page's callback, and see what the page did after. Reads no page text
 * beyond the title, and never clicks or types into the widget.
 */
import { chromium } from 'playwright-core';
import type { Challenge, PageFacts, Puzzle, Widget } from './detect.ts';

/**
 * The little of the page's DOM the functions below touch, typed here: they
 * run in the page, and this package has no DOM types of its own.
 */
type PageElement = {
  readonly tagName: string;
  getAttribute(name: string): string | null;
  value?: string;
  textContent: string | null;
  querySelectorAll(selector: string): ArrayLike<PageElement>;
};
type PageDocument = {
  readonly title: string;
  readonly scripts: ArrayLike<{ readonly src: string }>;
  querySelectorAll(selector: string): ArrayLike<PageElement>;
  getElementById(id: string): unknown;
  getElementsByClassName(name: string): { readonly length: number };
};
type PageGlobals = { readonly document: PageDocument } & Record<
  string,
  unknown
>;

export type Page = Awaited<
  ReturnType<Awaited<ReturnType<typeof chromium.connectOverCDP>>['newPage']>
>;

/** Runs `use` on the newest tab of the browser at `endpoint`, then disconnects. */
export const withCurrentPage = async <Value>(
  endpoint: string,
  use: (page: Page) => Promise<Value>
): Promise<Value> => {
  const browser = await chromium.connectOverCDP(endpoint);
  try {
    const [context] = browser.contexts();
    if (context === undefined) throw new Error('the browser has no window');
    const page = context.pages().at(-1);
    if (page === undefined) throw new Error('the browser has no tab open');
    return await use(page);
  } finally {
    // Disconnects; the browser keeps running.
    await browser.close();
  }
};

/** The tab's DevTools target id: stable for the tab's life, across connections. */
export const targetIdOf = async (page: Page): Promise<string> => {
  const session = await page.context().newCDPSession(page);
  try {
    const { targetInfo } = await session.send('Target.getTargetInfo');
    return targetInfo.targetId;
  } finally {
    await session.detach();
  }
};

/**
 * Runs `use` on the tab with DevTools target `targetId`, or answers
 * undefined when that tab is gone, then disconnects.
 */
export const withTargetPage = async <Value>(
  endpoint: string,
  targetId: string,
  use: (page: Page) => Promise<Value>
): Promise<Value | undefined> => {
  const browser = await chromium.connectOverCDP(endpoint);
  try {
    for (const context of browser.contexts())
      for (const page of context.pages())
        if ((await targetIdOf(page)) === targetId) return await use(page);
    return undefined;
  } finally {
    await browser.close();
  }
};

/** Ids and classes `detect` treats as a challenge page's own. */
const markerNames = [
  'challenge-form',
  'cf-chl-widget',
  'h-captcha',
  'aws-waf-token',
  'geetest_captcha',
  'px-captcha',
  'frc-captcha',
  'mtcaptcha',
];

/** Elements named for a captcha, where a picture or slider puzzle is looked for. */
export const puzzleHolders =
  '[id*="captcha" i], [class*="captcha" i], [aria-label*="captcha" i]';
const sliderElements = 'input[type="range"], [role="slider"]';
export const tileElements = 'img, canvas, [role="gridcell"]';

type RawWidget = {
  readonly className: string;
  readonly siteKey: string;
  readonly size: string | null;
  readonly action: string | null;
  readonly cdata: string | null;
  readonly dataS: string | null;
  readonly callback: string | null;
};

const present = (value: string | null): string | undefined =>
  value === null || value === '' ? undefined : value;

const asWidget = (raw: RawWidget): Widget => {
  const optional = {
    size: present(raw.size),
    action: present(raw.action),
    cdata: present(raw.cdata),
    dataS: present(raw.dataS),
    callback: present(raw.callback),
  };
  const defined = Object.fromEntries(
    Object.entries(optional).filter(([, value]) => value !== undefined)
  );
  return { className: raw.className, siteKey: raw.siteKey, ...defined };
};

/** What `detect` needs from the current page. */
export const readFacts = async (page: Page): Promise<PageFacts> => {
  const read = await page.evaluate(
    ({ markers, holders, sliders, tiles }) => {
      const { document } = globalThis as unknown as PageGlobals;
      const widgets = Array.from(
        document.querySelectorAll('[data-sitekey]')
      ).map((element) => ({
        className: element.getAttribute('class') ?? '',
        siteKey: element.getAttribute('data-sitekey') ?? '',
        size: element.getAttribute('data-size'),
        action: element.getAttribute('data-action'),
        cdata: element.getAttribute('data-cdata'),
        dataS: element.getAttribute('data-s'),
        callback: element.getAttribute('data-callback'),
      }));
      const scripts = Array.from(document.scripts).map((script) => script.src);
      const found = markers.filter(
        (name) =>
          document.getElementById(name) !== null ||
          document.getElementsByClassName(name).length > 0
      );
      // A picture grid or a slider inside an element named for a captcha.
      let puzzle: Puzzle | null = null;
      for (const holder of Array.from(document.querySelectorAll(holders))) {
        if (holder.querySelectorAll(sliders).length > 0) puzzle = 'slider';
        const count = holder.querySelectorAll(tiles).length;
        if (count === 9 || count === 16) puzzle = 'imageTiles';
        if (puzzle !== null) break;
      }
      return {
        title: document.title,
        widgets,
        scripts,
        markers: found,
        puzzle,
      };
    },
    {
      markers: markerNames,
      holders: puzzleHolders,
      sliders: sliderElements,
      tiles: tileElements,
    }
  );
  return {
    url: page.url(),
    title: read.title,
    widgets: read.widgets
      .filter((widget) => widget.siteKey !== '')
      .map(asWidget),
    frames: page.frames().map((frame) => frame.url()),
    scripts: read.scripts.filter((src) => src !== ''),
    markers: read.markers,
    ...(read.puzzle === null ? {} : { puzzle: read.puzzle }),
  };
};

/** What putting a token in the page did. */
export type Injected = {
  /** Response fields that now hold the token. */
  readonly filled: number;
  /** The widget's own callback: run, threw, named but not found, or none named. */
  readonly callback: 'ran' | 'threw' | 'missing' | 'none';
  /**
   * Where the callback was looked for: the widget's `data-callback`, or
   * reCAPTCHA's own config for a widget rendered from script; `none` when
   * neither applies (a v3 or Turnstile widget with no `data-callback`).
   */
  readonly callbackFrom: 'dataCallback' | 'config' | 'none';
  /** Distinct callbacks found there for this site key. */
  readonly callbacksFound: number;
  /** reCAPTCHA v3: `grecaptcha.execute` now answers with the token. */
  readonly executeAnswered: boolean;
};

/** Where each kind's widget keeps its token. */
const responseFields: Record<Challenge['kind'], readonly string[]> = {
  recaptchaV2: ['g-recaptcha-response'],
  recaptchaV3: ['g-recaptcha-response'],
  turnstile: ['cf-turnstile-response', 'g-recaptcha-response'],
};

/**
 * Puts `token` where the page reads it: the widget's response fields, and
 * for reCAPTCHA v3, `grecaptcha.execute`, which the page calls when it
 * wants a token. Then runs the widget's callback as the widget would once
 * solved: the one its `data-callback` names, or, for reCAPTCHA rendered from
 * script (`grecaptcha.render(element, { callback })`, which names none in
 * the DOM), the callback reCAPTCHA keeps in `___grecaptcha_cfg.clients` for
 * this site key. Some sign-up pages enable their button only from
 * that callback, so a filled field alone leaves them stuck. For v2,
 * `grecaptcha.getResponse` answers the token too.
 */
export const injectToken = (
  page: Page,
  {
    challenge,
    token,
    callback,
  }: {
    readonly challenge: Challenge;
    readonly token: string;
    readonly callback?: string;
  }
): Promise<Injected> =>
  page.evaluate(
    ({ names, token, callback, v3, v2, siteKey }) => {
      const scope = globalThis as unknown as PageGlobals;
      let filled = 0;
      for (const name of names) {
        const fields = scope.document.querySelectorAll(
          `[name="${name}"], #${name}`
        );
        for (const field of Array.from(fields)) {
          field.value = token;
          if (field.tagName === 'TEXTAREA') field.textContent = token;
          filled += 1;
        }
      }

      // The page's grecaptcha is its own global; v3 asks it for a token.
      type Grecaptcha = {
        execute?: () => Promise<string>;
        getResponse?: () => string;
        enterprise?: {
          execute?: () => Promise<string>;
          getResponse?: () => string;
        };
      };
      let executeAnswered = false;
      if (v3) {
        const grecaptcha = scope.grecaptcha as Grecaptcha | undefined;
        if (grecaptcha !== undefined) {
          // Answers once with the token, then puts the page's own back: a
          // token is single-use, and a later call needs a fresh one.
          const once = (
            owner: { execute?: () => Promise<string> },
            original: (() => Promise<string>) | undefined
          ) => {
            owner.execute = () => {
              if (original === undefined) delete owner.execute;
              else owner.execute = original;
              return Promise.resolve(token);
            };
          };
          once(grecaptcha, grecaptcha.execute);
          if (grecaptcha.enterprise !== undefined)
            once(grecaptcha.enterprise, grecaptcha.enterprise.execute);
          executeAnswered = true;
        }
      }

      // A v2 page often asks the widget for its answer on submit
      // (`grecaptcha.getResponse()`), which reads reCAPTCHA's own state,
      // not the field: answer with the token, as a solved widget would.
      if (v2) {
        const grecaptcha = scope.grecaptcha as Grecaptcha | undefined;
        if (grecaptcha !== undefined) {
          grecaptcha.getResponse = () => token;
          if (grecaptcha.enterprise !== undefined)
            grecaptcha.enterprise.getResponse = () => token;
        }
      }

      type Callback = { readonly holder: unknown; readonly run: unknown };

      // A global function named by a possibly dotted path (`app.onSolved`),
      // with the object that holds it, so a method keeps its `this`.
      const named = (path: string): Callback => {
        let holder: unknown;
        let run: unknown = scope;
        for (const part of path.split('.')) {
          holder = run;
          run =
            run === null || run === undefined
              ? undefined
              : (run as Record<string, unknown>)[part];
        }
        return { holder, run };
      };

      // reCAPTCHA keeps each widget's render parameters (`sitekey`,
      // `callback`) somewhere inside `___grecaptcha_cfg.clients`, under
      // property names that change between its releases: walk the plain
      // objects (never DOM nodes or windows) a few levels down for them.
      const rendered = (): Callback[] => {
        const config = scope.___grecaptcha_cfg as
          | { readonly clients?: Record<string, unknown> }
          | undefined;
        if (config?.clients === undefined) return [];
        const found: Callback[] = [];
        const seen = new Set<unknown>();
        const walk = (value: unknown, depth: number) => {
          if (value === null || typeof value !== 'object') return;
          if (depth > 6 || seen.has(value)) return;
          seen.add(value);
          const fields = value as Record<string, unknown>;
          if ('nodeType' in fields || 'window' in fields) return;
          const run = fields.callback;
          if (
            (typeof run === 'function' || typeof run === 'string') &&
            fields.sitekey === siteKey
          )
            found.push(
              typeof run === 'string' ? named(run) : { holder: value, run }
            );
          for (const name of Object.keys(fields)) {
            try {
              walk(fields[name], depth + 1);
            } catch {
              // A getter that throws: not where the parameters are.
            }
          }
        };
        for (const client of Object.values(config.clients)) {
          try {
            walk(client, 0);
          } catch {
            // A client that can't be read: not where the parameters are.
          }
        }
        return found;
      };

      const callbackFrom =
        callback !== null
          ? ('dataCallback' as const)
          : v2
            ? ('config' as const)
            : ('none' as const);
      const callbacks =
        callbackFrom === 'dataCallback'
          ? [named(callback as string)]
          : callbackFrom === 'config'
            ? rendered()
            : [];
      // One widget's callback runs once, even if reCAPTCHA keeps it twice.
      const functions = new Map<unknown, unknown>();
      for (const { holder, run } of callbacks)
        if (typeof run === 'function' && !functions.has(run))
          functions.set(run, holder);
      const found = {
        filled,
        executeAnswered,
        callbackFrom,
        callbacksFound: functions.size,
      };
      if (functions.size === 0)
        return {
          ...found,
          callback:
            callbackFrom === 'dataCallback'
              ? ('missing' as const)
              : ('none' as const),
        };
      let ran = false;
      let threw = false;
      for (const [run, holder] of functions) {
        try {
          (run as (this: unknown, token: string) => unknown).call(
            holder,
            token
          );
          ran = true;
        } catch {
          threw = true;
        }
      }
      return {
        ...found,
        callback: ran
          ? ('ran' as const)
          : threw
            ? ('threw' as const)
            : ('missing' as const),
      };
    },
    {
      names: responseFields[challenge.kind],
      token,
      callback: callback ?? null,
      v3: challenge.kind === 'recaptchaV3',
      v2: challenge.kind === 'recaptchaV2',
      siteKey: challenge.siteKey,
    }
  );

/**
 * Whether the widget's response field still holds a token: in the form a
 * widget sits in, or anywhere when no widget has a form. A provider that
 * rejected or expired the token clears it.
 */
export const tokenInField = (
  page: Page,
  challenge: Challenge
): Promise<boolean> =>
  page.evaluate((names) => {
    type Field = {
      readonly value?: string;
      closest(selector: string): unknown;
    };
    const { document } = globalThis as unknown as {
      document: {
        querySelectorAll(selector: string): ArrayLike<Field>;
      };
    };
    const forms = new Set<unknown>(
      Array.from(document.querySelectorAll('[data-sitekey]'))
        .map((widget) => widget.closest('form'))
        .filter((form) => form !== null)
    );
    return names.some((name) =>
      Array.from(document.querySelectorAll(`[name="${name}"]`)).some(
        (field) =>
          (field.value ?? '') !== '' &&
          (forms.size === 0 || forms.has(field.closest('form')))
      )
    );
  }, responseFields[challenge.kind]);

/** How long the page gets to react to a token before it is looked at again. */
export const settleMs = 5_000;

/** Waits for the page to navigate or settle after a token, up to `timeout`. */
export const settle = async (
  page: Page,
  from: string,
  timeout = settleMs
): Promise<void> => {
  try {
    await page.waitForURL((url) => url.href !== from, { timeout });
    await page.waitForLoadState('domcontentloaded', { timeout });
  } catch {
    // No navigation: the page reacted in place, or not at all.
  }
};
