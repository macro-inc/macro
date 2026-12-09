import { expect, type Page, test } from '@playwright/test';
import { wasmEvent } from './fixture';

const engine = (page: Page, name: string) =>
  page.getByTestId('devtools-engine-row').filter({ hasText: name });
const events = (page: Page) => page.getByTestId('devtools-event-row');
const count = (page: Page) => page.getByTestId('devtools-event-count');

async function open(page: Page) {
  await page.goto('/tests/ui/devtools/index.html');
  await page.getByRole('tab', { name: 'Engines' }).click();
  await expect(page.getByTestId('devtools-engine-row')).toHaveCount(10);
}

test('shows each engine with its load and its calls', async ({ page }) => {
  await open(page);

  await expect(engine(page, 'natural_time')).toContainText(
    /ready\s*31\.5 ms\s*212\.5 kB\s*main\s*1\s*0/
  );
  // Four calls, one failed; the median of 12, 18, 90 and 640 ms is 54.
  await expect(engine(page, 'pptx_engine')).toContainText(
    /ready\s*640 ms\s*–\s*worker\s*4\s*1\s*54 ms\s*640 ms\s*Error/
  );
  await expect(engine(page, 'docx_engine')).toContainText(
    /failed.*worker died/
  );
  await expect(engine(page, 'psd_engine')).toContainText('not loaded');
});

test('keeps only the selected engine’s events', async ({ page }) => {
  await open(page);
  await expect(count(page)).toHaveText('11 of 11');
  // Exact: the event rows are buttons too, and their names hold the engine.
  const select = page.getByRole('button', {
    name: 'natural_time',
    exact: true,
  });

  await select.click();
  await expect(count(page)).toHaveText('3 of 11');
  await expect(events(page)).toContainText(['read', 'ready', 'loading']);

  // A new call of another engine stays out; one of this engine shows.
  for (const name of ['pptx_engine', 'natural_time']) {
    const call = { engine: name, op: 'live', ms: 1, ok: true };
    await page.evaluate(
      (event) => window.devtoolsFixture.emit(JSON.parse(event)),
      JSON.stringify(wasmEvent('call', call))
    );
  }
  await expect(count(page)).toHaveText('4 of 13');
  await expect(events(page).first()).toContainText('live');

  await select.click();
  await expect(count(page)).toHaveText('13 of 13');
});
