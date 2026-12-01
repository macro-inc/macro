/**
 * The page's controls, for the fallback's model: the check's widget,
 * frames, tiles and sliders, and the button that submits it, each with a
 * ref that stays on its element for the run, and the few things done to
 * one by ref (look, click, drag). Nothing else on the page is ever handed
 * out or pressed: only what is inside the check's own frames, widget or
 * puzzle, or a Verify-type button in the widget's form or right beside it
 * (never Continue, Confirm, Submit or Next, the page's own action),
 * never one any of whose labels reads like buying, paying or deleting. That
 * is decided in the page when a ref is handed out, and again at the very
 * point a click or drag lands, just before it does. Reads no page text
 * beyond a short label per control.
 */
import { checkFrames, isCheckFrame } from './detect.ts';
import type { Page } from './page.ts';
import { puzzleHolders, tileElements } from './page.ts';

/** The attribute a control's ref is kept in, on the element itself. */
const refAttribute = 'data-solver-ref';
/** A ref: the run's own prefix, then a number no other control of the run has. */
export const refPattern = /^[a-z]{6}-\d+$/;
/** Longest label kept. */
const labelLength = 40;
/** Most controls one snapshot lists. */
const mostControls = 80;
/** Most candidates read from one frame. */
const mostPerFrame = 300;
/** How far from a widget outside any form, in CSS pixels, a button still counts as beside it. */
const besidePx = 150;

/**
 * Whole labels of a button that only answers the check, by language. Never
 * Continue, Confirm, Submit or Next: those are the page's own action, which
 * the calling agent presses knowing what its owner wants.
 */
const verifyLabels: Readonly<Record<string, readonly string[]>> = {
  en: [
    'verify',
    'verify me',
    'verify you are human',
    "i'm not a robot",
    'im not a robot',
    'i am not a robot',
    "i'm human",
    'i am human',
    'check',
  ],
  de: [
    'verifizieren',
    'überprüfen',
    'ich bin kein roboter',
    'ich bin ein mensch',
  ],
  es: ['verificar', 'no soy un robot', 'soy humano'],
  fr: ['vérifier', 'je ne suis pas un robot', 'je suis humain'],
  it: ['verifica', 'non sono un robot', 'sono umano'],
  pt: ['verificar', 'não sou um robô', 'sou humano'],
};
const escaped = (text: string): string =>
  text.replace(/[.*+?^${}()|[\]\\]/g, '\\$&');
/** A whole label that only answers the check, with trailing punctuation allowed. */
const verifiesCheck = new RegExp(
  `^(${Object.values(verifyLabels).flat().map(escaped).join('|')})[\\s.!?…→]*$`,
  'u'
);
/** Words that make a pressable control never ours, wherever it is: deciding these is a person's. */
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
  /** Refs this run has given out: any other value with the prefix was planted, and is replaced. */
  readonly assigned: readonly string[];
  /** The ref to give an element of ours that has none of this run's yet. */
  readonly nextRef: string;
  readonly attribute: string;
  readonly holders: string;
  readonly tiles: string;
  /** Whether the element's frame is a check's own. */
  readonly checkFrame: boolean;
  readonly checkFrames: readonly {
    readonly host: string;
    readonly path: string;
  }[];
  readonly verifiesCheck: string;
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
  /** Inside the check, or the button that submits it: the only kind handed out or pressed. */
  readonly ours: boolean;
  /** Its ref, set only when it is ours. */
  readonly ref?: string;
};

/**
 * Runs in the page, on one element (or, for a point that was hit, the
 * control it belongs to): its role, its short label, and whether it is one
 * of the check's own controls. Self-contained, as a page function must be.
 */
