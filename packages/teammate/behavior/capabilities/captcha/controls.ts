/**
 * The page's controls, for the fallback's model: the check's widget,
 * frames, tiles and sliders, and the one or two buttons that submit it,
 * each with a ref that stays on its element for the run, and the few things
 * done to one by ref (look, click, drag). Nothing else on the page is ever
 * handed out or acted on: only what is inside the check's own frames or
 * container, or a Verify-like button beside its widget, never one whose
 * label reads like buying, paying or deleting. That is decided in the page
 * when a ref is handed out, and again before every action. Reads no page
 * text beyond a short label per control.
 */
import { checkFrameHosts, isCheckFrame } from './detect.ts';
import type { Page } from './page.ts';
import { puzzleHolders } from './page.ts';

/** The attribute a control's ref is kept in, on the element itself. */
const refAttribute = 'data-solver-ref';
/** A ref: the run's own prefix, then a number no other control of the run has. */
export const refPattern = /^[a-z]{6}-\d+$/;
/** Longest label kept. */
const labelLength = 40;
/** Most controls one snapshot lists. */
const mostControls = 80;
/** How far from a widget, in CSS pixels, a button still counts as beside it. */
const besidePx = 150;

/**
 * Labels of a button beside a widget that submits the check. Whole labels
 * only; `submit` counts only inside the widget's own form.
 */
const submitsCheck =
  /^(verify( me| now| you are human)?|continue|next|confirm|submit|i'?m not a robot|i am not a robot|i'?m (a )?human|i am (a )?human)\W*$/;
/** Words that make a control never ours, wherever it is: deciding these is a person's. */
const neverPress =
  /\b(buy|pay|payment|purchase|order|checkout|check out|delete|remove|cancel|unsubscribe|subscribe|subscription|transfer|send|money|donate|withdraw|close account|sign out|log ?out)\b/;

/** The check's own controls come first, so a page full of buttons can't push them out. */
const roleOrder: readonly Role[] = [
  'puzzle',
  'tile',
  'widget',
  'slider',
  'checkbox',
  'frame',
  'button',
];

export type Role =
  | 'puzzle'
  | 'tile'
  | 'widget'
  | 'frame'
  | 'slider'
  | 'checkbox'
  | 'button';

export type Control = {
  readonly ref: string;
  readonly role: Role;
  readonly label: string;
  /** A tile's place in its puzzle, row-major from 0. */
  readonly tile?: number;
};

export type Snapshot = {
  /** Each frame's host, the page's own first. */
  readonly frames: readonly string[];
  readonly controls: readonly Control[];
};

/** What the page function below is given. */
type ClassifyArguments = {
  readonly prefix: string;
  /** The ref to give an element that has none of this run's yet. */
  readonly nextRef: string;
  readonly attribute: string;
  readonly holders: string;
  /** Whether the element's frame is a check's own. */
  readonly checkFrame: boolean;
  readonly frameHosts: readonly string[];
  readonly submitsCheck: string;
  readonly neverPress: string;
  readonly besidePx: number;
  readonly labelLength: number;
  /** A role to give the element whatever it is (a puzzle's tile). */
  readonly role?: Role;
};

/** What the page says of one element. */
type Classified = {
  readonly visible: boolean;
  readonly role: Role;
  readonly label: string;
  /** Inside the check, or a button that submits it: the only kind handed out or acted on. */
  readonly ours: boolean;
  /** Its ref, set only when it is ours. */
  readonly ref?: string;
};

/**
 * Runs in the page, on one element: its role, its short label, and whether
 * it is one of the check's own controls. Self-contained, as a page function
 * must be.
 */
