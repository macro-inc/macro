import { expect, type Page, test } from '@playwright/test';

test.beforeEach(async ({ page }, testInfo) => {
  // The fixture's providers would otherwise reach the hosted dev backend.
  await page.routeWebSocket('**', (socket) => socket.close());
  await page.route('**/__macro_dev/**', (route) => route.abort());
  await page.route('https://**', (route) => route.abort());
  await page.goto(
    `/src/features/email-compose/browser-test/thread-draft-refresh.html${testInfo.project.name === 'phone' ? '?mobile=1' : ''}`
  );
  // The first load bundles the app's modules.
  await expect(editor(page)).toContainText('Original reply', {
    timeout: 60_000,
  });
  if (testInfo.project.name === 'phone')
    expect(await page.evaluate(() => window.innerWidth)).toBe(
      testInfo.project.use.viewport?.width
    );
});

const editor = (page: Page) => page.locator('[contenteditable="true"]');
const button = (page: Page, name: string) =>
  page.getByRole('button', { name, exact: true });

async function expectRewriteWithoutSave(page: Page) {
  await expect(editor(page)).toContainText('Rewritten reply');
  await expect(editor(page)).not.toContainText('Original reply');
  // Longer than the composer's save debounce.
  await page.waitForTimeout(1_500);
  await expect(page.getByTestId('save-count')).toHaveText('0');
}

test('a reopened thread shows the server rewrite and saves nothing', async ({
  page,
}) => {
  await button(page, 'Leave thread').click();
  await button(page, 'Rewrite on the server').click();
  await button(page, 'Open thread').click();
  await expectRewriteWithoutSave(page);
});

test('coming back to the thread shows the server rewrite and saves nothing', async ({
  page,
}) => {
  await button(page, 'Look away').click();
  await button(page, 'Rewrite on the server').click();
  await button(page, 'Come back').click();
  await expectRewriteWithoutSave(page);
});

test('inline Draft reply supports empty Enter, Shift+Enter, Escape, and tab order', async ({
  page,
}) => {
  const draft = button(page, 'Draft reply');
  await draft.click();
  const input = page.getByRole('textbox', {
    name: 'Tell Macro what to say, or press Enter to let it decide',
  });
  await expect(input).toBeFocused();
  await input.dispatchEvent('keydown', { key: 'Enter', keyCode: 229 });
  await input.dispatchEvent('keydown', { key: 'Enter', isComposing: true });
  await expect(input).toBeVisible();
  await input.press('Tab');
  await expect(button(page, 'Cancel')).toBeFocused();
  await page.keyboard.press('Tab');
  await expect(button(page, 'Draft reply')).toBeFocused();
  await input.focus();
  await input.fill('Accept');
  await input.press('Shift+Enter');
  await input.pressSequentially('and thank them');
  await expect(input).toHaveValue('Accept\nand thank them');
  await input.press('Escape');
  await expect(input).toHaveCount(0);
  await expect(button(page, 'Draft reply')).toBeFocused();
  await button(page, 'Draft reply').click();
  await input.press('Enter');
  await expect(
    page.getByRole('status').filter({ hasText: 'Writing a reply' })
  ).toContainText('Writing a reply');
  await expect(page.getByTestId('instruction')).toBeEmpty();
  await button(page, 'Complete writing').click();
  await expect(button(page, 'Draft reply')).toBeVisible();
});

test('Draft reply keeps the instruction when writing fails and Try again retries it', async ({
  page,
}) => {
  await button(page, 'Draft reply').click();
  const input = page.getByRole('textbox', {
    name: 'Tell Macro what to say, or press Enter to let it decide',
  });
  await input.fill('Say yes');
  await input.press('Enter');
  await expect(
    page.getByRole('status').filter({ hasText: 'Writing a reply' })
  ).toContainText('Say yes');
  const other = page.getByRole('textbox', { name: 'Another task' });
  await other.fill('Keep typing here');
  await button(page, 'Fail writing').evaluate((element) =>
    element.dispatchEvent(new MouseEvent('click', { bubbles: true }))
  );
  await expect(input).toHaveValue('Say yes');
  await expect(other).toBeFocused();
  await button(page, 'Try again').click();
  await expect(
    page.getByRole('status').filter({ hasText: 'Writing a reply' })
  ).toContainText('Say yes');
  await button(page, 'Complete writing').click();
});

