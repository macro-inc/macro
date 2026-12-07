import { expect, type Locator, type Page, test } from '@playwright/test';

const FIXTURE_URL = '/src/features/drive-view/browser-test/drive-redesign.html';

test.beforeEach(async ({ page }) => {
  page.on('pageerror', (error) => {
    throw error;
  });
  await page.addInitScript(() => {
    window.localStorage.clear();
  });
});

/** What a Back control looks like at rest and under the pointer. */
async function backControlStyle(page: Page, button: Locator) {
  const read = () =>
    button.evaluate((el) => {
      const style = getComputedStyle(el);
      const icon = el.querySelector('svg');
      const iconStyle = icon ? getComputedStyle(icon) : undefined;
      return {
        width: style.width,
        height: style.height,
        padding: style.padding,
        borderRadius: style.borderRadius,
        borderWidth: style.borderWidth,
        color: style.color,
        background: `${style.backgroundColor} ${style.backgroundImage}`,
        boxShadow: style.boxShadow,
        icon: icon?.innerHTML,
        iconWidth: iconStyle?.width,
        iconHeight: iconStyle?.height,
        iconPointerEvents: iconStyle?.pointerEvents,
      };
    });
  await page.mouse.move(1, 1);
  await page.waitForTimeout(250);
  const rest = await read();
  await button.hover();
  await page.waitForTimeout(250);
  const hovered = await read();
  await page.mouse.move(1, 1);
  return {
    rest,
    hover: {
      color: hovered.color,
      background: hovered.background,
    },
  };
}

const shareCalls = (page: Page) =>
  page.evaluate(() => window.driveShareCalls ?? []);
const copyLinkCalls = (page: Page) =>
  page.evaluate(() => window.driveCopyLinkCalls ?? []);

test('desktop My Drive unifies folders and files, supports inline expand, Grid, and long filename truncation', async ({
  page,
}) => {
  await page.setViewportSize({ width: 1440, height: 900 });
  await page.goto(FIXTURE_URL);

  // Browse mode shows top-level owned folders + unfiled owned files together.
  await expect(page.getByRole('row', { name: /Product/ })).toBeVisible({
    timeout: 15_000,
  });
  await expect(
    page.getByRole('row', { name: /Q3 Operating Plan\.md/ })
  ).toBeVisible();
  // Filed document inside Q3 Launch is hidden in Browse mode.
  await expect(
    page.getByRole('row', { name: /Launch Readiness Checklist\.md/ })
  ).toHaveCount(0);

  // Long filename truncates cleanly without spilling horizontally.
  const longRow = page.getByRole('row', {
    name: /Quarterly Executive Business Review/,
  });
  await expect(longRow).toBeVisible();
  const hasHorizontalOverflow = await page.evaluate(() => {
    const grid = document.querySelector('[role="grid"]');
    return grid ? grid.scrollWidth > grid.clientWidth + 2 : false;
  });
  expect(hasHorizontalOverflow).toBe(false);

  // Inline folder disclosure expands Product right inside the list.
  await page
    .locator('[role="grid"] button[aria-label="Expand Product"]')
    .click();
  await expect(page.getByRole('row', { name: /Specs/ })).toBeVisible();
  await expect(page.getByRole('row', { name: /Design Assets/ })).toBeVisible();

  // Switching to All files reveals filed documents across folders.
  const rootTabs = page.getByRole('radiogroup', { name: 'My Drive view mode' });
  await rootTabs.getByText('All files').click();
  await expect(page.locator('[data-drive-row-id="doc-q3-spec"]')).toBeVisible();
  await rootTabs.getByText('Browse').click();

  // Switch to Grid view: shows Folders band + Files band.
  await page.getByRole('button', { name: 'Grid' }).click();
  await expect(page.getByRole('heading', { name: 'Folders' })).toBeVisible();
  await expect(page.getByRole('heading', { name: 'Files' })).toBeVisible();
  await expect(
    page.locator('[data-drive-card-id="folder-product"]')
  ).toBeVisible();

  // List and Grid are the only layouts.
  await expect(page.getByRole('button', { name: 'Columns' })).toHaveCount(0);
});

test('desktop right-click opens item actions on Grid cards and the create menu on empty space', async ({
  page,
}) => {
  await page.setViewportSize({ width: 1440, height: 900 });
  await page.goto(FIXTURE_URL);
  await expect(page.getByRole('row', { name: /Product/ })).toBeVisible({
    timeout: 15_000,
  });

  // List: empty space below the rows opens the create menu, and its
  // choices create in place.
  const listViewport = page.locator('[data-drive-create-menu-area]');
  const listBox = await listViewport.boundingBox();
  if (!listBox) throw new Error('Drive content area has no box');
  await page.mouse.click(
    listBox.x + listBox.width / 2,
    listBox.y + listBox.height - 24,
    { button: 'right' }
  );
  const createMenu = page.getByRole('menu');
  await expect(
    createMenu.getByRole('menuitem', { name: /New folder/ }).first()
  ).toBeVisible();
  await expect(
    createMenu.getByRole('menuitem', { name: /Upload files/ })
  ).toBeVisible();
  await createMenu
    .getByRole('menuitem', { name: /New folder/ })
    .first()
    .click();
  await expect(page.getByLabel('New folder name')).toBeFocused();
  await page.getByLabel('New folder name').press('Escape');

  // A row keeps its own item menu.
  await page
    .getByRole('row', { name: /Q3 Operating Plan\.md/ })
    .click({ button: 'right' });
  await expect(page.getByRole('menuitem', { name: 'Duplicate' })).toBeVisible();
  await expect(page.getByRole('menuitem', { name: /New folder/ })).toHaveCount(
    0
  );
  await page.keyboard.press('Escape');
  await expect(page.getByRole('menu')).toHaveCount(0);

  // Grid: a card right-click opens the same item actions as a List row,
  // for files and folders.
  await page.getByRole('button', { name: 'Grid' }).click();
  for (const id of ['doc-plan', 'folder-product']) {
    await page
      .locator(`[data-drive-card-id="${id}"]`)
      .click({ button: 'right' });
    await expect(
      page.getByRole('menuitem', { name: 'Duplicate' })
    ).toBeVisible();
    await expect(
      page.getByRole('menuitem', { name: /New folder/ })
    ).toHaveCount(0);
    await page.keyboard.press('Escape');
    await expect(page.getByRole('menu')).toHaveCount(0);
  }

  // Grid: a card's rename field keeps the browser's own menu.
  const planCard = page.locator('[data-drive-card-id="doc-plan"]');
  await planCard.hover();
  await planCard.getByRole('button', { name: 'More actions' }).click();
  await page.getByRole('menuitem', { name: 'Rename' }).click();
  const renameField = page.getByLabel('Rename Q3 Operating Plan.md');
  await expect(renameField).toBeFocused();
  await renameField.click({ button: 'right' });
  await expect(page.getByRole('menu')).toHaveCount(0);
  await renameField.press('Escape');

  // Grid: empty space below the cards opens the create menu.
  const gridBox = await listViewport.boundingBox();
  if (!gridBox) throw new Error('Drive content area has no box');
  await page.mouse.click(
    gridBox.x + gridBox.width / 2,
    gridBox.y + gridBox.height - 24,
    { button: 'right' }
  );
  await expect(
    page.getByRole('menuitem', { name: /New folder/ }).first()
  ).toBeVisible();
  await page.keyboard.press('Escape');

  // Starred rows have no item menu, and the create menu stays off there.
  await page.getByRole('button', { name: 'Starred' }).click();
  const starred = page.getByRole('main').getByText(/Note/).first();
  await expect(starred).toBeVisible();
  await starred.click({ button: 'right' });
  await expect(page.getByRole('menu')).toHaveCount(0);
});

test('desktop keyboard navigation, extension-preserving inline rename, trash, undo, and Trash restore', async ({
  page,
}) => {
  await page.setViewportSize({ width: 1440, height: 900 });
  await page.goto(FIXTURE_URL);

  const grid = page.getByRole('grid', { name: 'Drive files' });
  await expect(grid).toBeVisible({ timeout: 15_000 });
  await grid.focus();

  // Create a new folder inline via Cmd/Ctrl+Shift+N.
  await page.keyboard.press('Control+Shift+N');
  const newFolderInput = page.getByLabel('New folder name');
  await expect(newFolderInput).toBeVisible();
  await newFolderInput.fill('Roadmap 2027');
  await newFolderInput.press('Enter');
  await expect(page.getByRole('row', { name: /Roadmap 2027/ })).toBeVisible();

  // Extension-preserving Finder inline rename via F2 on Employee Handbook.pdf.
  const pdfRow = page.getByRole('row', { name: /Employee Handbook\.pdf/ });
  await pdfRow.hover();
  await pdfRow.getByRole('button', { name: 'More actions' }).click();
  await page.getByRole('menuitem', { name: 'Rename' }).click();

  const renameInput = page.getByLabel('Rename Employee Handbook.pdf');
  await expect(renameInput).toBeVisible();
  const selection = await renameInput.evaluate((el) => {
    const input = el as HTMLInputElement;
    return {
      start: input.selectionStart,
      end: input.selectionEnd,
      selectedText: input.value.slice(
        input.selectionStart ?? 0,
        input.selectionEnd ?? 0
      ),
    };
  });
  expect(selection.selectedText).toBe('Employee Handbook');

  await renameInput.fill('Team Handbook.pdf');
  await renameInput.press('Enter');
  await expect(
    page.getByRole('row', { name: /Team Handbook\.pdf/ })
  ).toBeVisible();

  // Undo rename via Ctrl+Z restores original filename.
  await grid.focus();
  await page.keyboard.press('Control+z');
  await expect(
    page.getByRole('row', { name: /Employee Handbook\.pdf/ })
  ).toBeVisible();

  // Trash view shows soft-deleted items and supports Restore.
  await page
    .getByRole('navigation', { name: 'Drive views' })
    .getByRole('button', { name: 'Trash' })
    .click();
  await expect(page.getByText('Deprecated Onboarding Draft.md')).toBeVisible();
  await page.getByRole('button', { name: 'Restore' }).first().click();
  await expect(page.getByText('Trash is empty')).toBeVisible();
});

