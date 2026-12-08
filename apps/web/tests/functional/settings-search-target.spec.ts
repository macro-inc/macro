import { expect, type Page, test } from '@playwright/test';

const fixture = '/tests/functional/settings-search-target/index.html';

async function openFixture(page: Page, width: number, height: number) {
  await page.setViewportSize({ width, height });
  await page.routeWebSocket('**', (socket) => socket.close());
  await page.route('https://**', (route) => route.abort());
  await page.route('**/__macro_dev/**', (route) => route.abort());
  await page.goto(fixture);
}

test('keeps the focused add-domain input in view when an async skeleton above it collapses', async ({
  page,
}) => {
  await openFixture(page, 1280, 720);

  await page
    .getByRole('button', { name: 'Open blocked domains target' })
    .click();
  const input = page.getByLabel('Domain to block for the team');
  await expect(input).toBeFocused();
  await expect(input).toBeInViewport();

  await page
    .getByRole('button', { name: 'Collapse member access skeleton' })
    .click();
  await expect(page.getByTestId('member-access-skeleton')).toHaveCount(0);

  await expect(input).toBeFocused();
  await expect(input).toBeInViewport();
  await expect(
    page.locator('[data-settings-target="blocked-domains"] h2')
  ).toBeInViewport();
});

test('keeps the focused add-domain input in view when sections above and rows inside it grow', async ({
  page,
}) => {
  await openFixture(page, 1280, 560);

  await page
    .getByRole('button', { name: 'Open blocked domains target' })
    .click();
  const input = page.getByLabel('Domain to block for the team');
  await expect(input).toBeFocused();
  await expect(input).toBeInViewport();

  await page.getByRole('button', { name: 'Grow sections above input' }).click();
  await expect(page.getByTestId('member-access-list')).toBeVisible();

  await expect(input).toBeFocused();
  await expect(input).toBeInViewport();
});

test('stops re-scrolling and clears the target once the user scrolls', async ({
  page,
}) => {
  await openFixture(page, 1280, 720);

  await page
    .getByRole('button', { name: 'Open blocked domains target' })
    .click();
  const input = page.getByLabel('Domain to block for the team');
  await expect(input).toBeFocused();

  const scroller = page.locator('[data-settings-page]');
  const box = await scroller.boundingBox();
  expect(box).not.toBeNull();
  const initialTop = await scroller.evaluate((el) => el.scrollTop);
  await page.mouse.move(box!.x + box!.width / 2, box!.y + box!.height / 2);
  await page.mouse.wheel(0, 500);

  await expect(page.getByTestId('target-state')).toHaveText('cleared');
  await expect
    .poll(() => scroller.evaluate((el) => el.scrollTop))
    .toBeGreaterThan(initialTop);
  const scrolledTop = await scroller.evaluate(
    (el) =>
      new Promise<number>((resolve) => {
        let last = el.scrollTop;
        let stableFrames = 0;
        const check = () => {
          const current = el.scrollTop;
          if (current === last) {
            stableFrames += 1;
            if (stableFrames >= 3) {
              resolve(current);
              return;
            }
          } else {
            last = current;
            stableFrames = 0;
          }
          requestAnimationFrame(check);
        };
        requestAnimationFrame(check);
      })
  );
  expect(scrolledTop).toBeGreaterThan(initialTop);

  await page
    .getByRole('button', { name: 'Collapse member access skeleton' })
    .click();
  await expect(page.getByTestId('member-access-skeleton')).toHaveCount(0);

  const afterCollapseTop = await scroller.evaluate((el) => el.scrollTop);
  expect(afterCollapseTop).toBe(scrolledTop);
});