test('Rewrite locks the composer, saves in place twice, and uses subsequent edits', async ({
  page,
}) => {
  const input = page.getByRole('textbox', {
    name: 'How should Macro change it?',
  });
  for (const text of ['Original reply', 'Rewritten reply!']) {
    await button(page, 'Rewrite').click();
    await expect(input).toBeFocused();
    await input.click();
    await expect(input).toBeFocused();
    await input.pressSequentially('Make it shorter');
    await input.press('Enter');
    await expect(page.getByTestId('current-text')).toHaveText(text);
    await expect(page.locator('[contenteditable="true"]')).toHaveCount(0);
    await expect(page.locator('[contenteditable="false"]')).toContainText(text);
    await expect(
      page.getByRole('button', { name: /^Send( email)?$/ })
    ).toBeDisabled();
    await button(page, 'Complete writing').click();
    await expect(editor(page)).toContainText('Rewritten reply');
    await expect(editor(page)).toBeFocused();
    await expect(page.getByTestId('saved-body')).toContainText(
      'Rewritten reply'
    );
    await expect(page.getByTestId('saved-id')).toHaveText('draft');
    await page.keyboard.type('!');
  }
  await editor(page).press('ControlOrMeta+A');
  await editor(page).pressSequentially('My unsaved changes');
  await expect(editor(page)).toContainText('My unsaved changes');
  await button(page, 'Rewrite').click();
  await input.press('Enter');
  await expect(page.getByTestId('current-text')).toHaveText(
    'My unsaved changes'
  );
  await button(page, 'Fail writing').click();
  await expect(editor(page)).toContainText('My unsaved changes');
  await expect(input).toHaveValue('');
  await button(page, 'Try again').click();
  await button(page, 'Complete writing').click();
  await expect(editor(page)).toContainText('Rewritten reply');
});

test('Escape from Rewrite keeps the draft and returns focus to it', async ({
  page,
}) => {
  await button(page, 'Rewrite').click();
  await page
    .getByRole('textbox', { name: 'How should Macro change it?' })
    .press('Escape');
  await expect(editor(page)).toBeFocused();
  await expect(editor(page)).toContainText('Original reply');
  await expect(page.getByTestId('save-count')).toHaveText('0');
});

test('leaving during Rewrite does not apply or save a late response', async ({
  page,
}) => {
  await button(page, 'Rewrite').click();
  await page
    .getByRole('textbox', { name: 'How should Macro change it?' })
    .press('Enter');
  await button(page, 'Leave thread').click();
  await button(page, 'Complete writing').click();
  await button(page, 'Open thread').click();
  await expect(editor(page)).toContainText('Original reply');
  await expect(page.getByTestId('save-count')).toHaveText('0');
});

test('Rewrite preserves its instruction across refresh and releases a stale attempt', async ({
  page,
}) => {
  await button(page, 'Rewrite').click();
  const input = page.getByRole('textbox', {
    name: 'How should Macro change it?',
  });
  await input.fill('Keep this instruction');
  await button(page, 'Refresh draft').click();
  await expect(input).toHaveValue('Keep this instruction');
  await expect(editor(page)).toContainText('Original reply');
  await button(page, 'Toggle shared writing').click();
  await expect(input).toBeDisabled();
  await button(page, 'Toggle shared writing').click();
  await input.press('Enter');
  await button(page, 'Replace draft identity').click();
  await button(page, 'Complete writing').click();
  await expect(editor(page)).toContainText('Original reply');
  await expect(input).toHaveValue('Keep this instruction');
  await expect(button(page, 'Try again')).toBeVisible();
  await expect(page.getByTestId('save-count')).toHaveText('0');
});

test('Rewrite waits for attachment-link uploads and preserves the resulting link', async ({
  page,
}, testInfo) => {
  page.setDefaultTimeout(15_000);
  const choosingFile = page.waitForEvent('filechooser');
  await button(page, 'Attach').click();
  await (await choosingFile).setFiles({
    name: 'large.pdf',
    mimeType: 'application/pdf',
    buffer: Buffer.alloc(30_000_000),
  });
  await expect(
    page.getByRole('button', { name: /^Send( email)?$/ })
  ).toBeDisabled();
  await button(page, 'Rewrite').click();
  const input = page.getByRole('textbox', {
    name: 'How should Macro change it?',
  });
  await expect(input).toHaveCount(0);
  await expect(editor(page)).toContainText('Original reply');
  await button(page, 'Complete file upload').click();
  await expect(page.getByTestId('saved-body')).toContainText('large.pdf');
  await button(page, 'Rewrite').click();
  await input.press('Enter');
  await button(page, 'Complete writing').click();
  await expect(editor(page)).toContainText('Rewritten reply');
  await expect(page.getByTestId('saved-body')).toContainText('large.pdf');
  await expect(page.getByTestId('saved-body')).toContainText(
    'uploaded-document'
  );
  await page.screenshot({
    path: testInfo.outputPath('rewritten-attachment.png'),
  });
});
