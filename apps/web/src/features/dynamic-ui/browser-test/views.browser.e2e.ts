import { readFileSync } from 'node:fs';
import { mkdir } from 'node:fs/promises';
import { fileURLToPath } from 'node:url';
import { type Browser, expect, type Page, test } from '@playwright/test';

/**
 * Renders a views file the way the agent transcript shows each view, at
 * desktop and phone widths in light and dark, and saves a screenshot of
 * each. `GENUI_VIEWS_FILE` names the file (an array of
 * `{ id, prompt, model, view, status? }`; the sample by default) and
 * `GENUI_SCREENSHOT_DIR` where the screenshots go.
 */
const VIEWS_FILE =
  process.env.GENUI_VIEWS_FILE ??
  fileURLToPath(new URL('../generative-samples.json', import.meta.url));
const SCREENSHOT_DIR = process.env.GENUI_SCREENSHOT_DIR;

type Entry = {
  id: string;
  status?: string;
  /** Names for the workspace items the view refers to, by id. */
  items?: Record<string, { name: string; type?: string }>;
};
const ENTRIES: Entry[] = JSON.parse(readFileSync(VIEWS_FILE, 'utf8'));
const BODY = readFileSync(VIEWS_FILE);

/**
 * What the fake workspace calls each item the views refer to: the file's
 * `items`, then the names item mentions carry, then "Untitled".
 */
const ITEMS = new Map<string, { name: string; type?: string }>();
for (const entry of ENTRIES) {
  for (const [id, item] of Object.entries(entry.items ?? {}))
    ITEMS.set(id, item);
  const text = JSON.stringify(entry);
  for (const match of text.matchAll(
    /m-document-mention>(\{.*?\})<\/m-document-mention/g
  )) {
    try {
      const mention = JSON.parse(JSON.parse(`"${match[1]}"`)) as {
        documentId?: string;
        documentName?: string;
        blockName?: string;
      };
      if (
        mention.documentId &&
        mention.documentName &&
        !ITEMS.has(mention.documentId)
      )
        ITEMS.set(mention.documentId, {
          name: mention.documentName,
          type: mention.blockName,
        });
    } catch {
      // A mention the model wrote badly keeps its default name.
    }
  }
}

function item(id: string) {
  return ITEMS.get(id) ?? { name: 'Untitled' };
}

/**
 * Answers the reads item mentions, cards and lists make for the items a
 * view names (documents, channels, email threads), as a workspace where the
 * viewer can open all of them.
 */
async function fakeWorkspace(page: Page) {
  const ids = (body: string | null, key: string): string[] =>
    (JSON.parse(body ?? '{}')[key] as string[] | undefined) ?? [];
  await page.route('**/documents/preview', (route) =>
    route.fulfill({
      contentType: 'application/json',
      body: JSON.stringify({
        previews: ids(route.request().postData(), 'document_ids').map((id) => ({
          type: 'access',
          document_id: id,
          document_name: item(id).name,
          file_type: 'md',
          sub_type: item(id).type === 'task' ? { type: 'task' } : null,
          owner: 'macro|someone@example.com',
          updated_at: '2026-11-30T15:00:00Z',
        })),
      }),
    })
  );
  await page.route('**/email/threads/*', (route) => {
    const id = new URL(route.request().url()).pathname.split('/').at(-1) ?? '';
    return route.fulfill({
      contentType: 'application/json',
      body: JSON.stringify({
        thread: {
          updated_at: '2026-11-30T15:00:00Z',
          messages: [
            {
              subject: item(id).name,
              is_draft: false,
              from: { email: 'someone@example.com', name: 'Someone' },
            },
          ],
        },
      }),
    });
  });
  await page.route('**/channels/preview', (route) =>
    route.fulfill({
      contentType: 'application/json',
      body: JSON.stringify({
        previews: ids(route.request().postData(), 'channel_ids').map((id) => ({
          type: 'access',
          channel_id: id,
          channel_name: item(id).name === 'Untitled' ? id : item(id).name,
          channel_type: 'public',
        })),
      }),
    })
  );
}

const DEVICES = [
  { name: 'desktop', viewport: { width: 1280, height: 900 }, mobile: false },
  { name: 'phone', viewport: { width: 390, height: 844 }, mobile: true },
] as const;
const THEMES = ['light', 'dark'] as const;

async function open(
  browser: Browser,
  device: (typeof DEVICES)[number],
  query: string
): Promise<Page> {
  const context = await browser.newContext({
    viewport: device.viewport,
    deviceScaleFactor: 2,
    isMobile: device.mobile,
    hasTouch: device.mobile,
    reducedMotion: 'reduce',
  });
  const page = await context.newPage();
  await page.route('**/genui-views.json', (route) =>
    route.fulfill({ body: BODY, contentType: 'application/json' })
  );
  await fakeWorkspace(page);
  await page.goto(`/views.html?${query}`);
  return page;
}

