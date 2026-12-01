/**
 * The page's controls, for the fallback's model: what a check's widget,
 * buttons, tiles and frames are, each with a ref that stays on its element,
 * and the few things done to one by ref (look, click, drag). Reads no page
 * text beyond a short label per control.
 */
import type { Page } from './page.ts';
import { puzzleHolders } from './page.ts';

/** The attribute a control's ref is kept in, on the element itself. */
const refAttribute = 'data-solver-ref';
/** A ref: the frame's index, then the control's number in it. */
const refPattern = /^f\d+-\d+$/;
/** Longest label kept. */
const labelLength = 40;
/** Most controls one snapshot lists. */
const mostControls = 80;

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
  /** Each frame's host, the page's own first; an index is a ref's `f<index>`. */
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

/** Lists the controls of every frame, giving each a ref it keeps across snapshots. */
export const snapshot = async (page: Page): Promise<Snapshot> => {
  const frames = page.frames();
  const controls: Control[] = [];
  for (const [index, frame] of frames.entries()) {
    if (controls.length >= mostControls) break;
    let found: Control[];
    try {
      found = await frame.evaluate(
        ({ index, attribute, holders, labelLength, most }) => {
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
          let next = document.querySelectorAll(`[${attribute}]`).length;
          const refOf = (element: ControlElement): string => {
            const kept = element.getAttribute(attribute);
            if (kept !== null) return kept;
            const made = `f${index}-${next}`;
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
                  ref: refOf(image.closest('button, [role="button"]') ?? image),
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
          return listed.filter(
            (control) => control.role === 'tile' || !tileRefs.has(control.ref)
          );
        },
        {
          index,
          attribute: refAttribute,
          holders: puzzleHolders,
          labelLength,
          most: mostControls - controls.length,
        }
      );
    } catch {
      // A frame that went away or can't be read lists nothing.
      found = [];
    }
    controls.push(...found);
  }
  return { frames: frames.map((frame) => hostOf(frame.url())), controls };
};

/** The element a ref names, in whichever frame holds it; undefined when it is gone. */
const elementOf = async (page: Page, ref: string) => {
  if (!refPattern.test(ref)) return undefined;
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

/** How long one action on a control may take. */
const actionMs = 5_000;

/** A PNG of the control, as base64; undefined when the ref names nothing. */
export const screenshotOf = async (
  page: Page,
  ref: string
): Promise<string | undefined> => {
  const element = await elementOf(page, ref);
  if (element === undefined) return undefined;
  const image = await element.screenshot({ type: 'png', timeout: actionMs });
  return image.toString('base64');
};

/** Clicks the control; false when the ref names nothing. */
export const clickOn = async (page: Page, ref: string): Promise<boolean> => {
  const element = await elementOf(page, ref);
  if (element === undefined) return false;
  await element.click({ timeout: actionMs });
  return true;
};

/** Longest drag, either way, in CSS pixels. */
const mostDrag = 1_000;

/** Drags from the control's centre by `dx`, `dy`; false when the ref names nothing or has no box. */
export const dragFrom = async (
  page: Page,
  ref: string,
  dx: number,
  dy: number
): Promise<boolean> => {
  const element = await elementOf(page, ref);
  const box = await element?.boundingBox();
  if (box === undefined || box === null) return false;
  const clamp = (value: number) =>
    Math.max(-mostDrag, Math.min(mostDrag, value));
  const x = box.x + box.width / 2;
  const y = box.y + box.height / 2;
  await page.mouse.move(x, y);
  await page.mouse.down();
  await page.mouse.move(x + clamp(dx), y + clamp(dy), { steps: 12 });
  await page.mouse.up();
  return true;
};
