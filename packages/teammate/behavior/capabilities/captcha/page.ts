/**
 * The page side of a solve, over the agent's own browser (CDP): read the
 * facts `detect` needs, put a solved token where the widget keeps it and run
 * the page's callback, and see what the page did after. Reads no page text
 * beyond the title, and never clicks or types into the widget.
 */
import { chromium, type Request } from 'playwright-core';
import { waitForBrowser } from '../../context/desktop-ready.ts';
import type { Challenge, PageFacts, Puzzle, Widget } from './detect.ts';
import {
  inIsolatedWorld,
  type Measure,
  NavigatedAway,
  type ReadOf,
  unmeasured,
} from './isolated.ts';

/**
 * The little of the page's DOM the functions below touch, typed here: they
 * run in the page (its own world, or an isolated one), and this package has
 * no DOM types of its own.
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
type PageGlobals = {
  readonly document: PageDocument;
  readonly navigator: { readonly userAgent: string };
} & Record<string, unknown>;

export type Page = Awaited<
  ReturnType<Awaited<ReturnType<typeof chromium.connectOverCDP>>['newPage']>
>;

/** Runs `use` on the newest tab of the browser at `endpoint`, then disconnects. */
export const withCurrentPage = async <Value>(
  endpoint: string,
  use: (page: Page) => Promise<Value>
): Promise<Value> => {
  await waitForBrowser(endpoint);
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
  await waitForBrowser(endpoint);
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

type RawFacts = {
  readonly title: string;
  readonly widgets: readonly RawWidget[];
  readonly scripts: readonly string[];
  readonly markers: readonly string[];
  readonly puzzle: Puzzle | null;
  readonly userAgent: string;
};

/** Reads the page's facts; run in an isolated world, never the page's own. */
const readPage = (
  markers: readonly string[],
  holders: string,
  sliders: string,
  tiles: string
): RawFacts => {
  const { document, navigator } = globalThis as unknown as PageGlobals;
  const widgets = Array.from(document.querySelectorAll('[data-sitekey]')).map(
    (element) => ({
      className: element.getAttribute('class') ?? '',
      siteKey: element.getAttribute('data-sitekey') ?? '',
      size: element.getAttribute('data-size'),
      action: element.getAttribute('data-action'),
      cdata: element.getAttribute('data-cdata'),
      dataS: element.getAttribute('data-s'),
      callback: element.getAttribute('data-callback'),
    })
  );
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
    userAgent: navigator.userAgent,
  };
};

/** The page's facts, and the document load they were read from. */
export type PageRead = {
  readonly facts: PageFacts;
  /** Changes only when a new document loads, never on `pushState`. */
  readonly loaderId: string;
};

/**
 * What `detect` needs from the current page, read in an isolated world so
 * a page that rewrites its own built-ins can't fake a widget being gone.
 * The frames are the browser's own list, never the page's DOM.
 */
export const readPageFacts = async (
  page: Page,
  measure: Measure = unmeasured,
  of: ReadOf = 'find'
): Promise<PageRead> => {
  const { value: read, loaderId } = await measure(of, () =>
    inIsolatedWorld(page, readPage, [
      markerNames,
      puzzleHolders,
      sliderElements,
      tileElements,
    ])
  );
  return {
    facts: {
      url: page.url(),
      title: read.title,
      widgets: read.widgets
        .filter((widget) => widget.siteKey !== '')
        .map(asWidget),
      frames: page.frames().map((frame) => frame.url()),
      scripts: read.scripts.filter((src) => src !== ''),
      markers: read.markers,
      ...(read.puzzle === null ? {} : { puzzle: read.puzzle }),
      userAgent: read.userAgent,
    },
    loaderId,
  };
};

/** What `detect` needs from the current page. */
export const readFacts = async (
  page: Page,
  measure: Measure = unmeasured
): Promise<PageFacts> => (await readPageFacts(page, measure)).facts;

/** What putting a token in the page did. */
export type Injected = {
  /** Response fields that now hold the token, counted where the page can't answer for itself. */
  readonly filled: number;
  /** False when the page moved on before they could be counted (a callback that submits): `filled` is then 0. */
  readonly filledRead: boolean;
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
  /**
   * The longest delay of the timers the callback set while it ran, up to
   * {@link settleMs}: a page that moves on a timer (`setTimeout(next, 2000)`)
   * is waited for that long. 0 when it set none.
   */
  readonly timerMs: number;
};

/** How many fields named one of `names` hold `token`; run in an isolated world. */
const fieldsHolding = (names: readonly string[], token: string): number => {
  const { document } = globalThis as unknown as PageGlobals;
  let holding = 0;
  for (const name of names)
    for (const field of Array.from(
      document.querySelectorAll(`[name="${name}"], #${name}`)
    ))
      if (field.value === token) holding += 1;
  return holding;
};