const classify = (element: unknown, given: ClassifyArguments): Classified => {
  type Rect = {
    readonly left: number;
    readonly right: number;
    readonly top: number;
    readonly bottom: number;
  };
  type Node = {
    getAttribute(name: string): string | null;
    setAttribute(name: string, value: string): void;
    matches(selector: string): boolean;
    closest(selector: string): Node | null;
    contains(other: Node): boolean;
    querySelectorAll(selector: string): ArrayLike<Node>;
    getClientRects(): { readonly length: number };
    getBoundingClientRect(): Rect;
    readonly parentElement: Node | null;
    readonly textContent: string | null;
    readonly value?: string;
    readonly src?: string;
  };
  const node = element as Node;
  const { document } = globalThis as unknown as {
    document: { querySelectorAll(selector: string): ArrayLike<Node> };
  };
  const short = (text: string | null | undefined): string =>
    (text ?? '').replace(/\s+/g, ' ').trim();
  const label = short(
    node.getAttribute('aria-label') ??
      node.getAttribute('alt') ??
      node.getAttribute('title') ??
      (node.matches('input') ? node.value : undefined) ??
      node.textContent
  );
  const role: Role =
    given.role ??
    (node.matches('[data-sitekey]')
      ? 'widget'
      : node.matches(given.holders)
        ? 'puzzle'
        : node.matches('iframe')
          ? 'frame'
          : node.matches('input[type="range"], [role="slider"]')
            ? 'slider'
            : node.matches('input[type="checkbox"], [role="checkbox"]')
              ? 'checkbox'
              : 'button');

  const checkFrameElement = (frame: Node): boolean => {
    try {
      const url = new URL(frame.src ?? '');
      return given.frameHosts.some((entry) => {
        const [host, path] = entry.split(' ');
        return url.host === host && url.pathname.startsWith(path ?? '/');
      });
    } catch {
      return false;
    }
  };
  // A captcha-named element is the check's container only when it holds a puzzle.
  const puzzleHolder = (): Node | undefined => {
    let holder = node.closest(given.holders);
    while (holder !== null) {
      const tiles = holder.querySelectorAll(
        'img, canvas, [role="gridcell"]'
      ).length;
      const sliders = holder.querySelectorAll(
        'input[type="range"], [role="slider"]'
      ).length;
      if (tiles === 9 || tiles === 16 || sliders > 0) return holder;
      holder = holder.parentElement?.closest(given.holders) ?? null;
    }
    return undefined;
  };
  const widgets = [
    ...Array.from(document.querySelectorAll('[data-sitekey]')),
    ...Array.from(document.querySelectorAll('iframe')).filter(
      checkFrameElement
    ),
  ];
  const gap = (first: Rect, second: Rect): number =>
    Math.max(
      first.left - second.right,
      second.left - first.right,
      first.top - second.bottom,
      second.top - first.bottom,
      0
    );
  const submitter = new RegExp(given.submitsCheck);
  const words =
    `${label} ${short(node.textContent)} ${short(node.getAttribute('value'))}`.toLowerCase();
  const ours = ((): boolean => {
    if (new RegExp(given.neverPress).test(words)) return false;
    if (given.checkFrame) return true;
    if (role === 'frame' && !checkFrameElement(node)) return false;
    if (puzzleHolder() !== undefined) return true;
    if (widgets.some((widget) => widget === node || widget.contains(node)))
      return true;
    if (role !== 'button') return false;
    const text = label.toLowerCase();
    if (!submitter.test(text)) return false;
    const submit = text.startsWith('submit');
    const box = node.getBoundingClientRect();
    return widgets.some((widget) => {
      const form = widget.closest('form');
      if (form !== null) return form.contains(node);
      if (submit) return false;
      if (widget.parentElement?.contains(node) === true) return true;
      return gap(widget.getBoundingClientRect(), box) <= given.besidePx;
    });
  })();
  let ref: string | undefined;
  if (ours) {
    const kept = node.getAttribute(given.attribute);
    ref = kept?.startsWith(`${given.prefix}-`) ? kept : given.nextRef;
    node.setAttribute(given.attribute, ref);
  }
  return {
    visible: node.getClientRects().length > 0,
    role,
    label: label.slice(0, given.labelLength),
    ours,
    ...(ref === undefined ? {} : { ref }),
  };
};

