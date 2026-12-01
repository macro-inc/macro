/**
 * The page's controls, for the fallback's model: what a check's widget,
 * buttons, tiles and frames are, each with a ref that stays on its element
 * for the run, and the few things done to one by ref (look, click, drag).
 * Only refs this run handed out are acted on. Reads no page text beyond a
 * short label per control.
 */
import type { Page } from './page.ts';
import { puzzleHolders } from './page.ts';

/** The attribute a control's ref is kept in, on the element itself. */
const refAttribute = 'data-solver-ref';
/** A ref: the run's own prefix, then a number no other control of the run has. */
export const refPattern = /^[a-z]{6}-\d+$/;
/** Longest label kept. */
const labelLength = 40;
/** Most controls one snapshot lists, and most read from one frame before sorting. */
const mostControls = 80;
const mostReadPerFrame = 200;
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

/** The little of the DOM the function below touches, typed here: it runs in the page. */
type ControlElement = {
  getAttribute(name: string): string | null;
  setAttribute(name: string, value: string): void;
  matches(selector: string): boolean;
  closest(selector: string): ControlElement | null;
  querySelectorAll(selector: string): ArrayLike<ControlElement>;
  getClientRects(): { readonly length: number };
  readonly textContent: string | null;
  readonly value?: string;
};
type ControlDocument = {
  querySelectorAll(selector: string): ArrayLike<ControlElement>;
};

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
  /** Lists the controls of every frame; a control keeps its ref for the run. */
  readonly snapshot: () => Promise<Snapshot>;
  /** The role a ref was handed out with; undefined for one this run never handed out. */
  readonly roleOf: (ref: string) => Role | undefined;
  /** A PNG of the control, as base64; undefined when the ref names nothing. */
  readonly screenshot: (ref: string) => Promise<string | undefined>;
  /** Clicks the control; false when the ref names nothing. */
  readonly click: (ref: string) => Promise<boolean>;
  /** Drags from the control's centre by `dx`, `dy`; false when the ref names nothing or has no box. */
  readonly drag: (ref: string, dx: number, dy: number) => Promise<boolean>;
};

export const controlsOf = (page: Page): Controls => {
  // A prefix the page can't guess, so refs it plants are never ours.
  const prefix = Array.from(crypto.getRandomValues(new Uint8Array(6)), (byte) =>
    String.fromCharCode(97 + (byte % 26))
  ).join('');
  let next = 0;
  const issued = new Map<string, Role>();

  const elementOf = async (ref: string) => {
    if (!refPattern.test(ref) || !issued.has(ref)) return undefined;
    for (const frame of page.frames()) {
      try {
        const element = await frame.$(`[${refAttribute}="${ref}"]`);
        if (element !== null) return element;
      } catch {
        // A frame that went away holds nothing.
      }
    }
    return undefined;
  };

  const snapshot = async (): Promise<Snapshot> => {
    const frames = page.frames();
    const controls: Control[] = [];
    for (const frame of frames) {
      try {
        const read = await frame.evaluate(
          ({ prefix, start, attribute, holders, labelLength, most }) => {
            const { document } = globalThis as unknown as {
              document: ControlDocument;
            };
            const tiles = 'img, canvas, [role="gridcell"]';
            const selector = [
              holders,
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
            const short = (text: string | null | undefined): string =>
              (text ?? '').replace(/\s+/g, ' ').trim().slice(0, labelLength);
            const label = (element: ControlElement): string =>
              short(
                element.getAttribute('aria-label') ??
                  element.getAttribute('alt') ??
                  element.getAttribute('title') ??
                  (element.matches('input') ? element.value : undefined) ??
                  element.textContent
              );
            let next = start;
            const refOf = (element: ControlElement): string => {
              const kept = element.getAttribute(attribute);
              if (kept?.startsWith(`${prefix}-`)) return kept;
              const made = `${prefix}-${next}`;
              next += 1;
              element.setAttribute(attribute, made);
              return made;
            };
            const listed: Control[] = [];
            for (const element of Array.from(
              document.querySelectorAll(selector)
            )) {
              if (element.getClientRects().length === 0) continue;
              const role: Role = element.matches('[data-sitekey]')
                ? 'widget'
                : element.matches(holders)
                  ? 'puzzle'
                  : element.matches('iframe')
                    ? 'frame'
                    : element.matches('input[type="range"], [role="slider"]')
                      ? 'slider'
                      : element.matches(
                            'input[type="checkbox"], [role="checkbox"]'
                          )
                        ? 'checkbox'
                        : 'button';
              listed.push({ ref: refOf(element), role, label: label(element) });
              if (role === 'puzzle')
                for (const [tile, image] of Array.from(
                  element.querySelectorAll(tiles)
                ).entries())
                  listed.push({
                    ref: refOf(
                      image.closest('button, [role="button"]') ?? image
                    ),
                    role: 'tile',
                    label: label(image),
                    tile,
                  });
              if (listed.length >= most) break;
            }
            // A tile's button is listed once, as the tile.
            const tileRefs = new Set(
              listed.flatMap((control) =>
                control.role === 'tile' ? [control.ref] : []
              )
            );
            return {
              next,
              controls: listed.filter(
                (control) =>
                  control.role === 'tile' || !tileRefs.has(control.ref)
              ),
            };
          },
          {
            prefix,
            start: next,
            attribute: refAttribute,
            holders: puzzleHolders,
            labelLength,
            most: mostReadPerFrame,
          }
        );
        next = read.next;
        controls.push(...read.controls);
      } catch {
        // A frame that went away or can't be read lists nothing.
      }
    }
    const listed = controls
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
  };
};
