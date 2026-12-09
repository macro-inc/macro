import { expect, type Page, test } from '@playwright/test';
import { invokeEvent } from './fixture';

const rows = (page: Page) => page.getByTestId('devtools-event-row');
const state = (page: Page) =>
  page.getByRole('region', { name: 'Native state' });
const nativeTab = (page: Page) =>
  page.getByRole('tab', { name: 'Native', exact: true });

/** Opens the harness as the desktop and mobile apps see it: inside Tauri. */
async function openInTauri(page: Page) {
  await page.addInitScript(() => {
    Object.defineProperty(window, '__TAURI_INTERNALS__', { value: {} });
  });
  await page.goto('/tests/ui/devtools/index.html');
  await nativeTab(page).click();
  await expect(state(page)).toContainText('Platform');
}

test('is absent in a browser', async ({ page }) => {
  await page.goto('/tests/ui/devtools/index.html');

  await expect(page.getByRole('tab').first()).toBeVisible();
  await expect(nativeTab(page)).toHaveCount(0);
});

test('lists the native state and each IPC call with its command, ms and result', async ({
  page,
}) => {
  await openInTauri(page);

  const facts = page.getByTestId('native-fact');
  await expect(facts).toContainText([
    'Platformios (ios)',
    'Native build412',
    'Web version1.2.3',
    'Bundle build1796000000000',
    'Bundle updateIdle',
    'Size classcompact',
    'Mobile widthyes',
    'Touch deviceyes',
    'Viewport1280 × 800',
    'Safe areaT 47 · R 0 · B 34 · L 0',
    'Onlineyes',
    'Notificationsgranted',
  ]);
  await expect(rows(page)).toContainText([
    /plugin:notifications\|configure_recipient.*2\.5.*ok/,
    /get_bundle_update_status.*0\.8.*ok/,
  ]);
});

test('shows a failed call live, as an error with its code', async ({
  page,
}) => {
  await openInTauri(page);

  // As text: Playwright cannot type an argument as recursive as `Json`.
  await page.evaluate(
    (event) => window.devtoolsFixture.emit(JSON.parse(event)),
    JSON.stringify(
      invokeEvent(3, {
        cmd: 'get_macos_notification_permission',
        ms: 1.2,
        ok: false,
        error: 'command not found',
        argKeys: [],
        argBytes: 2,
      })
    )
  );

  const first = rows(page).first();
  await expect(first).toContainText(
    /error.*get_macos_notification_permission.*1\.2.*command not found/
  );
  // The row opens to the argument names and size. It has no values to show.
  await first.getByRole('button', { expanded: false }).click();
  await expect(first).toContainText('"argBytes": 2');
});

test('reads the state again on Refresh', async ({ page }) => {
  await openInTauri(page);
  await expect(state(page)).toContainText('Viewport1280 × 800');

  await page.setViewportSize({ width: 900, height: 700 });
  await expect(state(page)).toContainText('Viewport1280 × 800');
  await page.getByRole('button', { name: 'Refresh' }).click();

  await expect(state(page)).toContainText('Viewport900 × 700');
});

test('says so when the client has no native state, as a capture from a browser', async ({
  page,
}) => {
  await openInTauri(page);

  await page.evaluate(() => window.devtoolsFixture.openCapture('capture.json'));
  await nativeTab(page).click();

  await expect(state(page)).toContainText(
    'This client has no native state to show.'
  );
  await expect(page.getByText('No events.')).toBeVisible();
});