const candidates = [
  puzzleHolders,
  '[data-sitekey]',
  'iframe',
  'input[type="range"]',
  '[role="slider"]',
  'input[type="checkbox"]',
  '[role="checkbox"]',
  'button',
  '[role="button"]',
  'input[type="submit"]',
  'input[type="button"]',
].join(', ');
const tileElements = 'img, canvas, [role="gridcell"]';

const hostOf = (url: string): string => {
  try {
    return new URL(url).host;
  } catch {
    return '';
  }
};

/** How long one action on a control may take. */
const actionMs = 5_000;
/** Longest drag, either way, in CSS pixels. */
const mostDrag = 1_000;

/** One run's view of the page's controls. */
export type Controls = {
  /** Lists the check's controls in every frame; a control keeps its ref for the run. */
  readonly snapshot: () => Promise<Snapshot>;
  /** The role a ref was handed out with; undefined for one this run never handed out. */
  readonly roleOf: (ref: string) => Role | undefined;
  /** A PNG of the control, as base64; undefined when the ref names nothing of ours. */
  readonly screenshot: (ref: string) => Promise<string | undefined>;
  /** Clicks the control; false when the ref names nothing of ours. */
  readonly click: (ref: string) => Promise<boolean>;
  /** Drags from the control's centre by `dx`, `dy`; false when the ref names nothing of ours or has no box. */
  readonly drag: (ref: string, dx: number, dy: number) => Promise<boolean>;
  /** Whether the element at a point of the page is one of the check's own: what a clicker must ask before each click. */
  readonly mayClickAt: (point: {
    readonly x: number;
    readonly y: number;
  }) => Promise<boolean>;
};