test('desktop Grid arrow keys move to the card directly above or below, across bands', async ({
  page,
}) => {
  // Folders fit three columns at this width and files four.
  await page.setViewportSize({ width: 1184, height: 900 });
  await page.goto(`${FIXTURE_URL}?many`);
  await expect(page.getByRole('row', { name: /Product/ })).toBeVisible({
    timeout: 15_000,
  });
  await page.getByRole('button', { name: 'Grid' }).click();

  const bands = page.locator('[data-drive-card-grid]');
  await expect(bands).toHaveCount(2);
  const [folders, files] = [bands.first(), bands.last()];
  const layout = (band: typeof folders) =>
    band.evaluate((grid) =>
      [...grid.querySelectorAll('[data-drive-card-id]')].map((card) => {
        const rect = card.getBoundingClientRect();
        return {
          id: card.getAttribute('data-drive-card-id') ?? '',
          left: rect.left,
          top: rect.top,
          bottom: rect.bottom,
        };
      })
    );
  const folderCards = await layout(folders);
  const fileCards = await layout(files);
  const belowFirst = (cards: typeof fileCards) =>
    cards.find(
      (card) =>
        Math.abs(card.left - cards[0].left) < 1 && card.top > cards[0].bottom
    )?.id;
  const lastFolderRowTop = Math.max(...folderCards.map((card) => card.top));
  const cases = [
    { from: folderCards[0].id, key: 'ArrowDown', to: belowFirst(folderCards) },
    { from: fileCards[0].id, key: 'ArrowDown', to: belowFirst(fileCards) },
    // The first file climbs into the first column of the last folder row.
    {
      from: fileCards[0].id,
      key: 'ArrowUp',
      to: folderCards.find((card) => card.top === lastFolderRowTop)?.id,
    },
  ];
  for (const { from, key, to } of cases) {
    expect(to).toBeTruthy();
    // Ctrl-click focuses a card; F2 renames whichever card has focus.
    await page
      .locator(`[data-drive-card-id="${from}"]`)
      .click({ modifiers: ['ControlOrMeta'] });
    await page.keyboard.press(key);
    await page.keyboard.press('F2');
    await expect(
      page
        .locator(`[data-drive-card-id="${to}"]`)
        .getByRole('textbox', { name: /^Rename / })
    ).toBeVisible();
    await page.keyboard.press('Escape');
  }
});

test('desktop inline rename and new folder fields stay usable after a commit fails', async ({
  page,
}) => {
  await page.setViewportSize({ width: 1440, height: 900 });
  await page.goto(FIXTURE_URL);
  const failNextCommit = () =>
    page.evaluate(() => {
      window.failNextDriveInlineCommit = true;
    });

  const grid = page.getByRole('grid', { name: 'Drive files' });
  await expect(grid).toBeVisible({ timeout: 15_000 });

  const startRename = async () => {
    const pdfRow = page.getByRole('row', { name: /Employee Handbook\.pdf/ });
    await pdfRow.hover();
    await pdfRow.getByRole('button', { name: 'More actions' }).click();
    await page.getByRole('menuitem', { name: 'Rename' }).click();
    // Type only once the closed menu has handed focus back to the field.
    await expect(page.getByRole('menu')).toHaveCount(0);
    const input = page.getByLabel('Rename Employee Handbook.pdf');
    await expect(input).toBeFocused();
    return input;
  };

  // A failed rename keeps the field, its text and the keyboard; Escape cancels.
  const renameInput = await startRename();
  await renameInput.fill('Team Handbook.pdf');
  await failNextCommit();
  await renameInput.press('Enter');
  await expect(renameInput).toBeEnabled();
  await expect(renameInput).toBeFocused();
  await expect(renameInput).toHaveValue('Team Handbook.pdf');
  await renameInput.press('Escape');
  await expect(renameInput).toHaveCount(0);
  await expect(
    page.getByRole('row', { name: /Employee Handbook\.pdf/ })
  ).toBeVisible();

  // A failed new folder keeps the field; Enter retries and creates it.
  await grid.focus();
  await page.keyboard.press('Control+Shift+N');
  const newFolderInput = page.getByLabel('New folder name');
  await newFolderInput.fill('Roadmap 2027');
  await failNextCommit();
  await newFolderInput.press('Enter');
  await expect(newFolderInput).toBeFocused();
  await expect(newFolderInput).toHaveValue('Roadmap 2027');
  await newFolderInput.press('Enter');
  await expect(newFolderInput).toHaveCount(0);
  await expect(page.getByRole('row', { name: /Roadmap 2027/ })).toBeVisible();

  // After a failed rename, leaving the field commits it again.
  const retryInput = await startRename();
  await retryInput.fill('Team Handbook.pdf');
  await failNextCommit();
  await retryInput.press('Enter');
  await expect(retryInput).toBeFocused();
  await retryInput.blur();
  await expect(retryInput).toHaveCount(0);
  await expect(
    page.getByRole('row', { name: /Team Handbook\.pdf/ })
  ).toBeVisible();

  // A rename that fails after Drive moved away and back closes: its field is
  // gone, and Drive's shortcuts work again.
  const teamRow = page.getByRole('row', { name: /Team Handbook\.pdf/ });
  await teamRow.hover();
  await teamRow.getByRole('button', { name: 'More actions' }).click();
  await page.getByRole('menuitem', { name: 'Rename' }).click();
  await expect(page.getByRole('menu')).toHaveCount(0);
  const awayInput = page.getByLabel('Rename Team Handbook.pdf');
  await expect(awayInput).toBeFocused();
  await awayInput.fill('Handbook 2027.pdf');
  await page.evaluate(() => {
    window.failNextDriveInlineCommit = 'held';
  });
  await awayInput.press('Enter');
  const views = page.getByRole('navigation', { name: 'Drive views' });
  await views.getByRole('button', { name: 'Trash' }).click();
  await views.getByRole('button', { name: 'My Drive' }).click();
  await expect(grid).toBeVisible();
  await page.evaluate(() => window.releaseDriveInlineCommit?.());
  await expect(page.getByRole('textbox', { name: /^Rename / })).toHaveCount(0);
  await grid.focus();
  await page.keyboard.press('Control+Shift+N');
  await expect(page.getByLabel('New folder name')).toBeFocused();
});

test('desktop sidebar subfolders show one row while they save, with the add button held in place', async ({
  page,
}) => {
  await page.setViewportSize({ width: 1440, height: 900 });
  await page.goto(`${FIXTURE_URL}?sidebar`);
  const tree = page.getByRole('navigation', { name: 'My folders' });
  const product = tree.getByText('Product', { exact: true });
  await expect(product).toBeVisible({ timeout: 15_000 });
  const input = page.getByLabel('New folder name');
  const pending = tree.locator('[aria-busy="true"]');

  // While the write runs, the new folder's own pending row stands in for the
  // field: the folder is listed once, not as a field and a row.
  await product.hover();
  await page.getByRole('button', { name: 'New subfolder in Product' }).click();
  await expect(input).toBeFocused();
  await input.fill('Research');
  await page.evaluate(() => {
    window.holdNextDriveInlineCreate = true;
  });
  await input.press('Enter');
  await expect(pending).toHaveCount(1);
  await expect(input).toBeHidden();
  await expect(tree.getByText('Research', { exact: true })).toHaveCount(1);
  await page.evaluate(() => window.releaseDriveInlineCommit?.());
  await expect(input).toHaveCount(0);
  await expect(pending).toHaveCount(0);
  await expect(tree.getByText('Research', { exact: true })).toHaveCount(1);

  // On a folder with no subfolders yet, the row's caret appears as the click
  // opens the field; the add button stays under the pointer.
  const research = tree.getByText('Research', { exact: true });
  await research.hover();
  const addInResearch = page.getByRole('button', {
    name: 'New subfolder in Research',
  });
  const before = await addInResearch.boundingBox();
  await addInResearch.click();
  await expect(input).toBeFocused();
  expect(await addInResearch.boundingBox()).toEqual(before);
  // Its tooltip opens above it, clear of the field below the row.
  const tooltipBox = await page.getByRole('tooltip').boundingBox();
  const inputBox = await input.boundingBox();
  expect(
    tooltipBox && inputBox && tooltipBox.y + tooltipBox.height
  ).toBeLessThanOrEqual(inputBox?.y ?? 0);

  // A failed write shows the field again, with its text and the keyboard.
  await input.fill('Interviews');
  await page.evaluate(() => {
    window.failNextDriveInlineCommit = true;
  });
  await input.press('Enter');
  await expect(input).toBeVisible();
  await expect(input).toBeFocused();
  await expect(input).toHaveValue('Interviews');
  await expect(tree.getByText('Interviews', { exact: true })).toHaveCount(0);
  await input.press('Enter');
  await expect(input).toHaveCount(0);
  await expect(tree.getByText('Interviews', { exact: true })).toHaveCount(1);
});

