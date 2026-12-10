import { expect, type Page, test } from '@playwright/test';

const fixture = '/tests/functional/pipeline-actions-focus/index.html';

async function openFixture(page: Page) {
  await page.routeWebSocket('**', (socket) => socket.close());
  await page.route('https://**', (route) => route.abort());
  await page.route('**/__macro_dev/**', (route) => route.abort());
  await page.goto(fixture);
}

/** Lets a closed phone sheet hand back focus, which it does after paint. */
const nextFrames = (page: Page) =>
  page.evaluate(
    () =>
      new Promise<void>((resolve) => {
        let frames = 4;
        const tick = () => (--frames ? requestAnimationFrame(tick) : resolve());
        requestAnimationFrame(tick);
      })
  );

const actionsButton = (page: Page) =>
  page.getByRole('button', { name: 'Pipeline actions' });

/** Opens Pipeline actions from the keyboard and chooses `name` with the arrows. */
async function chooseAction(page: Page, name: string) {
  await actionsButton(page).focus();
  await page.keyboard.press('Enter');
  const item = page.getByRole('menuitem', { name });
  await expect(page.getByRole('menuitem').first()).toBeFocused();
  for (
    let step = 0;
    step < 4 &&
    !(await item.evaluate((node) => node === document.activeElement));
    step++
  ) {
    await page.keyboard.press('ArrowDown');
  }
  await expect(item).toBeFocused();
  await page.keyboard.press('Enter');
}

test.describe('desktop keyboard', () => {
  test.use({ viewport: { width: 1280, height: 800 }, hasTouch: false });

  test('closing the import dialog returns focus to Pipeline actions', async ({
    page,
  }) => {
    await openFixture(page);
    const dialog = page.getByRole('dialog', { name: 'Import into Renewals' });

    await chooseAction(page, 'Import CSV');
    await expect(dialog.getByLabel('Pipeline CSV')).toBeFocused();
    await page.keyboard.press('Escape');
    await expect(dialog).toHaveCount(0);
    await expect(actionsButton(page)).toBeFocused();

    await chooseAction(page, 'Import CSV');
    await expect(dialog.getByLabel('Pipeline CSV')).toBeFocused();
    await dialog.getByRole('button', { name: 'Close' }).focus();
    await page.keyboard.press('Enter');
    await expect(dialog).toHaveCount(0);
    await expect(actionsButton(page)).toBeFocused();
  });

  test('dismissing the trash confirmation returns focus to Pipeline actions', async ({
    page,
  }) => {
    await openFixture(page);
    const dialog = page.getByRole('dialog', { name: 'Trash pipeline?' });

    await chooseAction(page, 'Trash pipeline');
    await expect(dialog.getByRole('button', { name: 'Cancel' })).toBeFocused();
    await page.keyboard.press('Escape');
    await expect(dialog).toHaveCount(0);
    await expect(actionsButton(page)).toBeFocused();

    await chooseAction(page, 'Trash pipeline');
    await expect(dialog.getByRole('button', { name: 'Cancel' })).toBeFocused();
    await page.keyboard.press('Enter');
    await expect(dialog).toHaveCount(0);
    await expect(actionsButton(page)).toBeFocused();
  });

  test('trashing the pipeline leaves focus in the split it lands on', async ({
    page,
  }) => {
    await openFixture(page);
    const dialog = page.getByRole('dialog', { name: 'Trash pipeline?' });

    await chooseAction(page, 'Trash pipeline');
    await expect(dialog.getByRole('button', { name: 'Cancel' })).toBeFocused();
    await page.keyboard.press('Tab');
    await expect(dialog.getByRole('button', { name: 'Trash' })).toBeFocused();
    await page.keyboard.press('Enter');
    await expect(
      page.getByRole('heading', { name: 'Companies' })
    ).toBeVisible();
    await expect(page.getByTestId('split')).toBeFocused();
  });
});

test.describe('phone', () => {
  test.use({
    viewport: { width: 390, height: 844 },
    hasTouch: true,
    isMobile: true,
  });

  async function chooseFromSheet(page: Page, name: string) {
    await actionsButton(page).tap();
    await page
      .getByRole('dialog', { name: 'Pipeline actions' })
      .getByRole('button', { name })
      .tap();
  }

  test('every view and New view sit below the floating header and take a tap', async ({
    page,
  }) => {
    await openFixture(page);
    const header = await page
      .locator('[data-mobile-list-header]')
      .boundingBox();
    const views = await page
      .getByRole('group', { name: 'Views' })
      .boundingBox();
    if (!header || !views) throw new Error('The header or views are not shown');
    expect(views.y).toBeGreaterThanOrEqual(header.y + header.height);

    const board = page.getByRole('button', { name: 'Board view', exact: true });
    await board.tap();
    await expect(board).toHaveAttribute('aria-pressed', 'true');
    const allRecords = page.getByRole('button', {
      name: 'All records',
      exact: true,
    });
    await allRecords.tap();
    await expect(allRecords).toHaveAttribute('aria-pressed', 'true');
    await page.getByRole('button', { name: 'View actions' }).tap();
    await page.getByRole('menuitem', { name: 'Board' }).tap();
    await expect(
      page.getByRole('button', { name: 'Board view 2', exact: true })
    ).toHaveAttribute('aria-pressed', 'true');
  });

  test('closing a dialog opened from the actions sheet returns focus to Pipeline actions', async ({
    page,
  }) => {
    await openFixture(page);

    await chooseFromSheet(page, 'Done');
    await expect(
      page.getByRole('dialog', { name: 'Pipeline actions' })
    ).toHaveCount(0);
    await expect(actionsButton(page)).toBeFocused();

    await chooseFromSheet(page, 'Import CSV');
    const importDialog = page.getByRole('dialog', {
      name: 'Import into Renewals',
    });
    await importDialog.getByRole('button', { name: 'Close' }).tap();
    await expect(importDialog).toHaveCount(0);
    await expect(actionsButton(page)).toBeFocused();

    await chooseFromSheet(page, 'Trash pipeline');
    const trashDialog = page.getByRole('dialog', { name: 'Trash pipeline?' });
    await trashDialog.getByRole('button', { name: 'Cancel' }).tap();
    await expect(trashDialog).toHaveCount(0);
    await expect(actionsButton(page)).toBeFocused();
  });

  test('trashing the pipeline moves no focus onto the page it lands on', async ({
    page,
  }) => {
    await openFixture(page);

    await chooseFromSheet(page, 'Trash pipeline');
    await page
      .getByRole('dialog', { name: 'Trash pipeline?' })
      .getByRole('button', { name: 'Trash' })
      .tap();
    await expect(
      page.getByRole('heading', { name: 'Companies' })
    ).toBeVisible();
    await expect(page.getByRole('dialog')).toHaveCount(0);
    await nextFrames(page);
    await expect(page.getByTestId('split')).not.toBeFocused();
  });
});
