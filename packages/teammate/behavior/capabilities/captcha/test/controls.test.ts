/**
 * What the fallback's controls hand out and press, on a real Chromium,
 * one page at a time: each page is a trick a hostile or careless page
 * might play, and what the page recorded shows what was pressed. Runs when
 * `chromium` is on PATH.
 */
import { afterAll, beforeAll, expect, test } from 'bun:test';
import { mkdtemp, rm } from 'node:fs/promises';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { chromium, type Running } from '@macro-inc/muppet/utilities/browser';
import { controlsOf } from '../controls.ts';
import { type Page, withCurrentPage } from '../page.ts';

const available = Bun.which('chromium') !== null;
const port = 9443;
const endpoint = `http://127.0.0.1:${port}`;
const siteKey = '6LeIxAcTAAAAAJcZVRqyHh71UMIEGNQ_MXjiZKhI';
const checkFrame =
  'https://challenges.cloudflare.com/cdn-cgi/challenge-platform/turnstile/0x4AAAAAAAexampleKey/frame';

let profile = '';
let running: Running | undefined;

beforeAll(async () => {
  if (!available) return;
  profile = await mkdtemp(join(tmpdir(), 'captcha-controls-'));
  running = await chromium({ profile, port });
});

afterAll(async () => {
  await running?.stop();
  if (profile !== '') await rm(profile, { recursive: true, force: true });
});

/** Opens `body` as the page, any check frame answered locally, and runs `use` on it. */
const onPage = <Value>(
  body: string,
  use: (page: Page) => Promise<Value>
): Promise<Value> =>
  withCurrentPage(endpoint, async (page) => {
    await page.route(
      (url) => url.host === 'challenges.cloudflare.com',
      (route) =>
        route.fulfill({
          contentType: 'text/html',
          body: '<!doctype html><input type="checkbox">',
        })
    );
    await page.setContent(
      `<!doctype html><html><body style="margin:0">${body}<script>window.pressed = [];</script></body></html>`
    );
    return use(page);
  });

/** What the page recorded as pressed. */
const pressedOn = (page: Page): Promise<string[]> =>
  page.evaluate(() => (globalThis as unknown as { pressed: string[] }).pressed);

/** A click handler that records `name`. */
const records = (name: string) => `onclick="window.pressed.push('${name}')"`;

const handedOut = async (page: Page) =>
  (await controlsOf(page).snapshot()).controls.map(({ role, label }) => [
    role,
    label,
  ]);

test.skipIf(!available)(
  'a Verify span inside a Continue button is the Continue button: never handed out',
  () =>
    onPage(
      `<form>
        <div data-sitekey="${siteKey}" class="g-recaptcha"></div>
        <button type="button" ${records('continue')}>Continue <span role="button">Verify</span></button>
      </form>`,
      async (page) => {
        expect(await handedOut(page)).toEqual([['widget', '']]);
      }
    )
);

test.skipIf(!available)(
  'a Verify inside a shadow host labelled "Pay now" is refused; the same Verify in a plain host is handed out',
  () =>
    onPage(
      `<div data-sitekey="${siteKey}" class="g-recaptcha" style="width:300px;height:65px"></div>
      <span id="paying" aria-label="Pay now"></span>
      <span id="plain"></span>
      <script>
        for (const id of ['paying', 'plain'])
          document.getElementById(id).attachShadow({ mode: 'open' }).innerHTML = '<button type="button">Verify</button>';
      </script>`,
      async (page) => {
        expect(await handedOut(page)).toEqual([
          ['widget', ''],
          ['button', 'Verify'],
        ]);
      }
    )
);

/** Nine picture tiles, and whatever else the puzzle holds. */
const puzzle = (extra: string) =>
  `<div id="site-captcha">${Array.from(
    { length: 9 },
    () =>
      '<button type="button"><img alt="" width="40" height="40" src="data:image/gif;base64,R0lGODlhAQABAAAAACw="></button>'
  ).join('')}${extra}</div>`;

test.skipIf(!available)(
  'a puzzle tile with words of its own makes it no puzzle: nothing handed out',
  () =>
    onPage(
      puzzle(
        '<button type="button"><img alt="" width="40" height="40" src="data:image/gif;base64,R0lGODlhAQABAAAAACw=">Skip</button>'
      ),
      async (page) => {
        expect(await handedOut(page)).toEqual([]);
      }
    )
);

test.skipIf(!available)(
  'a puzzle holding a Continue button is no puzzle: nothing handed out',
  () =>
    onPage(puzzle('<button type="button">Continue</button>'), async (page) => {
      expect(await handedOut(page)).toEqual([]);
    })
);

test.skipIf(!available)(
  "the widget's own box is never pressed: clickAt on it is refused, and its handler doesn't run",
  () =>
    onPage(
      `<div data-sitekey="${siteKey}" class="g-recaptcha" style="width:300px;height:80px" ${records('widget')}></div>`,
      async (page) => {
        const controls = controlsOf(page);
        await controls.snapshot();
        expect(await controls.clickAt({ x: 150, y: 40 })).toBe('refused');
        expect(await pressedOn(page)).toEqual([]);
      }
    )
);

