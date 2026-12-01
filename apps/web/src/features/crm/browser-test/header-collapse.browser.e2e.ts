import { expect, type Page, test } from '@playwright/test';

const fixture = '/src/features/crm/browser-test/header-collapse.html';

async function open(page: Page, query: string) {
  const pageErrors: string[] = [];
  page.on('pageerror', (error) => pageErrors.push(error.message));
  await page.goto(fixture + query, { waitUntil: 'networkidle' });
  if (pageErrors.length) throw new Error(pageErrors.join('\n'));
  // Let fonts and the first measures land.
  await page.waitForTimeout(500);
}

/** DOM changes in the header over a second of doing nothing. */
function mutationsOverASecond(page: Page) {
  return page.evaluate(
    () =>
      new Promise<number>((resolve) => {
        let count = 0;
        const observer = new MutationObserver((records) => {
          count += records.length;
        });
        const header = document.querySelector('[data-testid="header"]');
        if (!header) throw new Error('No header');
        observer.observe(header, {
          subtree: true,
          childList: true,
          attributes: true,
        });
        setTimeout(() => {
          observer.disconnect();
          resolve(count);
        }, 1000);
      })
  );
}

test('settles with Visibility icon-only and keeps its tooltip', async ({
  page,
}) => {
  await open(page, '?width=300');
  const visibility = page.getByRole('button', { name: 'Visibility' });
  const marked = await visibility.evaluate((element) => {
    element.setAttribute('data-first', '');
    return true;
  });
  expect(marked).toBe(true);

  // The Companies header's loop: Visibility shows its funnel alone while New
  // and Search stay.
  await expect(visibility).toHaveText('');
  await expect(page.getByRole('button', { name: 'New' })).toBeVisible();

  expect(await mutationsOverASecond(page)).toBe(0);
  // The same trigger, never remounted.
  await expect(visibility).toHaveAttribute('data-first', '');

  await visibility.hover();
  await expect(page.getByRole('tooltip')).toHaveText('Visible');
  // An open tooltip leaves its portal's marker in the row, which is no
  // reason to measure again.
  expect(await mutationsOverASecond(page)).toBe(0);
  await expect(page.getByRole('tooltip')).toHaveText('Visible');
});

for (const width of [320, 380]) {
  test(`settles around a control it remounts at ${width}px`, async ({
    page,
  }) => {
    await open(page, `?width=${width}&share`);
    const share = page.getByRole('button', { name: 'Share' });
    await expect(share).toHaveText('');

    expect(await mutationsOverASecond(page)).toBe(0);

    await share.hover();
    await expect(page.getByRole('tooltip')).toHaveText('Share');
    expect(await mutationsOverASecond(page)).toBe(0);
    await expect(page.getByRole('tooltip')).toHaveText('Share');
  });
}

test('brings labels back once there is room, and drops them again', async ({
  page,
}) => {
  await open(page, '?width=320&share');
  const header = page.getByTestId('header');
  const visibility = page.getByRole('button', { name: 'Visibility' });
  const share = page.getByRole('button', { name: 'Share' });
  await expect(visibility).toHaveText('');

  await header.evaluate((element) => {
    element.style.width = '900px';
  });
  await expect(visibility).toHaveText('Visible');
  await expect(share).toHaveText('Share');
  expect(await mutationsOverASecond(page)).toBe(0);

  // No tooltip repeats a label that shows.
  await visibility.hover();
  await page.waitForTimeout(1000);
  await expect(page.getByRole('tooltip')).toHaveCount(0);

  await page.mouse.move(0, 0);
  await header.evaluate((element) => {
    element.style.width = '320px';
  });
  await expect(visibility).toHaveText('');
  await expect(share).toHaveText('');
  expect(await mutationsOverASecond(page)).toBe(0);
});
