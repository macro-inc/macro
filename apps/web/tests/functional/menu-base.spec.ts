import { expect, type Locator, type Page, test } from '@playwright/test';

const fixture = '/tests/functional/menu-base/index.html';

const color = (locator: Locator) =>
  locator.evaluate((element) => getComputedStyle(element).color);

async function openFixture(page: Page, theme: string) {
  await page.routeWebSocket('**', (socket) => socket.close());
  await page.route('https://**', (route) => route.abort());
  await page.goto(`${fixture}?theme=${encodeURIComponent(theme)}`);
  const swatch = (id: string) => color(page.getByTestId(id));
  const colors = {
    ink: await swatch('ink'),
    muted: await swatch('ink-muted'),
    failure: await swatch('failure-ink'),
    success: await swatch('success'),
    accent: await swatch('accent'),
  };
  expect(new Set(Object.values(colors)).size).toBe(5);
  return colors;
}

for (const theme of ['Macro Dark', 'Macro Light']) {
  test.describe(theme, () => {
    test('menu options rest at the muted ink and turn full ink when highlighted, selected or checked', async ({
      page,
    }) => {
      const c = await openFixture(page, theme);

      // Select: the selected option is full ink; the others rest muted until
      // hovered.
      await page.getByRole('button', { name: /Group by/ }).click();
      const status = page.getByRole('option', { name: 'Status' });
      const dueDate = page.getByRole('option', { name: 'Due date' });
      const assignee = page.getByRole('option', { name: 'Assignee' });
      await page.mouse.move(0, 0);
      await expect.poll(() => color(dueDate)).toBe(c.muted);
      await expect.poll(() => color(assignee)).toBe(c.muted);
      await expect.poll(() => color(status)).toBe(c.ink);
      await dueDate.hover();
      await expect.poll(() => color(dueDate)).toBe(c.ink);
      await expect.poll(() => color(assignee)).toBe(c.muted);
      await page.keyboard.press('Escape');

      // Dropdown, opened from the keyboard so its first row is highlighted.
      await page.mouse.move(0, 0);
      await page.getByRole('button', { name: 'Actions' }).focus();
      await page.keyboard.press('Enter');
      const rename = page.getByRole('menuitem', { name: 'Rename' });
      const duplicate = page.getByRole('menuitem', { name: 'Duplicate' });
      const subtasks = page.getByRole('menuitemcheckbox', {
        name: 'Show subtasks',
      });
      const archive = page.getByRole('menuitem', { name: 'Archive' });
      const markDone = page.getByRole('menuitem', { name: 'Mark done' });
      const remove = page.getByRole('menuitem', { name: 'Delete' });
      await expect(rename).toHaveAttribute('data-highlighted', '');
      await expect.poll(() => color(rename)).toBe(c.ink);
      // An icon that asks for the muted ink follows its row.
      await expect
        .poll(() => color(page.getByTestId('muted-icon')))
        .toBe(c.ink);
      await expect.poll(() => color(duplicate)).toBe(c.muted);
      // An icon with its own colour keeps it.
      expect(await color(page.getByTestId('accent-icon'))).toBe(c.accent);
      // Checked is full ink at rest.
      await expect.poll(() => color(subtasks)).toBe(c.ink);
      // A disabled row keeps its own dimming and is not highlighted on hover.
      await archive.hover();
      await expect(archive).not.toHaveAttribute('data-highlighted', '');
      expect(
        await archive.evaluate((element) => getComputedStyle(element).opacity)
      ).toBe('0.5');
      await expect.poll(() => color(archive)).toBe(c.muted);
      // A caller's own colour replaces the rest colour.
      await page.mouse.move(0, 0);
      await expect.poll(() => color(markDone)).toBe(c.success);
      // A destructive row keeps its colour at rest and highlighted.
      await expect.poll(() => color(remove)).toBe(c.failure);
      await remove.hover();
      await expect(remove).toHaveAttribute('data-highlighted', '');
      await expect.poll(() => color(remove)).toBe(c.failure);
      await page.keyboard.press('Escape');

      // A row's context menu.
      await page.getByText('Task row').click({ button: 'right' });
      const copyLink = page.getByRole('menuitem', { name: 'Copy link' });
      const pin = page.getByRole('menuitemcheckbox', { name: 'Pin' });
      const deleteTask = page.getByRole('menuitem', { name: 'Delete task' });
      await expect(copyLink).toBeVisible();
      await page.mouse.move(0, 0);
      await expect.poll(() => color(copyLink)).toBe(c.muted);
      await expect.poll(() => color(pin)).toBe(c.ink);
      await expect.poll(() => color(deleteTask)).toBe(c.failure);
      await copyLink.hover();
      await expect.poll(() => color(copyLink)).toBe(c.ink);
      await deleteTask.hover();
      await expect.poll(() => color(deleteTask)).toBe(c.failure);
      await page.keyboard.press('Escape');

      // A combobox's suggestions.
      await page.getByRole('combobox', { name: 'Domains' }).click();
      const acme = page.getByRole('option', { name: /acme\.com/ });
      const globex = page.getByRole('option', { name: /globex\.example/ });
      await expect(acme).toBeVisible();
      await page.mouse.move(0, 0);
      await page.keyboard.press('ArrowDown');
      const [highlighted, rest] =
        (await acme.getAttribute('data-highlighted')) !== null
          ? [acme, globex]
          : [globex, acme];
      await expect.poll(() => color(highlighted)).toBe(c.ink);
      await expect.poll(() => color(rest)).toBe(c.muted);
    });
  });
}

