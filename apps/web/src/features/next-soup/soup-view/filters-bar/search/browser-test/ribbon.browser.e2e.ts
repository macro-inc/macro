import { expect, type Locator, type Page, test } from '@playwright/test';

const PAGE =
  '/src/features/next-soup/soup-view/filters-bar/search/browser-test/ribbon.html';

const box = async (locator: Locator) => {
  const rect = await locator.boundingBox();
  if (!rect) throw new Error('not rendered');
  return rect;
};

// The kinds and the filters share one row, left-aligned: the filters' middles
// sit on the kinds' middle, and they follow the kinds 8px on, each 8px after
// the one before.
async function expectOneRow(page: Page, kinds: Locator) {
  const last = await box(kinds.last());
  const middle = last.y + last.height / 2;
  let end = last.x + last.width;
  for (const name of ['From', 'Date', 'Unread']) {
    const filter = await box(
      page
        .getByRole('group', { name: 'Search filters' })
        .getByRole('button', { name })
    );
    expect(Math.abs(filter.y + filter.height / 2 - middle)).toBeLessThan(2);
    expect(Math.abs(filter.x - end - 8)).toBeLessThan(1);
    end = filter.x + filter.width;
  }
}

test('a wide split shows every kind as a tab beside the filters', async ({
  page,
}) => {
  await page.goto(`${PAGE}?width=900`);
  const kinds = page.getByRole('radiogroup', { name: 'Kinds of item' });
  const names = [
    'All',
    'Email',
    'Docs',
    'Tasks',
    'Channels',
    'Calls',
    'Folders',
  ];
  await expect(kinds.getByRole('radio')).toHaveCount(names.length);
  for (const [index, name] of names.entries()) {
    await expect(kinds.getByRole('radio').nth(index)).toHaveAccessibleName(
      name
    );
  }
  await expectOneRow(page, kinds);

  await kinds.getByText('Email').click();
  await expect(page.getByRole('textbox', { name: 'Search' })).toHaveValue(
    /type:email/
  );
  await expect(
    page.getByRole('group', { name: 'Search filters' }).getByRole('button')
  ).toHaveText(['From', 'Date', 'Inbox', 'Unread']);
});

test('a narrow split folds the kinds into a menu on the same row', async ({
  page,
}) => {
  await page.goto(`${PAGE}?width=420`);
  await expect(page.getByRole('radiogroup')).toHaveCount(0);
  const menu = page.getByRole('button', { name: 'All' });
  await expectOneRow(page, menu);
});