test('desktop sidebar search opens from the header and lists owned and shared folders flat', async ({
  page,
}) => {
  await page.setViewportSize({ width: 1440, height: 900 });
  await page.goto(`${FIXTURE_URL}?sidebar`);
  const tree = page.getByRole('navigation', { name: 'My folders' });
  await expect(tree.getByText('Product', { exact: true })).toBeVisible({
    timeout: 15_000,
  });

  // The one search button is the header's, beside the collapse button, as in
  // Chat; the My folders section has none of its own.
  const header = page.locator('[data-view-sidebar-header]');
  const searchButton = page.getByRole('button', { name: 'Search folders' });
  await expect(searchButton).toHaveCount(1);
  await expect(
    header.getByRole('button', { name: 'Search folders' })
  ).toHaveCount(1);
  const [headerBox, buttonBox] = await Promise.all([
    header.boundingBox(),
    searchButton.boundingBox(),
  ]);
  expect(headerBox && buttonBox).toBeTruthy();
  const headerCenter = headerBox!.y + headerBox!.height / 2;
  expect(
    Math.abs(buttonBox!.y + buttonBox!.height / 2 - headerCenter)
  ).toBeLessThan(1);
  // The header's last two buttons: search, then the one that hides the rail.
  const headerButtons = await header
    .getByRole('button')
    .evaluateAll((buttons) =>
      buttons.map((button) => button.getAttribute('aria-label'))
    );
  expect(headerButtons.at(-2)).toBe('Search folders');

  await searchButton.click();
  const field = page.getByRole('searchbox', { name: 'Search folders' });
  await expect(field).toBeFocused();
  await expect(searchButton).toHaveAttribute('aria-expanded', 'true');
  const results = page.getByRole('navigation', { name: 'Folders found' });
  await expect(tree).toHaveCount(0);
  const rows = results.locator('[data-folder-search-row]');
  // Nested folders, owned and shared, are rows of their own.
  for (const name of [
    'Product',
    'Q3 Launch',
    'Partner Portal',
    'Partner Briefs',
  ])
    await expect(rows.filter({ hasText: new RegExp(`^${name}$`) })).toHaveCount(
      1
    );

  // Folders with the same name show where they are; the owned one first.
  await field.fill('specs');
  await expect(rows).toHaveCount(2);
  await expect(rows.nth(0)).toHaveText(/^Specs\s*Product$/);
  await expect(rows.nth(1)).toHaveText(/^Specs\s*Partner Portal$/);
  await field.fill('briefs');
  await expect(rows).toHaveCount(1);
  await expect(rows.nth(0)).toHaveText('Partner Briefs');
  // A nested folder's path, shown nowhere else, is its tooltip, on hover and
  // on keyboard focus.
  const tip = page.getByRole('tooltip');
  const briefsPath = 'Partner Portal / Specs / Partner Briefs';
  await rows.nth(0).hover();
  await expect(tip).toHaveText(briefsPath);
  await page.mouse.move(0, 0);
  await expect(tip).toHaveCount(0);
  await field.press('ArrowDown');
  await expect(rows.nth(0)).toBeFocused();
  await expect(tip).toHaveText(briefsPath);
  // Escape from the row still closes the search, open tooltip and all.
  await page.keyboard.press('Escape');
  await expect(searchButton).toHaveAttribute('aria-expanded', 'false');
  await expect(tip).toHaveCount(0);
  await searchButton.click();
  await expect(field).toBeFocused();

  await field.fill('nothing like this');
  await expect(rows).toHaveCount(0);
  await expect(page.getByText('No matching folders')).toBeVisible();
  // The empty state's own button, beside the field's clear button.
  await page
    .getByRole('button', { name: 'Clear search' })
    .filter({ hasText: 'Clear search' })
    .click();
  await expect(field).toHaveValue('');
  await expect(field).toBeFocused();
  await expect(rows.first()).toBeVisible();

  // Closing from the header button restores the folder tree, and a reopened
  // field starts empty.
  await field.fill('prod');
  await searchButton.click();
  await expect(searchButton).toHaveAttribute('aria-expanded', 'false');
  await expect(tree.getByText('Product', { exact: true })).toBeVisible();
  await searchButton.click();
  await expect(field).toHaveValue('');

  // Escape from the empty state's button closes the search too.
  await field.fill('nothing like this');
  await page
    .getByRole('button', { name: 'Clear search' })
    .filter({ hasText: 'Clear search' })
    .focus();
  await page.keyboard.press('Escape');
  await expect(searchButton).toHaveAttribute('aria-expanded', 'false');
  await expect(tree.getByText('Product', { exact: true })).toBeVisible();
});

test('desktop sidebar search keeps the list search keys and Escape restores the sidebar', async ({
  page,
}) => {
  await page.setViewportSize({ width: 1440, height: 900 });
  await page.goto(`${FIXTURE_URL}?sidebar`);
  const tree = page.getByRole('navigation', { name: 'My folders' });
  await expect(tree.getByText('Product', { exact: true })).toBeVisible({
    timeout: 15_000,
  });
  const searchButton = page.getByRole('button', { name: 'Search folders' });
  const field = page.getByRole('searchbox', { name: 'Search folders' });
  const rows = page.locator('[data-folder-search-row]');

  await searchButton.click();
  await field.fill('spec');
  await field.press('ArrowDown');
  await expect(rows.nth(0)).toBeFocused();
  await page.keyboard.press('ArrowDown');
  await expect(rows.nth(1)).toBeFocused();
  // The app hides focus outlines, so the keyboard row shows a hover fill.
  const fill = (index: number) =>
    rows.nth(index).evaluate((row) => getComputedStyle(row).backgroundColor);
  expect(await fill(1)).not.toBe(await fill(0));
  // Back in the field, Escape returns to the row the keys last reached.
  await field.focus();
  await field.press('Escape');
  await expect(rows.nth(1)).toBeFocused();
  // ArrowDown from the field starts at the top again.
  await field.focus();
  await field.press('ArrowDown');
  await expect(rows.nth(0)).toBeFocused();
  await page.keyboard.press('End');
  await expect(rows.last()).toBeFocused();
  await page.keyboard.press('Home');
  await expect(rows.nth(0)).toBeFocused();
  await page.keyboard.press('ArrowUp');
  await expect(field).toBeFocused();

  // Enter opens the folder and keeps the search for the next one.
  await field.press('Enter');
  await expect(rows.nth(0)).toBeFocused();
  await page.keyboard.press('Enter');
  await expect(rows.nth(0)).toHaveAttribute('aria-current', 'page');
  await expect(
    page
      .getByRole('navigation', { name: 'Folders', exact: true })
      .getByText('Specs')
  ).toBeVisible();
  await expect(field).toHaveValue('spec');

  // Escape in the field keeps the query and moves to the results, a second
  // Escape there closes the search back to its button.
  await field.focus();
  await field.press('Escape');
  await expect(rows.nth(0)).toBeFocused();
  await page.keyboard.press('Escape');
  await expect(searchButton).toBeFocused();
  await expect(searchButton).toHaveAttribute('aria-expanded', 'false');
  await expect(tree.getByText('Product', { exact: true })).toBeVisible();

  // An empty field closes on its first Escape.
  await page.keyboard.press('Enter');
  await expect(field).toBeFocused();
  await field.press('Escape');
  await expect(searchButton).toBeFocused();
  await expect(field).toHaveCount(0);
});