test('clears the target when superseded by a search result, after timeout, or on unmount', async ({
  page,
}) => {
  await page.clock.install();
  await openFixture(page, 1280, 720);

  await page
    .getByRole('button', { name: 'Open blocked domains target' })
    .click();
  const input = page.getByLabel('Domain to block for the team');
  await expect(input).toBeFocused();

  // Picking a search result while the reveal window is active wins.
  await page
    .getByRole('button', { name: 'Pick My blocked domains search hit' })
    .click();
  await expect(page.getByTestId('target-state')).toHaveText('cleared');
  await expect(
    page.locator('[data-settings-target="my-blocked-domains"]')
  ).toBeFocused();

  // Opening with a target again clears once the 4s reveal window ends,
  // and a later search result wins without reverting.
  await page
    .getByRole('button', { name: 'Open blocked domains target' })
    .click();
  await expect(input).toBeFocused();
  await page.clock.fastForward(4000);
  await expect(page.getByTestId('target-state')).toHaveText('cleared');

  await page
    .getByRole('button', { name: 'Pick Default stages search hit' })
    .click();
  const stages = page.locator(
    '[data-settings-target="default-stages-for-new-pipelines"]'
  );
  await expect(stages).toBeFocused();
  await expect(stages).toBeInViewport();

  // Unmounting the consuming page clears the target immediately.
  await page
    .getByRole('button', { name: 'Open blocked domains target' })
    .click();
  await expect(input).toBeFocused();
  await page.getByRole('button', { name: 'Unmount page' }).click();
  await expect(page.getByTestId('target-state')).toHaveText('cleared');
});

test('reopens on a retained search hit without cancelling an external target, while revealing a restored hit alone', async ({
  page,
}) => {
  await page.clock.install();
  await openFixture(page, 1280, 720);

  // Mounting with both a retained search result and a new external target must
  // reveal and focus the external target rather than letting the restored hit cancel it.
  await page
    .getByRole('button', {
      name: 'Reopen CRM with retained search hit and target',
    })
    .click();
  const input = page.getByLabel('Domain to block for the team');
  await expect(page.getByTestId('target-state')).toHaveText('blocked-domains');
  await expect(input).toBeFocused();
  await expect(input).toBeInViewport();

  // After the reveal window expires, the stale retained search hit must not take over.
  await page.clock.fastForward(4000);
  await expect(page.getByTestId('target-state')).toHaveText('cleared');
  await expect(input).toBeFocused();

  // Reopening with a retained search hit and no external target still reveals it on mount.
  await page
    .getByRole('button', { name: 'Reopen CRM with retained search hit only' })
    .click();
  const myBlocked = page.locator('[data-settings-target="my-blocked-domains"]');
  await expect(myBlocked).toBeFocused();
  await expect(myBlocked).toBeInViewport();

  // Picking a new search hit after mount still supersedes an unrevealed external target.
  await page
    .getByRole('button', { name: 'Open CRM pending blocked domains' })
    .click();
  await expect(page.getByTestId('target-state')).toHaveText('blocked-domains');
  await page
    .getByRole('button', { name: 'Pick Default stages search hit' })
    .click();
  const stages = page.locator(
    '[data-settings-target="default-stages-for-new-pipelines"]'
  );
  await expect(page.getByTestId('target-state')).toHaveText('cleared');
  await expect(stages).toBeFocused();
  await expect(stages).toBeInViewport();
});

test('clears an abandoned unrevealed target on unmount but preserves it across a keyed tab swap', async ({
  page,
}) => {
  await openFixture(page, 1280, 720);

  // Abandoning a page before its target appears must clear the pending request
  // so a later mount does not replay it.
  await page
    .getByRole('button', { name: 'Open CRM pending blocked domains' })
    .click();
  await expect(page.getByTestId('target-state')).toHaveText('blocked-domains');
  await page.getByRole('button', { name: 'Unmount page' }).click();
  await expect(page.getByTestId('target-state')).toHaveText('cleared');

  await page
    .getByRole('button', { name: 'Remount CRM with blocked domains' })
    .click();
  const input = page.getByLabel('Domain to block for the team');
  await expect(input).toBeVisible();
  await expect(input).not.toBeFocused();

  // Forwarding a target across a synchronous keyed tab swap must keep it alive
  // for the destination tab.
  await page.getByRole('button', { name: 'Open Account tab' }).click();
  await expect(
    page.getByRole('heading', { name: 'Account', exact: true })
  ).toBeVisible();
  await page
    .getByRole('button', { name: 'Forward blocked domains target to CRM' })
    .click();
  await expect(input).toBeFocused();
  await expect(input).toBeInViewport();
});