const classify = (element: unknown, given: ClassifyArguments): Classified => {
  type Rect = {
    readonly left: number;
    readonly right: number;
    readonly top: number;
    readonly bottom: number;
    readonly width: number;
    readonly height: number;
  };
  type Node = {
    readonly tagName: string;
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
  const { document } = globalThis as unknown as {
    document: {
      querySelectorAll(selector: string): ArrayLike<Node>;
      getElementById(id: string): Node | null;
    };
  };
  const pressables =
    'button, [role="button"], [role="checkbox"], [role="slider"], a[href], input, select, label, summary, [onclick]';
  const hit = element as Node;
  // A point that was hit belongs to the control around it.
  const node =
    given.role === undefined
      ? (hit.closest(
          `${pressables}, [data-sitekey], iframe, ${given.holders}`
        ) ?? hit)
      : hit;
  const short = (text: string | null | undefined): string =>
    (text ?? '').replace(/\s+/g, ' ').trim();
  /** Every label a control shows or announces, the accessible name first. */
  const labelsOf = (control: Node): string[] =>
    [
      control.getAttribute('aria-label'),
      ...(control.getAttribute('aria-labelledby') ?? '')
        .split(/\s+/)
        .filter((id) => id !== '')
        .map((id) => document.getElementById(id)?.textContent ?? ''),
      control.getAttribute('alt'),
      control.getAttribute('title'),
      control.matches('input') ? (control.value ?? null) : null,
      control.textContent,
    ]
      .map(short)
      .filter((text) => text !== '');
  const labels = labelsOf(node);

  const visibleBox = (control: Node): boolean => {
    const box = control.getBoundingClientRect();
    return (
      control.getClientRects().length > 0 && box.width > 0 && box.height > 0
    );
  };
  const checkFrameElement = (frame: Node): boolean => {
    if (!frame.matches('iframe')) return false;
    try {
      const url = new URL(frame.src ?? '');
      return given.checkFrames.some(
        ({ host, path }) => url.host === host && url.pathname.startsWith(path)
      );
    } catch {
      return false;
    }
  };
  const pageFields =
    'input:not([type="hidden"]):not([type="range"]):not([type="checkbox"]), select, textarea:not([name$="-response"])';
  // A widget element that isn't the page's own form or button.
  const widgetElement = (widget: Node): boolean =>
    !['FORM', 'BUTTON', 'BODY', 'MAIN', 'HTML'].includes(widget.tagName) &&
    widget.querySelectorAll(pageFields).length === 0;
  // A captcha-named element that holds a puzzle and nothing of the page's own.
  const puzzleElement = (holder: Node): boolean => {
    if (!holder.matches(given.holders)) return false;
    if (holder.querySelectorAll(`form, a[href], ${pageFields}`).length > 0)
      return false;
    const tiles = holder.querySelectorAll(given.tiles).length;
    const sliders = holder.querySelectorAll(
      'input[type="range"], [role="slider"]'
    ).length;
    return tiles === 9 || tiles === 16 || sliders > 0;
  };
  const puzzleAround = (control: Node): Node | undefined => {
    let holder = control.closest(given.holders);
    while (holder !== null) {
      if (puzzleElement(holder)) return holder;
      holder = holder.parentElement?.closest(given.holders) ?? null;
    }
    return undefined;
  };
  const holder = puzzleAround(node);
  const widgets = Array.from(
    document.querySelectorAll('[data-sitekey]')
  ).filter(widgetElement);
  // The anchor of a check: its widget, or its frame (never reCAPTCHA's challenge popup).
  const anchors = [
    ...widgets,
    ...Array.from(document.querySelectorAll('iframe')).filter(
      (frame) =>
        checkFrameElement(frame) && !(frame.src ?? '').includes('/bframe')
    ),
  ].filter(visibleBox);

  const role: Role =
    given.role ??
    (node.matches('[data-sitekey]')
      ? 'widget'
      : node.matches(given.holders) && puzzleElement(node)
        ? 'puzzle'
        : node.matches('iframe')
          ? 'frame'
          : node.matches('input[type="range"], [role="slider"]')
            ? 'slider'
            : node.matches('input[type="checkbox"], [role="checkbox"]')
              ? 'checkbox'
              : holder !== undefined &&
                  (node.matches(given.tiles) ||
                    node.querySelectorAll(given.tiles).length === 1)
                ? 'tile'
                : 'button');

  const denied = new RegExp(given.neverPress);
  const verifier = new RegExp(given.verifiesCheck, 'u');
  const normal = (text: string): string => text.normalize('NFKC').toLowerCase();
  // A click on a control is a click on every control around it: any of them denied denies it.
  const deniedAround = (): boolean => {
    let around: Node | null = node;
    while (around !== null) {
      if (labelsOf(around).some((text) => denied.test(text.toLowerCase())))
        return true;
      around = around.parentElement?.closest(pressables) ?? null;
    }
    return false;
  };
  const gap = (first: Rect, second: Rect): number =>
    Math.max(
      first.left - second.right,
      second.left - first.right,
      first.top - second.bottom,
      second.top - first.bottom,
      0
    );

  const ours = ((): boolean => {
    const pressed = ['button', 'checkbox', 'slider', 'tile'].includes(role);
    if (pressed && deniedAround()) return false;
    if (given.checkFrame) return true;
    if (role === 'frame') return checkFrameElement(node);
    if (role === 'widget') return widgetElement(node);
    if (role === 'puzzle') return true;
    if (role === 'tile') return holder !== undefined;
    const inWidget = widgets.some((widget) => widget.contains(node));
    if (role === 'slider' || role === 'checkbox')
      return holder !== undefined || inWidget;
    // A button: every label it has must only answer the check.
    if (
      labels.length === 0 ||
      !labels.every((text) => verifier.test(normal(text)))
    )
      return false;
    if (holder !== undefined || inWidget) return true;
    // Form membership is structural: a hidden widget's form still counts.
    const forms = [
      ...widgets,
      ...Array.from(document.querySelectorAll('iframe')).filter(
        checkFrameElement
      ),
    ].flatMap((anchor) => {
      const form = anchor.closest('form');
      return form === null ? [] : [form];
    });
    if (forms.length > 0) return forms.some((form) => form.contains(node));
    const box = node.getBoundingClientRect();
    return anchors.some(
      (anchor) => gap(anchor.getBoundingClientRect(), box) <= given.besidePx
    );
  })();

  let ref: string | undefined;
  if (ours) {
    const kept = node.getAttribute(given.attribute);
    ref = kept !== null && given.assigned.includes(kept) ? kept : given.nextRef;
    node.setAttribute(given.attribute, ref);
  }
  return {
    visible: node.getClientRects().length > 0,
    role,
    label: (labels[0] ?? '').slice(0, given.labelLength),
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
/** Roles a drag may start on. */
const draggable: ReadonlySet<Role> = new Set([
  'slider',
  'tile',
  'puzzle',
  'frame',
]);

/** A point in the page's viewport, in CSS pixels of its main frame. */
export type Point = { readonly x: number; readonly y: number };

/** One run's view of the page's controls. */
export type Controls = {
  /** Lists the check's controls in every frame; a control keeps its ref for the run. */
  readonly snapshot: () => Promise<Snapshot>;
  /** The role a ref was handed out with; undefined for one this run never handed out. */
  readonly roleOf: (ref: string) => Role | undefined;
  /** A PNG of the control, as base64; undefined when the ref names nothing of ours. */
  readonly screenshot: (ref: string) => Promise<string | undefined>;
  /** Clicks the control; false when the ref names nothing of ours, or something else would take the click. */
  readonly click: (ref: string) => Promise<boolean>;
  /** Drags a slider, tile, puzzle or check frame from its centre by `dx`, `dy`; false otherwise. */
  readonly drag: (ref: string, dx: number, dy: number) => Promise<boolean>;
  /** Clicks a point only if what is there is one of the check's own controls: a clicker's only way to click. */
  readonly clickAt: (point: Point) => Promise<boolean>;
  /**
   * Whether the widget's form, or the space right beside a widget with no
   * form, has a button of the page's own (Continue, Submit and the like)
   * that the calling agent presses, never the fallback.
   */
  readonly pageButtonWaits: () => Promise<boolean>;
};

export const controlsOf = (page: Page): Controls => {
  // A prefix the page can't guess before it sees one.
  const prefix = Array.from(crypto.getRandomValues(new Uint8Array(6)), (byte) =>
    String.fromCharCode(97 + (byte % 26))
  ).join('');
  let next = 0;
  const assigned = new Set<string>();
  const issued = new Map<string, Role>();
  type Frame = ReturnType<Page['frames']>[number];
  type Handle = NonNullable<Awaited<ReturnType<Frame['$']>>>;

  /** Classifies one element; a ref it newly took is kept as this run's. */
  const look = async (
    frame: Frame,
    handle: Handle,
    role?: Role
  ): Promise<Classified> => {
    const nextRef = `${prefix}-${next}`;
    const seen = await handle.evaluate(classify, {
      prefix,
      assigned: [...assigned],
      nextRef,
      attribute: refAttribute,
      holders: puzzleHolders,
      tiles: tileElements,
      checkFrame: isCheckFrame(frame.url()),
      checkFrames,
      verifiesCheck: verifiesCheck.source,
      neverPress: neverPress.source,
      besidePx,
      labelLength,
      ...(role === undefined ? {} : { role }),
    });
    if (seen.ref === nextRef) {
      next += 1;
      assigned.add(nextRef);
    }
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

  /**
   * Whether what is at `point` now is one of the check's own controls and,
   * when `expected` is given, that control or inside it. A point on a
   * check's own frame is the check's.
   */
  const ownsPoint = async (
    { x, y }: Point,
    expected?: Handle
  ): Promise<boolean> => {
    const frame = page.mainFrame();
    const atPoint = await frame.evaluateHandle(
      (point) =>
        (
          globalThis as unknown as {
            document: { elementFromPoint(x: number, y: number): unknown };
          }
        ).document.elementFromPoint(point.x, point.y),
      { x, y }
    );
    const hit = atPoint.asElement();
    if (hit === null) return false;
    const inner = await hit.contentFrame();
    if (inner !== null) return isCheckFrame(inner.url());
    if (!(await look(frame, hit)).ours) return false;
    if (expected === undefined) return true;
    return hit.evaluate(
      (target, around) =>
        (around as { contains(other: unknown): boolean }).contains(target),
      expected
    );
  };

  const centre = async (handle: Handle): Promise<Point | undefined> => {
    const box = await handle.boundingBox();
    return box === null
      ? undefined
      : { x: box.x + box.width / 2, y: box.y + box.height / 2 };
  };

  const snapshot = async (): Promise<Snapshot> => {
    const frames = page.frames();
    const controls: Control[] = [];
    for (const frame of frames) {
      let handles: Handle[];
      try {
        handles = (await frame.$$(candidates)).slice(0, mostPerFrame);
      } catch {
        // A frame that went away lists nothing.
        continue;
      }
      for (const handle of handles) {
        try {
          const seen = await look(frame, handle);
          if (!seen.visible || !seen.ours || seen.ref === undefined) continue;
          controls.push({ ref: seen.ref, role: seen.role, label: seen.label });
          if (seen.role !== 'puzzle') continue;
          for (const [tile, image] of (
            await handle.$$(tileElements)
          ).entries()) {
            const pressed = (
              await image.evaluateHandle(
                (element) =>
                  (element as { closest(selector: string): unknown }).closest(
                    'button, [role="button"]'
                  ) ?? element
              )
            ).asElement();
            if (pressed === null) continue;
            const tileSeen = await look(frame, pressed, 'tile');
            if (tileSeen.ours && tileSeen.ref !== undefined)
              controls.push({
                ref: tileSeen.ref,
                role: 'tile',
                label: tileSeen.label,
                tile,
              });
          }
        } catch {
          // An element that went away lists nothing.
        }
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
      // Scrolled in and ready, without clicking; then the point is checked and clicked at once.
      await element.click({ trial: true, timeout: actionMs });
      const point = await centre(element);
      if (point === undefined || !(await ownsPoint(point, element)))
        return false;
      await page.mouse.click(point.x, point.y);
      return true;
    },
    drag: async (ref, dx, dy) => {
      const role = issued.get(ref);
      if (role === undefined || !draggable.has(role)) return false;
      const element = await elementOf(ref);
      if (element === undefined) return false;
      await element.scrollIntoViewIfNeeded({ timeout: actionMs });
      const start = await centre(element);
      if (start === undefined || !(await ownsPoint(start, element)))
        return false;
      const clamp = (value: number) =>
        Math.max(-mostDrag, Math.min(mostDrag, value));
      await page.mouse.move(start.x, start.y);
      await page.mouse.down();
      try {
        await page.mouse.move(start.x + clamp(dx), start.y + clamp(dy), {
          steps: 12,
        });
      } finally {
        await page.mouse.up();
      }
      return true;
    },
    pageButtonWaits: () =>
      page.mainFrame().evaluate(
        ({ frames, besidePx, verifiesCheck }) => {
          type Rect = {
            readonly left: number;
            readonly right: number;
            readonly top: number;
            readonly bottom: number;
          };
          type Node = {
            closest(selector: string): Node | null;
            querySelectorAll(selector: string): ArrayLike<Node>;
            getBoundingClientRect(): Rect;
            readonly textContent: string | null;
            readonly value?: string;
            readonly src?: string;
            matches(selector: string): boolean;
          };
          const { document } = globalThis as unknown as {
            document: { querySelectorAll(selector: string): ArrayLike<Node> };
          };
          const buttons =
            'button, input[type="submit"], input[type="button"], [role="button"]';
          const verifier = new RegExp(verifiesCheck, 'u');
          const pageButton = (button: Node): boolean => {
            const text = (
              button.matches('input')
                ? (button.value ?? '')
                : (button.textContent ?? '')
            )
              .replace(/\s+/g, ' ')
              .trim()
              .normalize('NFKC')
              .toLowerCase();
            return text !== '' && !verifier.test(text);
          };
          const anchors = [
            ...Array.from(document.querySelectorAll('[data-sitekey]')),
            ...Array.from(document.querySelectorAll('iframe')).filter(
              (frame) => {
                try {
                  const url = new URL(frame.src ?? '');
                  return frames.some(
                    ({ host, path }) =>
                      url.host === host && url.pathname.startsWith(path)
                  );
                } catch {
                  return false;
                }
              }
            ),
          ];
          return anchors.some((anchor) => {
            const form = anchor.closest('form');
            if (form !== null)
              return Array.from(form.querySelectorAll(buttons)).some(
                pageButton
              );
            const box = anchor.getBoundingClientRect();
            return Array.from(document.querySelectorAll(buttons)).some(
              (button) => {
                const other = button.getBoundingClientRect();
                const gap = Math.max(
                  box.left - other.right,
                  other.left - box.right,
                  box.top - other.bottom,
                  other.top - box.bottom,
                  0
                );
                return gap <= besidePx && pageButton(button);
              }
            );
          });
        },
        { frames: checkFrames, besidePx, verifiesCheck: verifiesCheck.source }
      ),
    clickAt: async (point) => {
      if (!(await ownsPoint(point))) return false;
      await page.mouse.click(point.x, point.y);
      return true;
    },
  };
};