/** Every view has drawn: its charts loaded, nothing busy but a running call. */
async function settled(page: Page) {
  await expect(page.locator('[data-view-id]')).toHaveCount(ENTRIES.length, {
    timeout: 60_000,
  });
  const done = ENTRIES.filter((entry) => entry.status !== 'running');
  for (const entry of done) {
    await expect(
      page.locator(`[data-view-id="${entry.id}"] [aria-busy="true"]`)
    ).toHaveCount(0, { timeout: 30_000 });
  }
  await expect(page.getByText('Failed to render view')).toHaveCount(0);
  await expect(page.getByText('Unable to display')).toHaveCount(0);
}

test.describe('generative UI views', () => {
  // Each test sets its own viewports; one browser project runs them.
  test.skip(({ isMobile }) => isMobile, 'runs once, in the desktop project');

  for (const device of DEVICES) {
    for (const theme of THEMES) {
      test(`draw inside the transcript on ${device.name}, ${theme}`, async ({
        browser,
      }, testInfo) => {
        test.setTimeout(180_000);
        const page = await open(browser, device, `theme=${theme}`);
        await settled(page);

        // Nothing scrolls the page sideways: wide tables scroll in their card.
        const overflow = await page.evaluate(
          () =>
            document.documentElement.scrollWidth -
            document.documentElement.clientWidth
        );
        expect(overflow).toBeLessThanOrEqual(0);
        const cards = await page
          .locator('[data-agent-card]')
          .evaluateAll((elements) =>
            elements.map((element) => element.getBoundingClientRect().right)
          );
        for (const right of cards)
          expect(right).toBeLessThanOrEqual(device.viewport.width);

        const directory =
          SCREENSHOT_DIR ?? testInfo.outputPath('genui-screenshots');
        await mkdir(directory, { recursive: true });
        for (const entry of ENTRIES) {
          // One view on the page at a time: Chromium cannot capture far
          // down a tall page at twice the pixels.
          await page.evaluate((id) => {
            for (const article of document.querySelectorAll<HTMLElement>(
              '[data-view-id]'
            ))
              article.hidden = article.dataset.viewId !== id;
            window.scrollTo(0, 0);
          }, entry.id);
          await page.locator(`[data-view-id="${entry.id}"]`).screenshot({
            path: `${directory}/${entry.id}--${device.name}--${theme}.png`,
            animations: 'disabled',
          });
        }
        await page.context().close();
      });
    }
  }
});

test.describe('generative UI behaviour', () => {
  test.skip(({ isMobile }) => isMobile, 'runs once, in the desktop project');
  test.skip(
    !!process.env.GENUI_VIEWS_FILE,
    'checks the sample views, not a given file'
  );

  test('a picked choice is sent once and the question closes', async ({
    browser,
  }) => {
    test.setTimeout(120_000);
    const page = await open(browser, DEVICES[0], 'theme=light');
    await settled(page);
    const entry = page.locator('[data-view-id="choices-launch-date"]');
    const option = entry.getByRole('button', {
      name: /Thursday, January 21/,
    });
    await option.focus();
    await page.keyboard.press('Enter');
    await expect(entry.locator('[data-sent-reply]')).toHaveText(
      'Plan the launch for Thursday, January 21.'
    );
    await expect(option).toHaveAttribute('aria-pressed', 'true');
    await expect(
      entry.getByRole('button', { name: /January 12/ })
    ).toBeDisabled();
    await expect(entry.getByRole('textbox')).toHaveCount(0);

    const several = page.locator('[data-view-id="choices-board-pack"]');
    await several.getByRole('checkbox', { name: /Hiring plan/ }).click();
    await several.getByRole('checkbox', { name: /Financial summary/ }).click();
    await several.getByRole('button', { name: 'Send' }).click();
    await expect(several.locator('[data-sent-reply]')).toHaveText(
      'Include the financial summary.\nInclude the hiring plan.'
    );
    await expect(
      several.getByRole('checkbox', { name: /Product roadmap/ })
    ).toBeDisabled();
    await page.context().close();
  });

  test('with the flag off a new widget is its summary', async ({ browser }) => {
    test.setTimeout(120_000);
    const page = await open(browser, DEVICES[0], 'theme=light&flag=off');
    await expect(page.locator('[data-view-id]')).toHaveCount(ENTRIES.length, {
      timeout: 60_000,
    });
    await expect(page.locator('[data-generative-widget]')).toHaveCount(0);
    await expect(
      page.locator('[data-view-id="table-accounts"] [data-generative-summary]')
    ).toHaveText('Eight largest accounts with seats, ARR and change.');
    // A callout without a summary draws nothing.
    await expect(
      page.locator('[data-view-id="callouts"] [data-generative-summary]')
    ).toHaveCount(1);
    await page.context().close();
  });
});