test('cancels a pending target if the user scrolls before its async section arrives', async ({
  page,
}) => {
  await openFixture(page, 1280, 720);

  await page
    .getByRole('button', { name: 'Open CRM pending blocked domains' })
    .click();
  await expect(page.getByTestId('target-state')).toHaveText('blocked-domains');
  const input = page.getByLabel('Domain to block for the team');
  await expect(input).toHaveCount(0);

  const scroller = page.locator('[data-settings-page]');
  const box = await scroller.boundingBox();
  expect(box).not.toBeNull();
  const initialTop = await scroller.evaluate((el) => el.scrollTop);
  await page.mouse.move(box!.x + box!.width / 2, box!.y + box!.height / 2);
  await page.mouse.wheel(0, 500);

  await expect(page.getByTestId('target-state')).toHaveText('cleared');
  await expect
    .poll(() => scroller.evaluate((el) => el.scrollTop))
    .toBeGreaterThan(initialTop);
  const scrolledTop = await scroller.evaluate(
    (el) =>
      new Promise<number>((resolve) => {
        let last = el.scrollTop;
        let stableFrames = 0;
        const check = () => {
          const current = el.scrollTop;
          if (current === last) {
            stableFrames += 1;
            if (stableFrames >= 3) {
              resolve(current);
              return;
            }
          } else {
            last = current;
            stableFrames = 0;
          }
          requestAnimationFrame(check);
        };
        requestAnimationFrame(check);
      })
  );

  // When the delayed section arrives afterwards, it must not steal scroll or focus.
  await page
    .getByRole('button', { name: 'Show blocked domains section' })
    .click();
  await expect(input).toBeVisible();
  await expect(input).not.toBeFocused();
  const afterMountTop = await scroller.evaluate((el) => el.scrollTop);
  expect(afterMountTop).toBe(scrolledTop);
});

test('keeps Escape working while a delayed target loads without stealing focus once it arrives', async ({
  page,
}) => {
  await openFixture(page, 1280, 720);

  // While the delayed section is still absent, the settings hotkey scope is active
  // (even without panel focus) so Escape runs the settings handler immediately.
  await page
    .getByRole('button', { name: 'Open CRM pending blocked domains' })
    .click();
  await expect(page.getByTestId('target-state')).toHaveText('blocked-domains');
  await expect(page.getByTestId('scope-active')).toHaveText('settings');
  await page.keyboard.press('Escape');
  await expect(page.getByTestId('escape-count')).toHaveText('1');
  await expect(page.getByTestId('target-state')).toHaveText('cleared');

  // If the user simply waits for the delayed section, it still scrolls into view,
  // focuses the add-domain input, and keeps input focus even if panel focus runs again.
  await page
    .getByRole('button', { name: 'Open CRM pending blocked domains' })
    .click();
  await page
    .getByRole('button', { name: 'Show blocked domains section' })
    .click();
  const input = page.getByLabel('Domain to block for the team');
  await expect(input).toBeFocused();
  await expect(input).toBeInViewport();
  await page.getByRole('button', { name: 'Run focusSettingsPanel' }).click();
  await expect(page.getByTestId('scope-active')).toHaveText('settings');
  await expect(input).toBeFocused();
});

test('cancels a pending target when the user navigates in the settings sidebar while it loads', async ({
  page,
}) => {
  await openFixture(page, 1280, 720);

  // Click into the sidebar search field and navigate with ArrowDown while the
  // delayed section is still absent.
  await page
    .getByRole('button', { name: 'Open CRM pending blocked domains' })
    .click();
  await expect(page.getByTestId('target-state')).toHaveText('blocked-domains');
  const input = page.getByLabel('Domain to block for the team');
  await expect(input).toHaveCount(0);

  const search = page.getByRole('searchbox', { name: 'Search settings' });
  await search.click();
  await expect(page.getByTestId('target-state')).toHaveText('cleared');
  await page.keyboard.press('ArrowDown');
  const navItem = page.getByRole('button', { name: 'CRM navigation item' });
  await expect(navItem).toBeFocused();

  // When the delayed section arrives afterwards, focus stays in the sidebar and
  // scrollTop does not jump.
  const scroller = page.locator('[data-settings-page]');
  const topBefore = await scroller.evaluate((el) => el.scrollTop);
  await page
    .getByRole('button', { name: 'Show blocked domains section' })
    .click();
  await expect(input).toBeVisible();
  await expect(navItem).toBeFocused();
  await expect(input).not.toBeFocused();
  expect(await scroller.evaluate((el) => el.scrollTop)).toBe(topBefore);

  // Keyboard-only navigation in the sidebar (without pointerdown) also cancels a pending target.
  await page
    .getByRole('button', { name: 'Open CRM pending blocked domains' })
    .click();
  await expect(page.getByTestId('target-state')).toHaveText('blocked-domains');
  await search.focus();
  await page.keyboard.press('ArrowDown');
  await expect(page.getByTestId('target-state')).toHaveText('cleared');
  await expect(navItem).toBeFocused();
  await page
    .getByRole('button', { name: 'Show blocked domains section' })
    .click();
  await expect(input).toBeVisible();
  await expect(navItem).toBeFocused();
  await expect(input).not.toBeFocused();
});

