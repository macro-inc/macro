import { expect, type Page, test } from '@playwright/test';

/**
 * PowerPoint's shortcuts (`core/shortcuts.ts`), twice: on a desktop, where
 * the app's hotkey root runs them, and on a touch tablet with a keyboard,
 * where the root is off and the editor dispatches the same table itself.
 */

declare global {
  interface Window {
    holdNextLayout: () => Promise<void>;
  }
}

const KITCHEN_SINK = 'generated/kitchen-sink-financial.pptx';

async function open(page: Page) {
  await page.goto(`/?deck=${encodeURIComponent(KITCHEN_SINK)}&autosave=0`);
  await expect(page.getByTestId('pptx-editor')).toBeVisible();
  await expect(page.getByTestId('pptx-thumbnail').first()).toBeVisible();
}

function outline(page: Page) {
  return page.evaluate(async () => {
    const engine = window.pptxFixture.engine();
    if (!engine) throw new Error('No presentation is open.');
    return engine.outline();
  });
}

/** Slide 1's title (shape 2): where it is, its size, and its turn. */
async function title(page: Page) {
  const deck = await outline(page);
  const shape = deck.slides[0].shapes.find((s) => s.id === 2);
  if (!shape) throw new Error('Slide 1 has no title.');
  return shape;
}

async function titleText(page: Page) {
  return page.evaluate(async () => {
    const layout = await window.pptxFixture.engine()?.textLayout(0, 2);
    return {
      text: layout?.paragraphs.join('\n'),
      bold: layout?.styles[0]?.runs[0]?.bold,
      size: layout?.styles[0]?.runs[0]?.size,
    };
  });
}

async function titlePoint(page: Page) {
  const box = await page.getByTestId('pptx-stage').boundingBox();
  if (!box) throw new Error('The stage is not visible.');
  const deck = await outline(page);
  const scale = box.width / deck.width;
  return { x: box.x + 480 * scale, y: box.y + 226 * scale };
}

async function selectTitle(page: Page) {
  const { x, y } = await titlePoint(page);
  await page.mouse.click(x, y);
  await expect(page.getByTestId('pptx-selection')).toBeVisible();
}

const MODES = [
  { name: 'desktop', coarse: false, use: {} },
  {
    name: 'touch tablet with a keyboard',
    coarse: true,
    use: {
      hasTouch: true,
      isMobile: true,
      viewport: { width: 1366, height: 1024 },
    },
  },
] as const;

