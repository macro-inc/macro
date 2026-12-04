import { expect, type Locator, test } from '@playwright/test';

// A confirmation takes focus once it has settled; keys pressed before then go to the page.
const holdsFocus = (dialog: Locator) =>
  expect
    .poll(() =>
      dialog.evaluate((node) => node.contains(document.activeElement))
    )
    .toBe(true);

// Escape on desktop; on phone the drawer's own close button, because Escape
// can leave the shared phone drawer stuck closing.
const dismiss = (dialog: Locator, phone: boolean) =>
  phone
    ? dialog.getByRole('button', { name: 'Close confirmation' }).tap()
    : dialog.page().keyboard.press('Escape');

for (const viewport of [
  { width: 1280, height: 800 },
  { width: 390, height: 844 },
]) {
  const phone = viewport.width === 390;
  test.describe(`${viewport.width}px`, () => {
    test.use({ viewport, hasTouch: phone, isMobile: phone });

    test(`stage confirmations hand focus back to their button at ${viewport.width}px`, async ({
      page,
    }) => {
      const activate = phone ? 'tap' : 'click';
      await page.routeWebSocket('**', (socket) => socket.close());
      await page.route('https://**', (route) => route.abort());
      await page.route('**/__macro_dev/**', (route) => route.abort());
      await page.goto('/src/features/crm/browser-test/stage-settings.html', {
        waitUntil: 'domcontentloaded',
      });

      const reset = page.getByRole('button', {
        name: 'Reset to defaults',
        exact: true,
      });
      const resetDialog = page
        .getByRole('dialog')
        .filter({ hasText: 'Reset default stages' });
      const confirmReset = resetDialog.getByRole('button', {
        name: 'Reset',
        exact: true,
      });

      await reset[activate]();
      await holdsFocus(resetDialog);
      await expect(confirmReset).toBeVisible();
      const label = await confirmReset.evaluate((button) => {
        const text = document.createRange();
        text.selectNodeContents(button);
        const style = getComputedStyle(button);
        return {
          text: text.getBoundingClientRect().width,
          room:
            button.clientWidth -
            parseFloat(style.paddingLeft) -
            parseFloat(style.paddingRight),
        };
      });
      expect(label.text).toBeLessThanOrEqual(label.room);
      await dismiss(resetDialog, phone);
      await expect(resetDialog).toBeHidden();
      await expect(reset).toBeFocused();

      await reset[activate]();
      await holdsFocus(resetDialog);
      await resetDialog
        .getByRole('button', { name: 'Cancel', exact: true })
        [activate]();
      await expect(resetDialog).toBeHidden();
      await expect(reset).toBeFocused();

      const deleteDemo = page.getByRole('button', {
        name: 'Delete Demo',
        exact: true,
      });
      const deleteDialog = page
        .getByRole('dialog')
        .filter({ hasText: 'Delete stage' });

      await deleteDemo[activate]();
      await holdsFocus(deleteDialog);
      await dismiss(deleteDialog, phone);
      await expect(deleteDialog).toBeHidden();
      await expect(deleteDemo).toBeFocused();

      await deleteDemo[activate]();
      await holdsFocus(deleteDialog);
      await deleteDialog
        .getByRole('button', { name: 'Cancel', exact: true })
        [activate]();
      await expect(deleteDialog).toBeHidden();
      await expect(deleteDemo).toBeFocused();

      // A confirmed delete hands focus to the stage that took the row's place,
      // and with one stage left, which can't be deleted, to Reset to defaults.
      const confirmDelete = deleteDialog.getByRole('button', {
        name: 'Delete',
        exact: true,
      });
      await deleteDemo[activate]();
      await holdsFocus(deleteDialog);
      await confirmDelete[activate]();
      await expect(deleteDialog).toBeHidden();
      const deleteCustomer = page.getByRole('button', {
        name: 'Delete Customer',
        exact: true,
      });
      await expect(deleteCustomer).toBeFocused();
      await deleteCustomer[activate]();
      await holdsFocus(deleteDialog);
      await confirmDelete[activate]();
      await expect(deleteDialog).toBeHidden();
      await expect(reset).toBeFocused();

      await reset[activate]();
      await holdsFocus(resetDialog);
      await confirmReset[activate]();
      await expect(resetDialog).toBeHidden();
      await expect(
        page.getByRole('button', { name: 'Customize', exact: true })
      ).toBeFocused();
    });
  });
}