test('a select trigger is a Button by default and a form field with as', async ({
  page,
}) => {
  await openFixture(page, 'Macro Dark');
  const groupBy = page.getByRole('button', { name: /Group by/ });
  const sortBy = page.getByRole('button', { name: /Sort by/ });
  await expect(groupBy).toHaveAttribute('data-variant', 'secondary');
  await expect(sortBy).not.toHaveAttribute('data-variant');
  await expect(sortBy).not.toHaveAttribute('variant');
  await sortBy.click();
  await page.getByRole('option', { name: 'Assignee' }).click();
  await expect(sortBy).toHaveText('Assignee');
});

async function openMenu(page: Page, trigger: string, firstRow: string) {
  await page.getByRole('button', { name: trigger, exact: true }).click();
  await expect(
    page.getByRole('menuitem', { name: firstRow, exact: true })
  ).toBeVisible();
  // Measure after the menu's open animation, which scales it in.
  await page.waitForFunction(() =>
    document
      .getAnimations()
      .every((animation) => animation.playState !== 'running')
  );
  const menu = page.getByRole('menu');
  const remSize = await page.evaluate(() =>
    Number.parseFloat(getComputedStyle(document.documentElement).fontSize)
  );
  return { menu, remSize };
}

test('a dropdown caps at 20rem and scrolls its list between the pinned header and footer', async ({
  page,
}) => {
  await openFixture(page, 'Macro Dark');
  const { menu, remSize } = await openMenu(page, 'Columns', 'Column 1');
  const menuBox = await menu.boundingBox();
  expect(menuBox?.height ?? 0).toBeGreaterThan(10 * remSize);
  expect(menuBox?.height ?? 0).toBeLessThanOrEqual(20 * remSize + 0.5);

  // Scroll the list to its end: the last row comes into view and the header
  // and footer stay in the menu, outside the list.
  const list = await page
    .getByRole('menuitem', { name: 'Column 1', exact: true })
    .evaluate((item) => {
      let element = item.parentElement;
      while (element && element.scrollHeight <= element.clientHeight)
        element = element.parentElement;
      if (!element) return null;
      element.scrollTop = element.scrollHeight;
      const box = element.getBoundingClientRect();
      return { top: box.top, bottom: box.bottom };
    });
  expect(list).not.toBeNull();
  const last = page.getByRole('menuitem', { name: 'Column 30' });
  await expect(last).toBeInViewport();
  const search = page.getByRole('textbox', { name: 'Search columns' });
  const reset = page.getByRole('menuitem', { name: 'Reset' });
  await expect(search).toBeInViewport();
  await expect(reset).toBeInViewport();
  const searchBox = await search.boundingBox();
  const resetBox = await reset.boundingBox();
  expect((searchBox?.y ?? 0) + (searchBox?.height ?? 0)).toBeLessThanOrEqual(
    (list?.top ?? 0) + 0.5
  );
  expect(resetBox?.y ?? 0).toBeGreaterThanOrEqual((list?.bottom ?? 0) - 0.5);
  expect((resetBox?.y ?? 0) + (resetBox?.height ?? 0)).toBeLessThanOrEqual(
    (menuBox?.y ?? 0) + (menuBox?.height ?? 0) + 0.5
  );
});

test("a caller's max-h class replaces the dropdown's cap", async ({ page }) => {
  await openFixture(page, 'Macro Dark');
  const { menu, remSize } = await openMenu(page, 'Short columns', 'Column 1');
  const menuBox = await menu.boundingBox();
  expect(menuBox?.height ?? 0).toBeLessThanOrEqual(10 * remSize + 0.5);
  await expect(
    page.getByRole('menuitem', { name: 'Column 30' })
  ).not.toBeInViewport();
});