test('desktop sidebar search results rename a folder and start a subfolder in place', async ({
  page,
}) => {
  await page.setViewportSize({ width: 1440, height: 900 });
  await page.goto(`${FIXTURE_URL}?sidebar`);
  await expect(
    page
      .getByRole('navigation', { name: 'My folders' })
      .getByText('Product', { exact: true })
  ).toBeVisible({ timeout: 15_000 });
  await page.getByRole('button', { name: 'Search folders' }).click();
  const field = page.getByRole('searchbox', { name: 'Search folders' });
  const rows = page.locator('[data-folder-search-row]');
  await field.fill('q3');
  await expect(rows).toHaveCount(1);

  await rows.nth(0).click({ button: 'right' });
  await page.getByRole('menuitem', { name: 'Rename' }).click();
  const rename = page.getByLabel('Rename Q3 Launch');
  await expect(rename).toBeFocused();
  await rename.fill('Q3 Launch Plan');
  await rename.press('Enter');
  await expect(rows).toHaveCount(1);
  await expect(rows.nth(0)).toHaveText('Q3 Launch Plan');
  // The closed field hands focus back to its row, so the keys keep working.
  await expect(rows.nth(0)).toBeFocused();

  await rows.nth(0).click({ button: 'right' });
  await page.getByRole('menuitem', { name: 'Rename' }).click();
  await expect(page.getByLabel('Rename Q3 Launch Plan')).toBeFocused();
  await page.keyboard.press('Escape');
  await expect(rows.nth(0)).toHaveText('Q3 Launch Plan');
  await expect(rows.nth(0)).toBeFocused();
  await expect(field).toBeVisible();

  await rows.nth(0).click({ button: 'right' });
  await page.getByRole('menuitem', { name: 'New subfolder' }).click();
  const create = page.getByLabel('New folder name');
  await expect(create).toBeFocused();
  await create.fill('Q3 Retro');
  await create.press('Enter');
  await expect(create).toHaveCount(0);
  await expect(rows.filter({ hasText: 'Q3 Retro' })).toHaveCount(1);
  await expect(rows.filter({ hasText: 'Q3 Launch Plan' })).toBeFocused();

  // A rename that no longer matches leaves the results; focus stays in them,
  // so Escape still closes the search.
  await rows.filter({ hasText: 'Q3 Launch Plan' }).click({ button: 'right' });
  await page.getByRole('menuitem', { name: 'Rename' }).click();
  await page.getByLabel('Rename Q3 Launch Plan').fill('Launch Plan');
  await page.getByLabel('Rename Q3 Launch Plan').press('Enter');
  await expect(rows).toHaveCount(1);
  await expect(rows.nth(0)).toHaveText('Q3 Retro');
  await expect(rows.nth(0)).toBeFocused();

  // Move to Trash from a result's menu drops its row; focus stays in them.
  await field.fill('ar');
  const archive = rows.filter({ hasText: 'Quarterly Archive' });
  await expect(archive).toHaveCount(1);
  const before = await rows.count();
  await archive.click({ button: 'right' });
  await page.getByRole('menuitem', { name: 'Move to Trash' }).click();
  await expect(rows).toHaveCount(before - 1);
  await expect(rows.nth(0)).toBeFocused();

  // Same-name top-level folders say whose they are.
  await field.fill('engineering');
  await rows.filter({ hasText: 'Engineering' }).click({ button: 'right' });
  await page.getByRole('menuitem', { name: 'Rename' }).click();
  await page.getByLabel('Rename Engineering').fill('Partner Portal');
  await page.getByLabel('Rename Engineering').press('Enter');
  await expect(rows).toHaveCount(0);
  await field.fill('partner portal');
  const portals = rows.filter({ hasText: 'Partner Portal' });
  await expect(portals).toHaveCount(2);
  await expect(portals.filter({ hasText: 'My folders' })).toHaveCount(1);
  await expect(portals.filter({ hasText: 'Bob Rivera' })).toHaveCount(1);
  // The first Escape leaves the field for the results, the second closes.
  await field.press('Escape');
  await expect(field).toBeVisible();
  await page.keyboard.press('Escape');
  await expect(field).toHaveCount(0);
});