export const controlsOf = (page: Page): Controls => {
  // A prefix the page can't guess, so refs it plants are never ours.
  const prefix = Array.from(crypto.getRandomValues(new Uint8Array(6)), (byte) =>
    String.fromCharCode(97 + (byte % 26))
  ).join('');
  let next = 0;
  const issued = new Map<string, Role>();
  type Frame = ReturnType<Page['frames']>[number];
  type Handle = NonNullable<Awaited<ReturnType<Frame['$']>>>;

  const given = (frame: Frame, role?: Role): ClassifyArguments => ({
    prefix,
    nextRef: `${prefix}-${next}`,
    attribute: refAttribute,
    holders: puzzleHolders,
    checkFrame: isCheckFrame(frame.url()),
    frameHosts: checkFrameHosts.map((host) =>
      [
        'www.google.com',
        'google.com',
        'www.recaptcha.net',
        'recaptcha.net',
      ].includes(host)
        ? `${host} /recaptcha/`
        : `${host} /`
    ),
    submitsCheck: submitsCheck.source,
    neverPress: neverPress.source,
    besidePx,
    labelLength,
    ...(role === undefined ? {} : { role }),
  });

  /** Classifies one element; a new ref it took moves the counter on. */
  const look = async (
    frame: Frame,
    handle: Handle,
    role?: Role
  ): Promise<Classified> => {
    const nextRef = `${prefix}-${next}`;
    const seen = await handle.evaluate(classify, given(frame, role));
    if (seen.ref === nextRef) next += 1;
    return seen;
  };

  /**
   * The element a ref names, checked again in the page: one this run handed
   * out, still the check's own. A page that copies a ref onto another
   * element gets nothing from it.
   */
  const elementOf = async (ref: string): Promise<Handle | undefined> => {
    const role = issued.get(ref);
    if (!refPattern.test(ref) || role === undefined) return undefined;
    for (const frame of page.frames()) {
      let found: Handle[];
      try {
        found = await frame.$$(`[${refAttribute}="${ref}"]`);
      } catch {
        // A frame that went away holds nothing.
        continue;
      }
      for (const handle of found) {
        const seen = await look(
          frame,
          handle,
          role === 'tile' ? 'tile' : undefined
        );
        if (seen.ours && seen.ref === ref) return handle;
      }
    }
    return undefined;
  };

  const snapshot = async (): Promise<Snapshot> => {
    const frames = page.frames();
    const controls: Control[] = [];
    for (const frame of frames) {
      try {
        for (const handle of await frame.$$(candidates)) {
          const seen = await look(frame, handle);
          if (!seen.visible || !seen.ours || seen.ref === undefined) continue;
          controls.push({ ref: seen.ref, role: seen.role, label: seen.label });
          if (seen.role !== 'puzzle') continue;
          for (const [tile, image] of (
            await handle.$$(tileElements)
          ).entries()) {
            const pressed = (await image.evaluateHandle(
              (element: unknown) =>
                (
                  element as {
                    closest(selector: string): unknown;
                  }
                ).closest('button, [role="button"]') ?? element
            )) as Handle;
            const tileSeen = await look(frame, pressed, 'tile');
            if (tileSeen.ours && tileSeen.ref !== undefined)
              controls.push({
                ref: tileSeen.ref,
                role: 'tile',
                label: tileSeen.label,
                tile,
              });
          }
        }
      } catch {
        // A frame that went away or can't be read lists nothing more.
      }
    }
    // A tile's button is listed once, as the tile.
    const tiles = new Set(
      controls.flatMap(({ ref, role }) => (role === 'tile' ? [ref] : []))
    );
    const unique = new Map<string, Control>();
    for (const control of controls)
      if (
        !unique.has(control.ref) &&
        (control.role === 'tile' || !tiles.has(control.ref))
      )
        unique.set(control.ref, control);
    const listed = [...unique.values()]
      .toSorted(
        (first, second) =>
          roleOrder.indexOf(first.role) - roleOrder.indexOf(second.role)
      )
      .slice(0, mostControls);
    for (const { ref, role } of listed) issued.set(ref, role);
    return {
      frames: frames.map((frame) => hostOf(frame.url())),
      controls: listed,
    };
  };

  return {
    snapshot,
    roleOf: (ref) => issued.get(ref),
    screenshot: async (ref) => {
      const element = await elementOf(ref);
      if (element === undefined) return undefined;
      const image = await element.screenshot({
        type: 'png',
        timeout: actionMs,
      });
      return image.toString('base64');
    },
    click: async (ref) => {
      const element = await elementOf(ref);
      if (element === undefined) return false;
      await element.click({ timeout: actionMs });
      return true;
    },
    drag: async (ref, dx, dy) => {
      const element = await elementOf(ref);
      if (element === undefined) return false;
      await element.scrollIntoViewIfNeeded({ timeout: actionMs });
      const box = await element.boundingBox();
      if (box === null) return false;
      const clamp = (value: number) =>
        Math.max(-mostDrag, Math.min(mostDrag, value));
      const x = box.x + box.width / 2;
      const y = box.y + box.height / 2;
      await page.mouse.move(x, y);
      await page.mouse.down();
      try {
        await page.mouse.move(x + clamp(dx), y + clamp(dy), { steps: 12 });
      } finally {
        await page.mouse.up();
      }
      return true;
    },
    mayClickAt: async ({ x, y }) => {
      const frame = page.mainFrame();
      const atPoint = await frame.evaluateHandle(
        ({ x, y }) =>
          (
            globalThis as unknown as {
              document: { elementFromPoint(x: number, y: number): unknown };
            }
          ).document.elementFromPoint(x, y),
        { x, y }
      );
      const element = atPoint.asElement();
      if (element === null) return false;
      // A point inside a check's own frame is the check's.
      const inner = await element.contentFrame();
      if (inner !== null) return isCheckFrame(inner.url());
      return (await look(frame, element as Handle)).ours;
    },
  };
};
