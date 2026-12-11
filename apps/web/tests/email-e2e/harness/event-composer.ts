import { expect, type Locator } from '@playwright/test';

/** Verify the selected guest count and exact addresses in the expanded list. */
export async function expectEventGuests(
  composer: Locator,
  guests: string[]
): Promise<void> {
  await composer
    .getByRole('button', {
      name: new RegExp(`^${guests.length} guests?(?: |$)`),
    })
    .click();

  // Opening the group also opens its picker, which hides the guest rows.
  const picker = composer.getByRole('menu', {
    name: 'Add guests',
    exact: true,
  });
  await picker.getByRole('combobox').press('Escape');
  await expect(picker).toBeHidden();

  const selected = composer.getByRole('list', { name: 'Guests', exact: true });
  for (const guest of guests) {
    await expect(
      selected.getByRole('listitem').getByText(guest, { exact: true })
    ).toBeVisible();
  }
}