test.skipIf(!available)(
  "a srcdoc frame that names a check's address, and a frame whose src reads as one, are not the check's",
  () =>
    onPage(
      `<iframe id="srcdoc" src="${checkFrame}" srcdoc="<button>Verify</button>" style="width:300px;height:80px;border:0;display:block"></iframe>
      <iframe id="rewritten" src="about:blank" style="width:300px;height:80px;border:0;display:block"></iframe>
      <script>
        Object.defineProperty(document.getElementById('rewritten'), 'src', { get: () => '${checkFrame}' });
      </script>`,
      async (page) => {
        const controls = controlsOf(page);
        await controls.snapshot();
        expect(await controls.clickAt({ x: 150, y: 40 })).toBe('refused');
        expect(await controls.clickAt({ x: 150, y: 120 })).toBe('refused');
      }
    )
);

test.skipIf(!available)(
  "a drag whose end lands on something that isn't the check's goes back and lets go where it began",
  () =>
    onPage(
      `<div id="slider-captcha" style="width:400px;height:60px;position:relative">
        <input type="range" style="width:400px">
      </div>
      <div id="cover" style="position:absolute;left:300px;top:0;width:100px;height:60px"
        onmouseup="window.pressed.push('cover')"></div>`,
      async (page) => {
        const controls = controlsOf(page);
        const { controls: listed } = await controls.snapshot();
        const slider = listed.find(({ role }) => role === 'slider');
        expect(await controls.drag(slider?.ref ?? 'absent-0', 150, 0)).toBe(
          'refused'
        );
        expect(await pressedOn(page)).toEqual([]);
      }
    )
);

test.skipIf(!available)(
  'on a scrolled page the point judged is the point pressed: by ref, by clickAt, and a check frame scrolled away is no cover for a Buy button',
  () =>
    onPage(
      `<iframe src="${checkFrame}" style="position:absolute;left:0;top:0;width:300px;height:80px;border:0"></iframe>
      <div style="height:400px"></div>
      <button type="button" ${records('buy')} style="position:absolute;left:0;top:400px;width:300px;height:80px">Buy now</button>
      <form style="position:absolute;left:0;top:600px">
        <div data-sitekey="${siteKey}" class="g-recaptcha" style="width:300px;height:65px"></div>
        <button id="verify" type="button" ${records('verify')} style="width:200px;height:40px">Verify</button>
      </form>
      <div style="height:2000px"></div>`,
      async (page) => {
        await page.evaluate(() =>
          (
            globalThis as unknown as { scrollTo(x: number, y: number): void }
          ).scrollTo(0, 400)
        );
        const controls = controlsOf(page);
        // The frame sits at the document's top, Buy now where the viewport's top now is.
        expect(await controls.clickAt({ x: 150, y: 40 })).toBe('refused');
        const { controls: listed } = await controls.snapshot();
        const verify = listed.find(({ label }) => label === 'Verify');
        expect(await controls.click(verify?.ref ?? 'absent-0')).toBe('done');
        const box = await page.locator('#verify').boundingBox();
        expect(
          await controls.clickAt({
            x: (box?.x ?? 0) + 10,
            y: (box?.y ?? 0) + 10,
          })
        ).toBe('done');
        expect(await pressedOn(page)).toEqual(['verify', 'verify']);
      }
    )
);

test.skipIf(!available)(
  "a Turnstile container keeping its token in a hidden input is still the widget, and Verify beside it is the check's",
  () =>
    onPage(
      `<form>
        <div class="cf-turnstile" data-sitekey="0x4AAAAAAAexampleKey" style="width:300px;height:65px">
          <input type="hidden" name="cf-turnstile-response">
        </div>
        <button type="button">Verify</button>
      </form>`,
      async (page) => {
        expect(await handedOut(page)).toEqual([
          ['widget', ''],
          ['button', 'Verify'],
        ]);
      }
    )
);

test.skipIf(!available)(
  "only a button that submits the page's form, enabled and visible, is one the page waits on",
  async () => {
    const waits = (button: string) =>
      onPage(
        `<form>
          <div data-sitekey="${siteKey}" class="g-recaptcha"></div>
          ${button}
        </form>`,
        (page) => controlsOf(page).pageButtonWaits()
      );
    expect(await waits('<button type="button">Continue</button>')).toBe(true);
    expect(await waits('<button type="button">Weiter</button>')).toBe(true);
    expect(await waits('<button type="submit">Go</button>')).toBe(true);
    expect(await waits('<button type="button">Back</button>')).toBe(false);
    expect(
      await waits('<button type="button" disabled>Continue</button>')
    ).toBe(false);
    expect(
      await waits(
        '<button type="button" style="display:none">Continue</button>'
      )
    ).toBe(false);
  }
);