/** Where each kind's widget keeps its token. */
export const responseFields: Record<Challenge['kind'], readonly string[]> = {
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
export const injectToken = async (
  page: Page,
  {
    challenge,
    token,
    callback,
  }: {
    readonly challenge: Challenge;
    readonly token: string;
    readonly callback?: string;
  },
  measure: Measure = unmeasured
): Promise<Injected> => {
  // Filling the fields and running the callback are the page's own: its world.
  const injected = await page.evaluate(
    ({ names, token, callback, v3, v2, siteKey, settleMs }) => {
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
          timerMs: 0,
          callback:
            callbackFrom === 'dataCallback'
              ? ('missing' as const)
              : ('none' as const),
        };
      let ran = false;
      let threw = false;
      // The timers the callback sets while it runs, seen through the page's
      // own setTimeout, which is put back as soon as it returns.
      let timerMs = 0;
      type SetTimeout = (
        run: unknown,
        ms?: number,
        ...rest: unknown[]
      ) => unknown;
      const pageTimeout = scope.setTimeout as SetTimeout;
      const timers: SetTimeout = (run, ms, ...rest) => {
        const delay = Number(ms ?? 0);
        if (Number.isFinite(delay) && delay <= settleMs)
          timerMs = Math.max(timerMs, delay);
        return pageTimeout.call(scope, run, ms, ...rest);
      };
      (scope as Record<string, unknown>).setTimeout = timers;
      try {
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
      } finally {
        if (scope.setTimeout === timers)
          (scope as Record<string, unknown>).setTimeout = pageTimeout;
      }
      return {
        ...found,
        timerMs,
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
      settleMs,
    }
  );
  // How many fields took it is read where the page can't answer for itself.
  try {
    const { value: filled } = await measure('fields', () =>
      inIsolatedWorld(page, fieldsHolding, [
        responseFields[challenge.kind],
        token,
      ])
    );
    return { ...injected, filled, filledRead: true };
  } catch (error) {
    if (!(error instanceof NavigatedAway)) throw error;
    return { ...injected, filled: 0, filledRead: false };
  }
};

/** How long the page gets to react to a token before it is looked at again. */
export const settleMs = 5_000;

/**
 * How long a page whose widget callback ran gets, unless it is still busy:
 * the callback is how such a page reacts, so by then it has (enabled its
 * button, say) or has started to (a request, a navigation).
 */
export const quickSettleMs = 1_000;

/** How long without a request starting or ending before a busy page counts as done. */
const quietMs = 300;

/** The page's own requests that may end in a navigation: not images, scripts or beacons. */
const reactingTypes: ReadonlySet<string> = new Set([
  'document',
  'xhr',
  'fetch',
]);

/**
 * Roughly the site of a host: its last two labels. Wider than the real
 * registrable domain under a two-part suffix (`co.uk`), which only makes a
 * settle wait longer.
 */
const siteOf = (host: string): string => host.split('.').slice(-2).join('.');

/**
 * The page's own requests from now on (its site's documents, XHRs and
 * fetches), so a settle can tell a page still reacting from one done: done
 * once none is in flight, no navigation is under way, and none started or
 * ended for {@link quietMs}.
 */
export const watchActivity = (page: Page) => {
  const site = siteOf(new URL(page.url()).hostname);
  const inFlight = new Set<Request>();
  let navigation: Request | undefined;
  let lastAt = 0;
  let quietTimer: ReturnType<typeof setTimeout> | undefined;
  const waiting: (() => void)[] = [];
  const idle = () => inFlight.size === 0 && navigation === undefined;
  const changed = () => {
    lastAt = Date.now();
    clearTimeout(quietTimer);
    quietTimer = idle()
      ? setTimeout(() => {
          for (const resolve of waiting.splice(0)) resolve();
        }, quietMs)
      : undefined;
  };
  const own = (request: Request) => {
    if (!reactingTypes.has(request.resourceType())) return false;
    try {
      return siteOf(new URL(request.url()).hostname) === site;
    } catch {
      return false;
    }
  };
  const started = (request: Request) => {
    if (!own(request)) return;
    inFlight.add(request);
    try {
      if (request.isNavigationRequest() && request.frame() === page.mainFrame())
        navigation = request;
    } catch {
      // A request with no frame (a service worker's): not a navigation.
    }
    changed();
  };
  const ended = (request: Request) => {
    if (!inFlight.delete(request)) return;
    // One that ended without a new page (a 204, a failure): not under way any more.
    if (request === navigation) navigation = undefined;
    changed();
  };
  page.on('request', started);
  page.on('requestfinished', ended);
  page.on('requestfailed', ended);
  changed();
  return {
    /** Settles once the page's own requests are quiet, now or later. */
    quiet: (): Promise<void> =>
      idle() && Date.now() - lastAt >= quietMs
        ? Promise.resolve()
        : new Promise((resolve) => {
            waiting.push(resolve);
          }),
    stop: () => {
      clearTimeout(quietTimer);
      page.off('request', started);
      page.off('requestfinished', ended);
      page.off('requestfailed', ended);
    },
  };
};

export type Activity = ReturnType<typeof watchActivity>;

/**
 * Waits for the page to navigate or settle after a token, up to `timeout`
 * ({@link settleMs} unless given). A page whose widget callback ran
 * (`activity` given) is looked at after {@link quickSettleMs} instead, or
 * just after the longest timer its callback set (`timerMs`), unless it is
 * still busy then (a request in flight, a navigation under way): then the
 * wait goes on until it is quiet, it navigates, or `timeout` is up, so a slow
 * redirect is still caught.
 */
export const settle = async (
  page: Page,
  from: string,
  timeout = settleMs,
  activity?: Activity,
  timerMs = 0
): Promise<void> => {
  let moved = false;
  const navigated = page
    .waitForURL((url) => url.href !== from, {
      timeout,
      waitUntil: 'commit',
    })
    .then(
      () => {
        moved = true;
      },
      () => {
        // No navigation: the page reacted in place, or not at all.
      }
    );
  if (activity === undefined) await navigated;
  else {
    const start = Date.now();
    await Promise.race([
      navigated,
      Bun.sleep(Math.min(timeout, Math.max(quickSettleMs, timerMs + quietMs))),
    ]);
    if (!moved)
      await Promise.race([
        navigated,
        activity.quiet(),
        Bun.sleep(Math.max(0, timeout - (Date.now() - start))),
      ]);
  }
  if (!moved) return;
  try {
    await page.waitForLoadState('domcontentloaded', { timeout });
  } catch {
    // Still loading: looked at as it is.
  }
};
