import { expect, type Locator, test } from '@playwright/test';

const FIXTURE = '/src/features/block-md/browser-test/pr-pill.html';
const TITLE = 'fix(tasks): keep the selected view when the list refreshes';

/** The title's width left visible by the pill's clipping ancestors and the screen. */
function visibleTitleWidth(title: Locator): Promise<number> {
  return title.evaluate((element) => {
    const rect = element.getBoundingClientRect();
    let right = Math.min(rect.right, document.documentElement.clientWidth);
    let node: Element | null = element;
    while (node && node.tagName !== 'BUTTON') {
      if (getComputedStyle(node).overflowX === 'hidden') {
        right = Math.min(right, node.getBoundingClientRect().right);
      }
      node = node.parentElement;
    }
    return right - rect.left;
  });
}

test('a pull request pill gives its title the room it has', async ({
  page,
}, testInfo) => {
  await page.goto(FIXTURE);
  const pill = page.getByRole('button', { name: /^Open pull request/ });
  await expect(pill).toBeVisible({ timeout: 30_000 });
  const title = pill.getByText(TITLE, { exact: true });

  if (testInfo.project.name === 'phone') {
    expect(await visibleTitleWidth(title)).toBeGreaterThan(150);
    return;
  }

  const clipped = await pill.evaluate((element) =>
    [...element.querySelectorAll('span')].some(
      (span) => span.scrollWidth > span.clientWidth + 1
    )
  );
  expect(clipped).toBe(false);
  expect(await visibleTitleWidth(title)).toBeGreaterThan(300);
});