test('escapes out of the focused add-domain field to the panel and then closes settings, without affecting other fields', async ({
  page,
}) => {
  await openFixture(page, 1280, 720);

  // Reveal focuses the real DomainBlocklist add-domain input.
  await page
    .getByRole('button', { name: 'Open blocked domains target' })
    .click();
  const input = page.getByLabel('Domain to block for the team');
  await expect(input).toBeFocused();
  await expect(input).toBeInViewport();

  // First Escape leaves the add-domain input and focuses the settings panel.
  await page.keyboard.press('Escape');
  await expect(input).not.toBeFocused();
  await expect(page.locator('[data-settings-panel]')).toBeFocused();
  await expect(page.getByTestId('escape-count')).toHaveText('0');

  // Second Escape reaches the settings Escape handler and closes settings.
  await page.keyboard.press('Escape');
  await expect(page.getByTestId('escape-count')).toHaveText('1');

  // Ordinary settings text fields keep their existing behavior on Escape.
  await page
    .getByRole('button', { name: 'Remount CRM with blocked domains' })
    .click();
  const otherInput = page.getByLabel('Other settings text field');
  await otherInput.focus();
  await page.keyboard.press('Escape');
  await expect(otherInput).toBeFocused();
  await expect(page.getByTestId('escape-count')).toHaveText('1');

  // Outside a settings panel (e.g. CrmEmailPrivacyDialog), Escape in the domain
  // input leaves the event alone so the dialog closes normally.
  await page
    .getByRole('button', { name: 'Open standalone privacy dialog' })
    .click();
  const dialog = page.getByRole('dialog', {
    name: 'Standalone privacy dialog',
  });
  await expect(dialog).toBeVisible();
  const dialogInput = dialog.getByLabel('Domain to block for the team');
  await dialogInput.focus();
  await page.keyboard.press('Escape');
  await expect(dialog).toHaveCount(0);
});

test('stops tracking on Space scroll when a non-editable section is focused, but not while typing Space in an input', async ({
  page,
}) => {
  await openFixture(page, 1280, 720);

  // Typing Space in the focused add-domain text input does not cancel tracking.
  await page
    .getByRole('button', { name: 'Open blocked domains target' })
    .click();
  const input = page.getByLabel('Domain to block for the team');
  await expect(input).toBeFocused();
  await page.keyboard.press('Space');
  await expect(page.getByTestId('target-state')).toHaveText('blocked-domains');

  // Pressing Space while a non-editable section is focused scrolls the page,
  // clears the target, and prevents a later skeleton collapse from pulling scroll back.
  await page
    .getByRole('button', { name: 'Open blocked domains section target' })
    .click();
  const section = page.locator('[data-settings-target="blocked-domains"]');
  await expect(section).toBeFocused();
  const scroller = page.locator('[data-settings-page]');
  const initialTop = await scroller.evaluate((el) => el.scrollTop);

  await page.keyboard.press('Space');
  await expect(page.getByTestId('target-state')).toHaveText('cleared');
  await expect
    .poll(() => scroller.evaluate((el) => el.scrollTop))
    .toBeGreaterThan(initialTop);
  const scrolledTop = await scroller.evaluate(
    (el) =>
      new Promise<number>((resolve) => {
        let last = el.scrollTop;
        let stableFrames = 0;
        const check = () => {
          const current = el.scrollTop;
          if (current === last) {
            stableFrames += 1;
            if (stableFrames >= 3) {
              resolve(current);
              return;
            }
          } else {
            last = current;
            stableFrames = 0;
          }
          requestAnimationFrame(check);
        };
        requestAnimationFrame(check);
      })
  );

  await page
    .getByRole('button', { name: 'Collapse member access skeleton' })
    .click();
  await expect(page.getByTestId('member-access-skeleton')).toHaveCount(0);
  expect(await scroller.evaluate((el) => el.scrollTop)).toBe(scrolledTop);
});