for (const mode of MODES) {
  test.describe(mode.name, () => {
    test.use(mode.use);

    test('runs where the app would start its hotkey root, or not', async ({
      page,
    }) => {
      await open(page);
      // The root stays off for a coarse pointer (`useHotKeyRoot`).
      expect(
        await page.evaluate(() => matchMedia('(pointer: coarse)').matches)
      ).toBe(mode.coarse);
    });

    test('rotates, resizes, and nudges the selected shape', async ({
      page,
    }) => {
      await open(page);
      await selectTitle(page);
      const before = await title(page);

      await page.keyboard.press('Alt+ArrowRight');
      await expect.poll(async () => (await title(page)).rotation).toBe(15);
      await page.keyboard.press('Alt+ArrowLeft');
      await expect.poll(async () => (await title(page)).rotation).toBe(0);
      await page.keyboard.press('Alt+ArrowLeft');
      await expect.poll(async () => (await title(page)).rotation).toBe(345);

      await page.keyboard.press('Shift+ArrowRight');
      await expect.poll(async () => (await title(page)).w).toBe(before.w + 1);
      await page.keyboard.press('Shift+ArrowDown');
      await expect.poll(async () => (await title(page)).h).toBe(before.h - 1);

      await page.keyboard.press('ControlOrMeta+Shift+ArrowRight');
      await expect.poll(async () => (await title(page)).x).toBe(before.x + 10);
      await page.keyboard.press('ControlOrMeta+ArrowLeft');
      await expect.poll(async () => (await title(page)).x).toBe(before.x + 9.5);
      // The plain arrow still nudges a whole point.
      await page.keyboard.press('ArrowDown');
      await expect.poll(async () => (await title(page)).y).toBe(before.y + 1);
    });

    test('moves and duplicates slides with nothing selected', async ({
      page,
    }) => {
      await open(page);
      const order = (await outline(page)).slides.map((s) => s.id);
      await page.getByTestId('pptx-thumbnail').nth(1).click();
      await page.keyboard.press('ControlOrMeta+ArrowUp');
      await expect
        .poll(async () => (await outline(page)).slides.map((s) => s.id))
        .toEqual([order[1], order[0], ...order.slice(2)]);
      await page.keyboard.press('ControlOrMeta+Shift+ArrowDown');
      await expect
        .poll(async () => (await outline(page)).slides.at(-1)?.id)
        .toBe(order[1]);
      await page.keyboard.press('ControlOrMeta+Shift+D');
      await expect
        .poll(async () => (await outline(page)).slides.length)
        .toBe(order.length + 1);
    });

    test('formats the text being typed', async ({ page }) => {
      await open(page);
      await selectTitle(page);
      await page.keyboard.press('Enter');
      await expect(page.getByTestId('pptx-text-input')).toBeFocused();
      const before = await titleText(page);
      await page.keyboard.press('ControlOrMeta+a');

      await page.keyboard.press('ControlOrMeta+b');
      await expect
        .poll(async () => (await titleText(page)).bold)
        .toBe(!before.bold);
      // Ctrl+Space clears character formatting (Control+Space on a Mac too).
      await page.keyboard.press('Control+Space');
      await expect.poll(async () => (await titleText(page)).bold).toBe(false);

      await page.keyboard.press('ControlOrMeta+]');
      await expect
        .poll(async () => (await titleText(page)).size)
        .toBe((before.size ?? 18) + 1);

      // Shift+F3 cycles the case and keeps the text selected to cycle again.
      await page.keyboard.press('Shift+F3');
      await expect
        .poll(async () => (await titleText(page)).text)
        .toBe(before.text?.toLowerCase());
      await page.keyboard.press('Shift+F3');
      await expect
        .poll(async () => (await titleText(page)).text)
        .toBe(before.text?.toUpperCase());
      // Only the letters changed: the run keeps the size set above.
      expect((await titleText(page)).size).toBe((before.size ?? 18) + 1);
    });

    test('moves the caret to the end of the text with Ctrl+End', async ({
      page,
    }) => {
      await open(page);
      await selectTitle(page);
      await page.keyboard.press('Enter');
      await expect(page.getByTestId('pptx-text-input')).toBeFocused();
      await page.keyboard.press('Control+Home');
      await page.keyboard.type('A');
      await expect.poll(async () => (await titleText(page)).text).toMatch(/^A/);
      await page.keyboard.press('Control+End');
      await page.keyboard.type('Z');
      await expect
        .poll(async () => (await titleText(page)).text)
        .toMatch(/^A.*Z$/s);
    });

    test('Ctrl+End right after typing goes past what was just typed', async ({
      page,
    }) => {
      await open(page);
      await selectTitle(page);
      await page.keyboard.press('Enter');
      await expect(page.getByTestId('pptx-text-input')).toBeFocused();
      const before = (await titleText(page)).text ?? '';
      // No wait between the keys: Ctrl+End must see the typed text.
      await page.keyboard.press('Control+Home');
      await page.keyboard.type('AB');
      await page.keyboard.press('Control+End');
      await page.keyboard.type('Z');
      await expect
        .poll(async () => (await titleText(page)).text)
        .toBe(`AB${before}Z`);
    });

    test('a pointer selection wins over an older pending caret move', async ({
      page,
    }) => {
      await open(page);
      await selectTitle(page);
      await page.keyboard.press('Enter');
      await expect(page.getByTestId('pptx-text-input')).toBeFocused();
      const point = await titlePoint(page);
      const before = (await titleText(page)).text ?? '';

      const layoutRequested = Promise.withResolvers<void>();
      const releaseLayout = Promise.withResolvers<void>();
      await page.exposeFunction('holdNextLayout', () => {
        layoutRequested.resolve();
        return releaseLayout.promise;
      });
      await page.evaluate(() => {
        const engine = window.pptxFixture.engine();
        if (!engine) throw new Error('No presentation is open.');
        const real = engine.textLayout.bind(engine);
        engine.textLayout = async (...args) => {
          engine.textLayout = real;
          await window.holdNextLayout();
          return real(...args);
        };
      });

      await page.keyboard.press('ControlOrMeta+a');
      await page.keyboard.insertText(`A${before.slice(1)}`);
      await layoutRequested.promise;
      await page.keyboard.press('Control+Home');
      await page.mouse.click(point.x, point.y);
      releaseLayout.resolve();

      await page.keyboard.insertText('Z');
      // The click is inside the title, so Z belongs between its characters.
      await expect
        .poll(async () => (await titleText(page)).text)
        .toMatch(/^A.+Z.+$/);
    });

    test('Ctrl+Enter goes on to the next placeholder', async ({ page }) => {
      await open(page);
      const slide = (await outline(page)).slides[0];
      const at = slide.shapes.findIndex((s) => s.id === 2);
      const next = slide.shapes
        .slice(at + 1)
        .find((s) => s.placeholder !== undefined && s.textEditable);
      if (!next) throw new Error('Slide 1 has no placeholder after its title.');
      await selectTitle(page);
      await page.keyboard.press('Enter');
      await expect(page.getByTestId('pptx-text-input')).toBeFocused();
      await page.keyboard.press('ControlOrMeta+Enter');
      await page.keyboard.press('ControlOrMeta+Home');
      await page.keyboard.type('Q');
      await expect
        .poll(() =>
          page.evaluate(
            async (id) =>
              (await window.pptxFixture.engine()?.textLayout(0, id))
                ?.paragraphs[0],
            next.id
          )
        )
        .toMatch(/^Q/);
    });
  });
}