test('desktop large folder, empty folder, folder-scoped search with Search all of Drive, and dark mode', async ({
  page,
}) => {
  await page.setViewportSize({ width: 1440, height: 900 });
  await page.goto(`${FIXTURE_URL}?theme=dark`);

  // Verify dark mode attribute applied cleanly once fixture module boots.
  await expect(page.locator('html')).toHaveAttribute(
    'data-theme-light',
    'false',
    { timeout: 15_000 }
  );

  // Open large folder (40 items) and verify breadcrumb + search inside folder.
  await page
    .getByRole('button', { name: 'Quarterly Archive', exact: true })
    .click();
  await expect(
    page.getByRole('row', { name: /Weekly Metrics Report #01/ })
  ).toBeVisible();
  await expect(page.getByRole('row')).toHaveCount(41); // header row + 40 items

  // Search inside folder shows scoped banner and Search all of Drive escape hatch.
  await page.getByRole('button', { name: 'Search Drive' }).click();
  const searchInput = page.getByRole('searchbox');
  await searchInput.fill('Handbook');
  await expect(
    page.getByText('Searching inside Quarterly Archive')
  ).toBeVisible();
  await page
    .getByRole('button', { name: 'Search all of Drive' })
    .first()
    .click();
  await expect(
    page.getByRole('row', { name: /Employee Handbook\.pdf/ })
  ).toBeVisible();
  // Widening the search lists every owner's files, not only the viewer's.
  await expect(page.getByTestId('drive-filter-source')).toContainText(
    'All files'
  );
  await searchInput.fill('Board Review');
  await expect(
    page.getByRole('row', { name: /Board Review Memo\.md/ })
  ).toBeVisible();
  await searchInput.fill('');

  // Open empty folder and verify tailored empty state.
  await page
    .getByRole('button', { name: 'New Initiatives', exact: true })
    .click();
  await expect(page.getByText('This folder is empty')).toBeVisible();
});

test('desktop filter row shows each filter as its own button beside Ask AI', async ({
  page,
}) => {
  await page.setViewportSize({ width: 1440, height: 900 });
  await page.goto(FIXTURE_URL);

  // Sort headers expose clear clickable aria-sort semantics.
  const nameSortBtn = page.locator('[data-drive-sort-header="name"]');
  const modifiedSortBtn = page.locator('[data-drive-sort-header="updated_at"]');
  await expect(nameSortBtn).toBeVisible({ timeout: 15_000 });
  await expect(modifiedSortBtn).toBeVisible();
  await nameSortBtn.click();
  await expect(
    page.getByRole('columnheader', { name: 'Name' })
  ).toHaveAttribute('aria-sort', 'ascending');

  // The second row holds Ask AI and every filter's button, in one line, with
  // no menu of filters in front of them.
  const filterBar = page.getByTestId('drive-filter-bar');
  await expect(filterBar).toBeVisible();
  const buttons = [
    ['drive-filter-type', 'Type'],
    ['drive-filter-people', 'People'],
    ['drive-filter-modified', 'Modified'],
    ['drive-filter-source', 'Source'],
    ['drive-filter-tags', 'Tags'],
  ] as const;
  const askAiBox = await page.getByTestId('drive-ask-ai').boundingBox();
  let previousRight = askAiBox?.x ?? 0;
  for (const [testId, label] of buttons) {
    const button = filterBar.getByTestId(testId);
    await expect(button).toHaveText(label);
    const box = await button.boundingBox();
    expect(box?.x ?? 0).toBeGreaterThan(previousRight);
    expect(Math.abs((box?.y ?? 0) - (askAiBox?.y ?? 0))).toBeLessThan(4);
    previousRight = (box?.x ?? 0) + (box?.width ?? 0);
  }
  await expect(page.getByTestId('drive-filter-menu')).toHaveCount(0);

  await page.getByTestId('drive-ask-ai').click();
  await expect(page.locator('[data-ask-ai-calls="1"]')).toHaveCount(1);

  // Recent offers only Source; Shared with me adds its scope switcher.
  const views = page.getByRole('navigation', { name: 'Drive views' });
  await views.getByRole('button', { name: 'Recent' }).click();
  await expect(filterBar.getByTestId('drive-filter-source')).toBeVisible();
  for (const testId of [
    'drive-filter-type',
    'drive-filter-people',
    'drive-filter-modified',
    'drive-filter-tags',
  ]) {
    await expect(filterBar.getByTestId(testId)).toHaveCount(0);
  }
  await views.getByRole('button', { name: 'Shared with me' }).click();
  await expect(
    page.getByRole('radiogroup', { name: 'Share source' })
  ).toBeVisible();
  for (const [testId] of buttons) {
    await expect(filterBar.getByTestId(testId)).toBeVisible();
  }
  await views.getByRole('button', { name: 'My Drive' }).click();
  await expect(
    page.getByRole('radiogroup', { name: 'Share source' })
  ).toHaveCount(0);
});

test('desktop filter buttons open their own menus: Type, People, Modified, Source, Clear all', async ({
  page,
}) => {
  await page.setViewportSize({ width: 1440, height: 900 });
  await page.goto(FIXTURE_URL);

  const typeFilter = page.getByTestId('drive-filter-type');
  await expect(typeFilter).toBeVisible({ timeout: 15_000 });

  // Type: check rows, more than one at a time, with Only. The menu stays
  // open while rows are checked.
  await typeFilter.getByRole('button').click();
  await page.getByRole('menuitemcheckbox', { name: 'PDFs' }).click();
  await expect(typeFilter).toContainText('PDFs');
  await page.getByRole('menuitemcheckbox', { name: 'Markdown' }).click();
  await expect(typeFilter).toContainText('+1');
  await page.keyboard.press('Escape');
  await expect(page.getByRole('menu')).toHaveCount(0);
  await expect(
    page.getByRole('row', { name: /Employee Handbook\.pdf/ })
  ).toBeVisible();
  await expect(
    page.getByRole('row', { name: /Q3 Operating Plan\.md/ })
  ).toBeVisible();
  await typeFilter.getByRole('button').first().click();
  await page.getByRole('menuitemcheckbox', { name: 'Markdown' }).hover();
  await page.getByRole('button', { name: 'Select only Markdown' }).click();
  await expect(typeFilter).toContainText('Markdown');
  await expect(typeFilter).not.toContainText('PDFs');
  await page.keyboard.press('Escape');
  await expect(page.getByRole('menu')).toHaveCount(0);
  await expect(
    page.getByRole('row', { name: /Employee Handbook\.pdf/ })
  ).toHaveCount(0);
  await expect(
    page.getByRole('row', { name: /Q3 Operating Plan\.md/ })
  ).toBeVisible();

  // The pill's ✕ clears the filter and keeps the keyboard on the button.
  await page.getByRole('button', { name: 'Remove Type filter' }).click();
  await expect(typeFilter).toHaveText('Type');
  await expect(typeFilter.getByRole('button')).toBeFocused();

  // People: the searchable people picker with its presets.
  const people = page.getByTestId('drive-filter-people');
  await people.getByRole('button').click();
  await expect(page.getByPlaceholder('Search people or agents…')).toBeFocused();
  await page.getByRole('option', { name: /My agents/ }).click();
  // The first pick turns the button into the active pill while the menu
  // stays open: the menu stays under it and Escape returns to it.
  await expect(people).toContainText('My agents');
  const peopleBox = await people.boundingBox();
  const peopleMenuBox = await page.getByRole('menu').boundingBox();
  expect(Math.abs((peopleMenuBox?.x ?? 0) - (peopleBox?.x ?? 0))).toBeLessThan(
    12
  );
  await page.keyboard.press('Escape');
  await expect(page.getByRole('menu')).toHaveCount(0);
  await expect(people.getByRole('button').first()).toBeFocused();
  await expect(
    page.getByRole('row', { name: /Daily Research Digest\.md/ })
  ).toBeVisible();
  await expect(
    page.getByRole('row', { name: /Q3 Operating Plan\.md/ })
  ).toHaveCount(0);
  await page.getByRole('button', { name: 'Remove People filter' }).click();
  await expect(people).toHaveText('People');
  await expect(
    page.getByRole('row', { name: /Q3 Operating Plan\.md/ })
  ).toBeVisible();

  // Modified: one choice, which closes the menu.
  const modified = page.getByTestId('drive-filter-modified');
  await modified.getByRole('button').click();
  await page.getByRole('menuitemradio', { name: 'Today' }).click();
  await expect(page.getByRole('menu')).toHaveCount(0);
  await expect(modified).toContainText('Today');
  await expect(
    page.getByRole('row', { name: /Q3 Operating Plan\.md/ })
  ).toBeVisible();

  // Source: picking the source already shown keeps the other filters.
  await page.getByRole('button', { name: 'Remove Modified filter' }).click();
  const source = page.getByTestId('drive-filter-source');
  await source.getByRole('button').click();
  await page.getByRole('menuitemradio', { name: 'All files' }).click();
  await expect(source).toContainText('All files');
  await modified.getByRole('button').click();
  await page.getByRole('menuitemradio', { name: 'Today' }).click();
  await source.getByRole('button').first().click();
  await page.getByRole('menuitemradio', { name: 'All files' }).click();
  await expect(source).toContainText('All files');
  await expect(modified).toContainText('Today');

  // Clear all resets every button.
  await page.getByRole('button', { name: 'Clear all' }).click();
  await expect(modified).toHaveText('Modified');
  await expect(source).toHaveText('Source');
  await expect(page.getByRole('button', { name: 'Clear all' })).toHaveCount(0);
});

test('desktop filter buttons work from the keyboard and the f hotkey', async ({
  page,
}) => {
  await page.setViewportSize({ width: 1440, height: 900 });
  await page.goto(FIXTURE_URL);

  const modified = page.getByTestId('drive-filter-modified');
  const trigger = modified.getByRole('button');
  await expect(trigger).toBeVisible({ timeout: 15_000 });
  await trigger.focus();
  await page.keyboard.press('Enter');
  await expect(page.getByRole('menu')).toBeVisible();
  await page.keyboard.press('Escape');
  await expect(page.getByRole('menu')).toHaveCount(0);
  await expect(trigger).toBeFocused();

  // Tags opens with the keyboard in its search; typing narrows the list.
  const tags = page.getByTestId('drive-filter-tags').getByRole('button');
  await tags.focus();
  await page.keyboard.press('Enter');
  const search = page.getByPlaceholder('Search tags…');
  await expect(search).toBeFocused();
  await page.keyboard.type('laun');
  await expect(page.getByRole('option')).toHaveCount(1);
  await page.keyboard.press('Escape');
  await expect(page.getByRole('menu')).toHaveCount(0);
  await expect(tags).toBeFocused();
  // Reopening starts from an empty search.
  await page.keyboard.press('Enter');
  await expect(search).toBeFocused();
  await expect(search).toHaveValue('');
  await expect(page.getByRole('option')).not.toHaveCount(1);
  await page.keyboard.press('Escape');
  await expect(tags).toBeFocused();

  // The filter hotkey opens the first filter's menu.
  await page.getByRole('row', { name: /Q3 Operating Plan\.md/ }).click();
  await page.keyboard.press('f');
  await expect(
    page.getByRole('menuitemcheckbox', { name: /PDFs/ })
  ).toBeVisible();
  await page.keyboard.press('Escape');
});

test('desktop Tags filter keeps its menu and pill to their width with a long tag name', async ({
  page,
}) => {
  await page.setViewportSize({ width: 1440, height: 900 });
  await page.goto(FIXTURE_URL);

  const tags = page.getByTestId('drive-filter-tags');
  await expect(tags).toBeVisible({ timeout: 15_000 });
  await tags.getByRole('button').click();
  const longTag = page.getByRole('option', { name: /Quarterly planning/ });
  await expect(longTag).toBeVisible();
  // The tag list keeps its fixed width; the long name truncates in its row.
  const listBox = await page.getByRole('listbox').boundingBox();
  expect(listBox?.width ?? 0).toBeLessThanOrEqual(270);
  const menuBox = await page.getByRole('menu').boundingBox();
  expect(menuBox?.width ?? 0).toBeLessThanOrEqual(270);
  await longTag.click();
  await page.keyboard.press('Escape');
  await expect(page.getByRole('menu')).toHaveCount(0);

  await expect(tags).toContainText('Quarterly planning');
  const pillBox = await tags.boundingBox();
  expect(pillBox?.width ?? 0).toBeLessThanOrEqual(260);

  // The pill's value reopens the same searchable tag picker.
  await tags.getByRole('button').first().click();
  const launch = page.getByRole('option', { name: 'Launch' });
  await expect(launch).toBeVisible();

  // Only swaps the sole tag in one step: the pill stays mounted and its
  // picker stays open.
  await tags.evaluate((element) => {
    element.dataset.mark = 'kept';
  });
  await launch.hover();
  await launch.getByRole('button', { name: 'Only' }).click();
  await expect(tags).toContainText('Launch');
  await expect(tags).not.toContainText('Quarterly planning');
  await expect(tags).toHaveAttribute('data-mark', 'kept');
  await expect(launch).toBeVisible();
  await page.keyboard.press('Escape');
});

test('desktop Shared with me groups Direct vs Team & Channels with provenance badges and filters', async ({
  page,
}) => {
  await page.setViewportSize({ width: 1440, height: 900 });
  await page.goto(FIXTURE_URL);

  await page
    .getByRole('navigation', { name: 'Drive views' })
    .getByRole('button', { name: 'Shared with me' })
    .click();

  // Default "All" scope lists Shared directly and Team & Channels sections,
  // each from its own paged query, with badges.
  const directSection = page.locator('[data-drive-shared-section="direct"]');
  const teamSection = page.locator(
    '[data-drive-shared-section="team_or_channel"]'
  );
  await expect(directSection).toBeVisible();
  await expect(teamSection).toBeVisible();
  await expect(directSection.getByText('Board Review Memo.md')).toBeVisible();
  await expect(directSection.getByText('1:1 Feedback Notes.md')).toHaveCount(0);

  // Each section pages on its own: only Shared directly has more, and its
  // Load more adds the next page to that section without moving the other.
  await expect(
    teamSection.getByRole('button', { name: /Load more/ })
  ).toHaveCount(0);
  const teamRowsBefore = await teamSection.getByRole('row').count();
  await directSection
    .getByRole('button', { name: 'Load more in Shared directly' })
    .click();
  await expect(directSection.getByText('1:1 Feedback Notes.md')).toBeVisible();
  await expect(
    directSection.getByRole('button', { name: /Load more/ })
  ).toHaveCount(0);
  await expect(teamSection.getByRole('row')).toHaveCount(teamRowsBefore);
  await expect(
    page.getByRole('button', { name: 'Load more', exact: true })
  ).toHaveCount(0);
  await expect(
    directSection.locator('[data-share-provenance="direct"]')
  ).toBeVisible();
  // A direct message and a group chat keep their rows and sections but show
  // no chip, and no Shared placeholder in its place.
  const dmRow = directSection.getByRole('row', {
    name: /1:1 Feedback Notes\.md/,
  });
  const groupChatRow = teamSection.getByRole('row', {
    name: /Offsite Agenda\.md/,
  });
  for (const row of [dmRow, groupChatRow]) {
    await expect(row).toBeVisible();
    await expect(row.locator('[data-share-provenance]')).toHaveCount(0);
    await expect(row.getByText('Shared', { exact: true })).toHaveCount(0);
  }
  // Section headers carry only their title and count.
  await expect(
    directSection.getByRole('button', { name: /^Shared directly\s*2$/ })
  ).toBeVisible();
  await expect(
    teamSection.getByRole('button', { name: /^Team & Channels\s*\d+$/ })
  ).toBeVisible();

  await expect(teamSection.getByText('API Migration Plan.md')).toBeVisible();
  await expect(teamSection.getByText('Partner SLA Terms.pdf')).toBeVisible();
  await expect(
    teamSection.locator('[data-share-provenance="channel"]', {
      hasText: 'engineering',
    })
  ).toBeVisible();
  await expect(
    teamSection.locator('[data-share-provenance="team"]', {
      hasText: 'Acme Core',
    })
  ).toBeVisible();

  // Switch to "Shared directly" tab -> only direct & DM items remain.
  const scopeTabs = page.getByRole('radiogroup', { name: 'Share source' });
  await scopeTabs.getByText('Shared directly', { exact: true }).click();
  await expect(
    page.getByRole('row', { name: /Board Review Memo\.md/ })
  ).toBeVisible();
  await expect(
    page.getByRole('row', { name: /1:1 Feedback Notes\.md/ })
  ).toBeVisible();
  await expect(
    page.getByRole('row', { name: /API Migration Plan\.md/ })
  ).toHaveCount(0);
  await expect(
    page.getByRole('row', { name: /Offsite Agenda\.md/ })
  ).toHaveCount(0);

  // Switch to "Team & Channels" tab -> only channel & team items (including shared folder) remain.
  await scopeTabs.getByText('Team & Channels', { exact: true }).click();
  await expect(
    page.getByRole('row', { name: /API Migration Plan\.md/ })
  ).toBeVisible();
  await expect(
    page.locator('[data-drive-row-id="folder-partner"]')
  ).toBeVisible();
  await expect(
    page.getByRole('row', { name: /Offsite Agenda\.md/ })
  ).toBeVisible();
  await expect(
    page.getByRole('row', { name: /Board Review Memo\.md/ })
  ).toHaveCount(0);
  await expect(
    page.getByRole('row', { name: /1:1 Feedback Notes\.md/ })
  ).toHaveCount(0);
});

test('desktop Shared with me Grid shows channel and team chips, none for a direct message or group chat', async ({
  page,
}) => {
  await page.setViewportSize({ width: 1440, height: 900 });
  await page.goto(FIXTURE_URL);
  await page
    .getByRole('navigation', { name: 'Drive views' })
    .getByRole('button', { name: 'Shared with me' })
    .click();
  await page.getByRole('button', { name: 'Grid' }).click();

  const directSection = page.locator(
    '[data-drive-shared-grid-section="direct"]'
  );
  const teamSection = page.locator(
    '[data-drive-shared-grid-section="team_or_channel"]'
  );
  await directSection
    .getByRole('button', { name: 'Load more in Shared directly' })
    .click();

  const card = (id: string) => page.locator(`[data-drive-card-id="${id}"]`);
  await expect(
    card('doc-shared-direct').locator('[data-share-provenance="direct"]')
  ).toBeVisible();
  await expect(
    card('doc-shared-channel').locator('[data-share-provenance="channel"]')
  ).toHaveText('engineering');
  await expect(
    card('doc-shared-sla').locator('[data-share-provenance="team"]')
  ).toHaveText('Acme Core');
  for (const id of ['doc-shared-dm', 'doc-shared-group-chat']) {
    await expect(card(id)).toBeVisible();
    await expect(card(id).locator('[data-share-provenance]')).toHaveCount(0);
    await expect(card(id).getByText('Shared', { exact: true })).toHaveCount(0);
  }
  await expect(
    directSection.getByRole('button', { name: /^Shared directly\s*2$/ })
  ).toBeVisible();
  await expect(
    teamSection.getByRole('button', { name: /^Team & Channels\s*\d+$/ })
  ).toBeVisible();
});

test('desktop Shared with me keeps a section whose read failed, with its own Try again', async ({
  page,
}) => {
  await page.setViewportSize({ width: 1440, height: 900 });
  await page.goto(`${FIXTURE_URL}?sharedFail`);
  await page
    .getByRole('navigation', { name: 'Drive views' })
    .getByRole('button', { name: 'Shared with me' })
    .click();

  const directSection = page.locator('[data-drive-shared-section="direct"]');
  const teamSection = page.locator(
    '[data-drive-shared-section="team_or_channel"]'
  );
  // The failed section has no rows, yet stays with its error and Try again.
  await expect(teamSection.getByText('API Migration Plan.md')).toBeVisible();
  await expect(directSection.getByRole('alert')).toContainText(
    'This section couldn’t be loaded.'
  );
  await expect(directSection.getByText('Board Review Memo.md')).toHaveCount(0);

  await directSection
    .getByRole('button', { name: 'Try again loading Shared directly' })
    .click();
  await expect(directSection.getByText('Board Review Memo.md')).toBeVisible();
  await expect(directSection.getByRole('alert')).toHaveCount(0);
});

test('desktop folder header: Back goes up one level with the shell Back control, and Share shares the open folder', async ({
  page,
  context,
}) => {
  // Share's dialog warms its roster on hover; no service is reachable here.
  await page.route('https://**', (route) => route.abort());
  await context.grantPermissions(['clipboard-read', 'clipboard-write']);
  await page.setViewportSize({ width: 1440, height: 900 });
  await page.goto(`${FIXTURE_URL}?signedIn&backReference`);
  const row = (id: string) => page.locator(`[data-drive-row-id="${id}"]`);
  const share = page.getByRole('button', { name: 'Share', exact: true });
  const copyLink = page.getByRole('button', { name: 'Copy Share Link' });
  const crumbs = page.getByRole('navigation', { name: 'Folders' });

  // My Drive itself has no folder to share or level to go up from.
  await expect(row('folder-product')).toBeVisible({ timeout: 15_000 });
  await expect(share).toHaveCount(0);
  await expect(crumbs).toHaveCount(0);

  // Depth 1: Back returns to My Drive, and looks like the shell's Back.
  await row('folder-product').click();
  const upToMyDrive = crumbs.getByRole('button', { name: 'Up to My Drive' });
  await expect(upToMyDrive).toBeVisible();
  await expect(share).toBeVisible();
  await expect(share).toContainText('Share');
  const reference = page
    .getByTestId('split-back-reference')
    .getByRole('button');
  expect(await backControlStyle(page, upToMyDrive)).toEqual(
    await backControlStyle(page, reference)
  );

  // Share and Copy Share Link act on the open folder.
  await share.hover();
  await expect(page.getByRole('tooltip')).toHaveText('Share folder');
  await share.click();
  expect(await shareCalls(page)).toEqual([['folder-product']]);
  await copyLink.click();
  await expect(copyLink.locator('[data-copy-feedback]')).toHaveCount(1);
  expect(await page.evaluate(() => navigator.clipboard.readText())).toMatch(
    /\/app\/project\/folder-product$/
  );

  // Depth 2: Back returns to the parent folder, not to My Drive. Each
  // folder gets its own Copy button, so Product's check stays behind
  // however soon the next folder opens.
  const productCopy = await copyLink.elementHandle();
  await row('folder-specs').click();
  await expect(row('folder-q3')).toBeVisible();
  expect(await productCopy?.evaluate((el) => el.isConnected)).toBe(false);
  await expect(copyLink.locator('[data-copy-feedback]')).toHaveCount(0);
  await crumbs.getByRole('button', { name: 'Up to Product' }).click();
  await expect(row('folder-specs')).toBeVisible();

  await upToMyDrive.click();
  await expect(row('folder-engineering')).toBeVisible();
  await expect(share).toHaveCount(0);
  await row('folder-product').click();

  // Depth 4 collapses the middle crumbs; Back still goes up one level.
  await row('folder-specs').click();
  await row('folder-q3').click();
  await row('folder-q3-assets').click();
  await expect(
    crumbs.getByRole('button', { name: 'Show parent folders' })
  ).toBeVisible();
  const upToQ3 = crumbs.getByRole('button', { name: 'Up to Q3 Launch' });
  expect(await backControlStyle(page, upToQ3)).toEqual(
    await backControlStyle(page, reference)
  );
  await share.click();
  expect((await shareCalls(page)).at(-1)).toEqual(['folder-q3-assets']);
  await upToQ3.click();
  await expect(row('folder-q3-assets')).toBeVisible();
  await expect(
    crumbs.getByRole('button', { name: 'Up to Specs' })
  ).toBeVisible();
});

test('desktop Share stays in a shared folder header, and a 500px pane keeps it as an icon', async ({
  page,
}) => {
  await page.route('https://**', (route) => route.abort());
  await page.setViewportSize({ width: 1440, height: 900 });
  await page.goto(`${FIXTURE_URL}?signedIn`);
  const row = (id: string) => page.locator(`[data-drive-row-id="${id}"]`);
  const share = page.getByRole('button', { name: 'Share', exact: true });
  await expect(row('folder-product')).toBeVisible({ timeout: 15_000 });

  // A folder shared with the viewer, who can't edit it, still offers Share:
  // its dialog decides what this viewer may change.
  await page
    .getByRole('navigation', { name: 'Drive views' })
    .getByRole('button', { name: 'Shared with me' })
    .click();
  await row('folder-partner')
    .getByText('Partner Portal', { exact: true })
    .click();
  await expect(row('doc-shared-sla')).toBeVisible();
  await page
    .getByRole('navigation', { name: 'Folders' })
    .getByRole('button', { name: 'More actions', exact: true })
    .click();
  await expect(page.getByRole('menuitem', { name: 'Share' })).toBeVisible();
  await expect(
    page.getByRole('menuitem', { name: 'New subfolder' })
  ).toHaveCount(0);
  await page.keyboard.press('Escape');
  await share.click();
  expect(await shareCalls(page)).toEqual([['folder-partner']]);

  // Narrow: Share drops its label before List, Grid and Sort leave, then
  // Copy Share Link, then the middle breadcrumbs, and New, Search, Share and
  // Back stay inside the header at every width, with a short and a long
  // breadcrumb trail.
  // Reads the header once layout has settled: each control is checked
  // against every clipping box around it (the actions scroller, the
  // title, the row), on both edges.
  const header = (folder: string, parent: string) =>
    page.evaluate(
      async ({ folder, parent }) => {
        await new Promise((done) =>
          requestAnimationFrame(() => requestAnimationFrame(done))
        );
        const button = (name: string) =>
          document.querySelector<HTMLElement>(`button[aria-label="${name}"]`);
        const shareButton = button('Share');
        // The header row holds both the breadcrumbs and the actions.
        let top = shareButton?.parentElement ?? null;
        while (top && !top.querySelector('nav[aria-label="Folders"]'))
          top = top.parentElement;
        const copy = button('Copy Share Link');
        const clipped: string[] = [];
        for (const name of [
          'Share',
          `New file or folder in ${folder}`,
          'Search Drive',
          `Up to ${parent}`,
          ...(copy ? ['Copy Share Link'] : []),
        ]) {
          const control = button(name);
          if (!control) {
            clipped.push(`${name}: missing`);
            continue;
          }
          const box = control.getBoundingClientRect();
          for (let el = control.parentElement; el; el = el.parentElement) {
            const style = getComputedStyle(el);
            if (style.overflowX !== 'visible') {
              const clip = el.getBoundingClientRect();
              if (box.left < clip.left - 0.5 || box.right > clip.right + 0.5)
                clipped.push(`${name}: outside ${el.className}`);
              if (el.scrollWidth > el.clientWidth + 1)
                clipped.push(`${name}: ${el.className} overflows`);
            }
            if (el === top) break;
          }
        }
        const label = shareButton?.querySelector('[data-header-action-label]');
        return {
          clipped,
          copy: !!copy,
          // Compact keeps only My Drive and the open folder.
          crumbsCompact: ![
            ...(top?.querySelectorAll('nav[aria-label="Folders"] button') ??
              []),
          ].some((crumb) => crumb.textContent?.trim() === parent),
          // Every control in the trail, by its text or its name.
          crumbs: [
            ...(top?.querySelectorAll('nav[aria-label="Folders"] button') ??
              []),
          ].map(
            (crumb) =>
              crumb.textContent?.trim() || crumb.getAttribute('aria-label')
          ),
          shareLabel: !!label && getComputedStyle(label).display !== 'none',
          shareCollapsed: !!shareButton
            ?.closest('[class~="group/header-labels"]')
            ?.hasAttribute('data-labels-hidden'),
          viewOptions: !!button('List')?.checkVisibility(),
        };
      },
      { folder, parent }
    );
  // Above 720px the sidebar is docked beside the pane; at 720px and below it
  // overlays, so the pane takes the whole window.
  const sweep = async (folder: string, parent: string, from = 760) => {
    const seen = {
      shareCollapsedFirst: false,
      copyCollapsed: false,
      copyOnly: false,
      crumbsCompact: false,
    };
    // The trail at the narrowest width.
    let crumbs: Array<string | null | undefined> = [];
    for (let width = from; width >= 500; width -= 10) {
      await page.setViewportSize({ width, height: 800 });
      const at = `${folder} at ${width}px`;
      await expect
        .poll(async () => (await header(folder, parent)).clipped, {
          message: at,
        })
        .toEqual([]);
      const state = await header(folder, parent);
      crumbs = state.crumbs;
      if (!state.viewOptions) expect(state.shareLabel, at).toBe(false);
      if (state.viewOptions) expect(state.copy, at).toBe(true);
      if (state.crumbsCompact) expect(state.copy, at).toBe(false);
      if (state.shareCollapsed && state.viewOptions)
        seen.shareCollapsedFirst = true;
      if (!state.copy) seen.copyCollapsed = true;
      if (!state.copy && !state.crumbsCompact) seen.copyOnly = true;
      if (state.crumbsCompact) seen.crumbsCompact = true;
    }
    const overflows = await page.evaluate(
      () => document.documentElement.scrollWidth > window.innerWidth + 1
    );
    expect(overflows).toBe(false);
    return { ...seen, crumbs };
  };
  await page
    .getByRole('navigation', { name: 'Drive views' })
    .getByRole('button', { name: 'My Drive' })
    .click();
  await row('folder-product').click();
  await expect(share).toBeVisible();
  // Some width hides only Share's label, through Drive's own collapse step.
  expect((await sweep('Product', 'My Drive')).shareCollapsedFirst).toBe(true);
  await expect(share.locator('[data-header-action-label]')).toBeHidden();

  // Four levels deep, in a folder with a long name, Copy Share Link and
  // then the middle breadcrumbs give way before Share would leave the pane.
  await page.setViewportSize({ width: 1440, height: 900 });
  await row('folder-specs').click();
  await row('folder-q3').click();
  await row('folder-q3-assets').click();
  await expect(
    page.getByRole('button', { name: 'Up to Q3 Launch' })
  ).toBeVisible();
  // Some width hides only Copy Share Link; at 500px the trail is My Drive,
  // the parent-folders menu (which reaches every hidden folder) and the
  // open folder.
  expect(
    await sweep('Launch Assets and Partner Review Materials', 'Q3 Launch', 1200)
  ).toEqual({
    shareCollapsedFirst: expect.any(Boolean),
    copyCollapsed: true,
    copyOnly: true,
    crumbsCompact: true,
    crumbs: [
      'Up to Q3 Launch',
      'My Drive',
      'Show parent folders',
      'Launch Assets and Partner Review Materials',
      'More actions',
    ],
  });
  await page.getByRole('button', { name: 'Show parent folders' }).click();
  await expect(page.getByRole('menuitem')).toHaveText([
    'Product',
    'Specs',
    'Q3 Launch',
  ]);
  await page.keyboard.press('Escape');
  // With Copy Share Link gone, the folder's "…" menu still copies its link.
  await page
    .getByRole('navigation', { name: 'Folders' })
    .getByRole('button', { name: 'More actions', exact: true })
    .click();
  await page.getByRole('menuitem', { name: 'Copy Link' }).click();
  expect(await copyLinkCalls(page)).toEqual(['folder-q3-assets']);

  // Given room again, the same folder gets its trail and Copy back.
  await page.setViewportSize({ width: 1440, height: 900 });
  await expect(
    page.getByRole('button', { name: 'Copy Share Link' })
  ).toBeVisible();
  await expect(
    page
      .getByRole('navigation', { name: 'Folders' })
      .getByRole('button', { name: 'Specs', exact: true })
  ).toBeVisible();
});

test.describe('mobile phone width (390x844 touch)', () => {
  test.use({ hasTouch: true, isMobile: true });

  test('shows title, List/Grid toggle, folder breadcrumbs, search, filter drawer, and item action sheet', async ({
    page,
  }) => {
    await page.setViewportSize({ width: 390, height: 844 });
    await page.goto(`${FIXTURE_URL}?mobile=1`);

    // Title bar, scrollable Ask AI + quick-filter strip, and Browse/All files pills visible with zero overflow.
    await expect(page.getByRole('heading', { name: 'My Drive' })).toBeVisible();
    await expect(page.getByTestId('drive-mobile-filter-strip')).toBeVisible();
    await expect(page.getByTestId('drive-mobile-ask-ai')).toBeVisible();
    await expect(
      page.locator('[data-drive-mobile-row="folder-product"]')
    ).toBeVisible();

    const overflows = await page.evaluate(
      () => document.documentElement.scrollWidth > window.innerWidth + 1
    );
    expect(overflows).toBe(false);

    // Switch to Grid view on phone.
    await page.getByRole('button', { name: 'Grid' }).click();
    await expect(
      page.locator('[data-drive-mobile-card="folder-product"]')
    ).toBeVisible();
    await page.getByRole('button', { name: 'List' }).click();

    // Open item action sheet via ⋯ button and rename inline inside sheet.
    await page
      .getByRole('button', { name: 'More actions for Q3 Operating Plan.md' })
      .click();
    const sheet = page.getByRole('dialog', { name: 'Q3 Operating Plan.md' });
    await expect(sheet).toBeVisible();
    await sheet.getByRole('button', { name: 'Rename' }).click();
    const input = sheet.getByLabel('Rename Q3 Operating Plan.md');
    await expect(input).toBeVisible();
    await input.fill('Q3 Launch Plan.md');
    await sheet.getByRole('button', { name: 'Save' }).click();
    await expect(page.getByText('Q3 Launch Plan.md')).toBeVisible();

    // Drill into Product folder and verify touch breadcrumbs + filters work inside folders.
    await page.locator('[data-drive-mobile-row="folder-product"]').click();
    await expect(page.getByRole('heading', { name: 'Product' })).toBeVisible();
    await expect(
      page.getByRole('navigation', { name: 'Folders' }).getByText('My Drive')
    ).toBeVisible();
    await expect(
      page.getByRole('button', { name: 'Open file filters' })
    ).toBeVisible();
  });

  test('a rename saved from an earlier opening of the item sheet leaves a later one alone', async ({
    page,
  }) => {
    await page.setViewportSize({ width: 390, height: 844 });
    await page.goto(`${FIXTURE_URL}?mobile=1`);
    await page.evaluate(() => {
      window.holdDriveRenames = true;
    });
    const sheet = page.getByRole('dialog', { name: 'Q3 Operating Plan.md' });
    const input = sheet.getByLabel('Rename Q3 Operating Plan.md');
    const saveAs = async (name: string) => {
      await page
        .getByRole('button', { name: 'More actions for Q3 Operating Plan.md' })
        .click();
      await sheet.getByRole('button', { name: 'Rename' }).click();
      await input.fill(name);
      await sheet.getByRole('button', { name: 'Save' }).click();
      await expect(input).toBeDisabled();
    };

    // The first save is still running when the sheet is dismissed.
    await saveAs('Q3 First.md');
    await page.keyboard.press('Escape');
    await expect(sheet).toBeHidden();

    // A new opening of the sheet starts its own save.
    await saveAs('Q3 Second.md');

    // The first save ends: the second opening keeps its form, still saving.
    await page.evaluate(() => window.driveRenameReleases?.[0]?.());
    await expect(sheet).toBeVisible();
    await expect(input).toBeDisabled();

    // Its own save ends it.
    await page.evaluate(() => window.driveRenameReleases?.[1]?.());
    await expect(sheet).toBeHidden();
    await expect(page.getByText('Q3 Second.md')).toBeVisible();
  });

  test('Shared with me touch switcher filters Direct vs Team & Channels without overflow', async ({
    page,
  }) => {
    await page.setViewportSize({ width: 390, height: 844 });
    await page.goto(`${FIXTURE_URL}?mobile=1`);

    // Open mobile sidebar drawer and navigate to Shared with me.
    await page.getByRole('button', { name: 'Show sidebar' }).click();
    await page.getByRole('button', { name: 'Shared with me' }).click();

    await expect(
      page.getByRole('heading', { name: 'Shared with me' })
    ).toBeVisible();
    await expect(
      page.locator('[data-drive-mobile-shared-section="direct"]')
    ).toBeVisible();
    await expect(
      page.locator('[data-drive-mobile-shared-section="team_or_channel"]')
    ).toBeVisible();

    // Shared directly pages on its own, from a Load more inside its section.
    const mobileDirect = page.locator(
      '[data-drive-mobile-shared-section="direct"]'
    );
    await expect(mobileDirect.getByText('1:1 Feedback Notes.md')).toHaveCount(
      0
    );
    await mobileDirect
      .getByRole('button', { name: 'Load more in Shared directly' })
      .click();
    await expect(mobileDirect.getByText('1:1 Feedback Notes.md')).toBeVisible();
    await expect(
      page.getByRole('button', { name: 'Load more', exact: true })
    ).toHaveCount(0);
    for (const id of ['doc-shared-dm', 'doc-shared-group-chat']) {
      const row = page.locator(`[data-drive-mobile-row="${id}"]`);
      await expect(row).toBeVisible();
      await expect(row.locator('[data-share-provenance]')).toHaveCount(0);
      await expect(row.getByText('Shared', { exact: true })).toHaveCount(0);
    }
    await expect(
      page.locator(
        '[data-drive-mobile-row="doc-shared-channel"] [data-share-provenance="channel"]'
      )
    ).toBeVisible();

    const overflows = await page.evaluate(
      () => document.documentElement.scrollWidth > window.innerWidth + 1
    );
    expect(overflows).toBe(false);

    const mobileScopeTabs = page.getByRole('radiogroup', {
      name: 'Share source',
    });
    await mobileScopeTabs.getByText('Direct', { exact: true }).click();
    await expect(page.getByText('Board Review Memo.md')).toBeVisible();
    await expect(page.getByText('API Migration Plan.md')).toHaveCount(0);

    await mobileScopeTabs.getByText('Team & Channels', { exact: true }).click();
    await expect(page.getByText('API Migration Plan.md')).toBeVisible();
    await expect(page.getByText('Board Review Memo.md')).toHaveCount(0);
  });

  test('Shared with me touch Grid pages each section from its own Load more', async ({
    page,
  }) => {
    await page.setViewportSize({ width: 390, height: 844 });
    await page.goto(`${FIXTURE_URL}?mobile=1`);
    await page.getByRole('button', { name: 'Show sidebar' }).click();
    await page.getByRole('button', { name: 'Shared with me' }).click();
    await page.getByRole('button', { name: 'Grid' }).click();

    await expect(
      page.locator('[data-drive-mobile-card="doc-shared-direct"]')
    ).toBeVisible();
    await expect(
      page.locator('[data-drive-mobile-card="doc-shared-dm"]')
    ).toHaveCount(0);
    // No Load more for the whole list: it would page both sections at once.
    await expect(
      page.getByRole('button', { name: 'Load more', exact: true })
    ).toHaveCount(0);
    await page
      .getByRole('button', { name: 'Load more in Shared directly' })
      .click();
    await expect(
      page.locator('[data-drive-mobile-card="doc-shared-dm"]')
    ).toBeVisible();
    await expect(
      page.getByRole('button', { name: 'Load more in Shared directly' })
    ).toHaveCount(0);
  });

  test('folder header Back goes up one level with the shell Back control, and Share shares the folder', async ({
    page,
  }) => {
    await page.route('https://**', (route) => route.abort());
    await page.setViewportSize({ width: 390, height: 844 });
    await page.goto(`${FIXTURE_URL}?mobile=1&signedIn&backReference`);
    const row = (id: string) => page.locator(`[data-drive-mobile-row="${id}"]`);
    const share = page.getByRole('button', { name: 'Share', exact: true });

    await expect(row('folder-product')).toBeVisible({ timeout: 15_000 });
    await expect(share).toHaveCount(0);

    await row('folder-product').click();
    await expect(page.getByRole('heading', { name: 'Product' })).toBeVisible();
    const upToMyDrive = page.getByRole('button', { name: 'Up to My Drive' });
    const reference = page
      .getByTestId('split-back-reference')
      .getByRole('button');
    expect(await backControlStyle(page, upToMyDrive)).toEqual(
      await backControlStyle(page, reference)
    );

    // Icon only, with Copy link left to the folder's own sheet.
    await expect(share).toBeVisible();
    await expect(share.locator('[data-header-action-label]')).toBeHidden();
    await expect(
      page.getByRole('button', { name: 'Copy Share Link' })
    ).toHaveCount(0);
    await share.click();
    expect(await shareCalls(page)).toEqual([['folder-product']]);

    await row('folder-specs').click();
    await expect(page.getByRole('heading', { name: 'Specs' })).toBeVisible();
    await page.getByRole('button', { name: 'Up to Product' }).click();
    await expect(page.getByRole('heading', { name: 'Product' })).toBeVisible();
    await upToMyDrive.click();
    await expect(page.getByRole('heading', { name: 'My Drive' })).toBeVisible();
    await expect(share).toHaveCount(0);

    const overflows = await page.evaluate(
      () => document.documentElement.scrollWidth > window.innerWidth + 1
    );
    expect(overflows).toBe(false);
  });
});
