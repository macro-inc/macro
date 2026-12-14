import { expect, type Locator, type Page, test } from '@playwright/test';
import { type CountryCode, getExampleNumber } from 'libphonenumber-js/min';
import examples from 'libphonenumber-js/mobile/examples';

const fixture = '/tests/functional/crm-phone-picker/index.html';

/** Waits two frames so Chromium has rendered the saving state, which is when it drops focus from a disabled control. */
async function expectFocusedWhileSaving(page: Page, button: Locator) {
  await expect(button).toHaveAttribute('data-disabled', '');
  await page.evaluate(
    () =>
      new Promise((resolve) =>
        requestAnimationFrame(() => requestAnimationFrame(resolve))
      )
  );
  await expect(button).toBeFocused();
  await expect(button).toHaveAttribute('aria-disabled', 'true');
  await page.evaluate(() =>
    (window as Window & { releaseSave?: () => void }).releaseSave?.()
  );
}

function exampleFor(country: CountryCode) {
  const example = getExampleNumber(country, examples);
  if (!example) throw new Error(`Missing example number for ${country}`);
  return example;
}

const gbExample = exampleFor('GB');
const frExample = exampleFor('FR');

async function stubNetwork(page: Page) {
  await page.routeWebSocket('**', (socket) => socket.close());
  await page.route('https://**', (route) => route.abort());
  await page.route('**/__macro_dev/**', (route) => route.abort());
}

test.describe('CRM phone country picker (en-US default)', () => {
  test.use({ locale: 'en-US' });

  test('defaults to +1, formats as you type, and saves E.164', async ({
    page,
  }) => {
    await stubNetwork(page);
    await page.goto(fixture);

    await page.getByRole('button', { name: 'Add phone', exact: true }).click();
    const trigger = page.getByRole('button', {
      name: 'Country code: United States (+1)',
    });
    await expect(trigger).toBeVisible();
    await expect(trigger).toHaveText('+1');

    const input = page.getByRole('textbox', { name: 'Phone' });
    await expect(input).toBeFocused();
    await input.pressSequentially('4155550199');
    await expect(input).toHaveValue('(415) 555-0199');

    await input.press('Enter');
    await expect(page.getByTestId('saved-phones')).toHaveText('+14155550199');
    const detailsLink = page.getByRole('link', {
      name: '+1 415 555 0199',
      exact: true,
    });
    await expect(detailsLink).toBeVisible();
    await expect(detailsLink).toHaveAttribute('href', 'tel:+14155550199');
    const callChip = page.getByRole('link', {
      name: 'Call +1 415 555 0199',
      exact: true,
    });
    await expect(callChip).toBeVisible();
    await expect(callChip).toHaveAttribute('href', 'tel:+14155550199');
  });

  test('shows the example number, and refuses letters and digits past the longest number', async ({
    page,
  }) => {
    await stubNetwork(page);
    await page.goto(fixture);

    await page.getByRole('button', { name: 'Add phone', exact: true }).click();
    const input = page.getByRole('textbox', { name: 'Phone' });
    await expect(input).toBeFocused();
    await expect(input).toHaveAttribute('placeholder', '(201) 555-0123');

    await input.pressSequentially('823132sssdfsdfsd');
    await expect(input).toHaveValue('(823) 132');

    await input.fill('');
    await input.pressSequentially('415555019912345');
    await expect(input).toHaveValue('(415) 555-0199');

    // A digit typed into the middle of a full number is refused in place.
    await input.evaluate((el: HTMLInputElement) => el.setSelectionRange(3, 3));
    await page.keyboard.type('5');
    await expect(input).toHaveValue('(415) 555-0199');
    await expect
      .poll(() =>
        input.evaluate((el: HTMLInputElement) => ({
          start: el.selectionStart,
          end: el.selectionEnd,
        }))
      )
      .toEqual({ start: 3, end: 3 });
  });

  test('marks an incomplete number on blur and Save, and clears the mark once it is fixed', async ({
    page,
  }) => {
    await stubNetwork(page);
    await page.goto(fixture);

    await page.getByRole('button', { name: 'Add phone', exact: true }).click();
    const input = page.getByRole('textbox', { name: 'Phone' });
    const save = page.getByRole('button', { name: 'Save', exact: true });
    const alert = page.getByRole('alert');

    await input.pressSequentially('415555');
    await expect(alert).toHaveCount(0);
    await expect(input).toHaveAttribute('aria-invalid', 'false');

    await page.keyboard.press('Tab');
    await expect(save).toBeFocused();
    await expect(alert).toHaveText('This number is too short.');
    await expect(input).toHaveAttribute('aria-invalid', 'true');

    await save.click();
    await expect(input).toBeFocused();
    await expect(page.getByTestId('saved-log')).toHaveText('');

    await input.press('End');
    await input.pressSequentially('019');
    await expect(alert).toHaveText('This number is too short.');
    await input.pressSequentially('9');
    await expect(alert).toHaveCount(0);
    await expect(input).toHaveAttribute('aria-invalid', 'false');

    await input.press('Enter');
    await expect(page.getByTestId('saved-phones')).toHaveText('+14155550199');
  });

  test('refuses a number of the right length outside the country ranges on Enter', async ({
    page,
  }) => {
    await stubNetwork(page);
    await page.goto(fixture);

    await page.getByRole('button', { name: 'Add phone', exact: true }).click();
    const input = page.getByRole('textbox', { name: 'Phone' });
    await input.pressSequentially('1234567890');
    await input.press('Enter');
    await expect(page.getByRole('alert')).toHaveText(
      'Enter a valid phone number.'
    );
    await expect(input).toHaveAttribute('aria-invalid', 'true');
    await expect(page.getByTestId('saved-log')).toHaveText('');
  });

  test('outlines the number only when a refused save says it is invalid, and keeps it', async ({
    page,
  }) => {
    await stubNetwork(page);
    for (const [code, message, invalid] of [
      ['HTTP_ERROR', 'Could not save this change. Try again.', 'false'],
      ['FORBIDDEN', 'Could not save this change. Try again.', 'false'],
      ['BAD_REQUEST', 'Enter a valid phone number.', 'true'],
    ] as const) {
      await page.goto(`${fixture}?refuse=${code}`);
      await page
        .getByRole('button', { name: 'Add phone', exact: true })
        .click();
      const input = page.getByRole('textbox', { name: 'Phone' });
      await input.pressSequentially('4155550199');
      await input.press('Enter');
      await expect(page.getByRole('alert')).toHaveText(message);
      await expect(input).toHaveAttribute('aria-invalid', invalid);
      await expect(input).toHaveValue('(415) 555-0199');
    }
  });

  test('moves keyboard focus to Add phone after removing a number', async ({
    page,
  }) => {
    await stubNetwork(page);
    await page.goto(
      `${fixture}?phone=${encodeURIComponent('+12025550143')}&phone=${encodeURIComponent('+14155550199')}`
    );

    await page
      .getByRole('button', { name: 'Remove phone', exact: true })
      .first()
      .focus();
    await page.keyboard.press('Enter');

    await expect(page.getByTestId('saved-phones')).toHaveText('+14155550199');
    await expect(
      page.getByRole('button', { name: 'Add phone', exact: true })
    ).toBeFocused();
  });

  test('keeps keyboard focus on Remove phone while a remove saves and after it is refused', async ({
    page,
  }) => {
    await stubNetwork(page);
    await page.goto(
      `${fixture}?phone=${encodeURIComponent('+12025550143')}&refuse=HTTP_ERROR&hold`
    );
    const remove = page.getByRole('button', {
      name: 'Remove phone',
      exact: true,
    });

    await remove.focus();
    await page.keyboard.press('Enter');

    await expectFocusedWhileSaving(page, remove);
    await expect(page.getByRole('alert')).toHaveText(
      'Could not save this change. Try again.'
    );
    await expect(remove).toBeFocused();
    await expect(page.getByTestId('saved-phones')).toHaveText('+12025550143');
  });

  test('keeps keyboard focus on Save while a number saves and after it is refused', async ({
    page,
  }) => {
    await stubNetwork(page);
    await page.goto(`${fixture}?refuse=HTTP_ERROR&hold`);
    await page.getByRole('button', { name: 'Add phone', exact: true }).click();
    const input = page.getByRole('textbox', { name: 'Phone' });
    // The editor focuses the field once it opens; wait so that focus is not
    // taken back from Save.
    await expect(input).toBeFocused();
    await input.pressSequentially('4155550199');
    // Located by its form: the button reads Saving… while the save runs.
    const save = page
      .getByRole('form', { name: 'Phone', exact: true })
      .locator('button[type="submit"]');

    await save.focus();
    await page.keyboard.press('Enter');

    await expectFocusedWhileSaving(page, save);
    await expect(page.getByRole('alert')).toHaveText(
      'Could not save this change. Try again.'
    );
    await expect(save).toBeFocused();
  });

  test('sends one save when Save or Enter is pressed again while a number saves', async ({
    page,
  }) => {
    await stubNetwork(page);
    await page.goto(`${fixture}?refuse=HTTP_ERROR&hold`);
    await page.getByRole('button', { name: 'Add phone', exact: true }).click();
    const input = page.getByRole('textbox', { name: 'Phone' });
    await expect(input).toBeFocused();
    await input.pressSequentially('4155550199');
    const save = page
      .getByRole('form', { name: 'Phone', exact: true })
      .locator('button[type="submit"]');

    await save.focus();
    await page.keyboard.press('Enter');
    await expect(save).toHaveAttribute('data-disabled', '');
    await page.keyboard.press('Enter');
    await input.press('Enter');
    await page.evaluate(() =>
      (window as Window & { releaseSave?: () => void }).releaseSave?.()
    );

    await expect(page.getByRole('alert')).toHaveText(
      'Could not save this change. Try again.'
    );
    await expect(page.getByTestId('saved-log')).toHaveText('+14155550199');
  });

  test('restores the caret when editing in the middle of a formatted number', async ({
    page,
  }) => {
    await stubNetwork(page);
    await page.goto(fixture);

    await page.getByRole('button', { name: 'Add phone', exact: true }).click();
    const input = page.getByRole('textbox', { name: 'Phone' });
    await expect(input).toBeFocused();

    await input.pressSequentially('4155');
    await expect(input).toHaveValue('(415) 5');

    // Insert 9 at offset 3 (`(41|5) 5` -> `(419|) 55`) without jumping to end.
    await input.evaluate((el: HTMLInputElement) => el.setSelectionRange(3, 3));
    await page.keyboard.type('9');
    await expect(input).toHaveValue('(419) 55');
    await expect
      .poll(() =>
        input.evaluate((el: HTMLInputElement) => ({
          start: el.selectionStart,
          end: el.selectionEnd,
        }))
      )
      .toEqual({ start: 4, end: 4 });
  });

  test('moves the caret with Home and End inside the number', async ({
    page,
  }) => {
    await stubNetwork(page);
    await page.goto(fixture);

    await page.getByRole('button', { name: 'Add phone', exact: true }).click();
    const input = page.getByRole('textbox', { name: 'Phone' });
    const caret = () =>
      input.evaluate((el: HTMLInputElement) => [
        el.selectionStart,
        el.selectionEnd,
      ]);
    await input.pressSequentially('415555');
    await expect(input).toHaveValue('(415) 555');

    await page.keyboard.press('Home');
    await expect.poll(caret).toEqual([0, 0]);
    await page.keyboard.press('End');
    await expect.poll(caret).toEqual([9, 9]);
    await page.keyboard.press('Shift+Home');
    await expect.poll(caret).toEqual([0, 9]);

    await page.keyboard.press('Tab');
    await page.keyboard.press('Shift+Tab');
    await expect(input).toBeFocused();
    await page.keyboard.press('End');
    await page.keyboard.type('0199');
    await expect(input).toHaveValue('(415) 555-0199');
    await expect(page.getByRole('alert')).toHaveCount(0);
  });

  test('switches country on pasted + and 00 international numbers', async ({
    page,
  }) => {
    await stubNetwork(page);
    await page.goto(fixture);

    await page.getByRole('button', { name: 'Add phone', exact: true }).click();
    const input = page.getByRole('textbox', { name: 'Phone' });

    await input.fill(gbExample.formatInternational());
    await expect(
      page.getByRole('button', { name: 'Country code: United Kingdom (+44)' })
    ).toHaveText('+44');
    await expect(input).toHaveValue(
      gbExample.formatInternational().replace(/^\+44\s+/, '')
    );

    await input.fill(
      `00${frExample.countryCallingCode} ${frExample.nationalNumber}`
    );
    await expect(
      page.getByRole('button', { name: 'Country code: France (+33)' })
    ).toHaveText('+33');

    await input.press('Enter');
    await expect(page.getByTestId('saved-phones')).toHaveText(frExample.number);
  });

  test('opens editing an existing number with that number country selected', async ({
    page,
  }) => {
    await stubNetwork(page);
    await page.goto(`${fixture}?phone=${encodeURIComponent(gbExample.number)}`);

    const formattedGb = gbExample.formatInternational();
    const detailsLink = page.getByRole('link', {
      name: formattedGb,
      exact: true,
    });
    await expect(detailsLink).toHaveAttribute(
      'href',
      `tel:${gbExample.number}`
    );
    await expect(
      page.getByRole('link', { name: `Call ${formattedGb}`, exact: true })
    ).toHaveAttribute('href', `tel:${gbExample.number}`);

    await detailsLink.hover();
    await page.getByRole('button', { name: 'Edit phone', exact: true }).click();
    await expect(
      page.getByRole('button', { name: 'Country code: United Kingdom (+44)' })
    ).toHaveText('+44');
    await expect(page.getByRole('textbox', { name: 'Phone' })).toHaveValue(
      formattedGb.replace(/^\+44\s+/, '')
    );
  });

  test('formats saved non-US and US numbers consistently in Record details and header Call chips', async ({
    page,
  }) => {
    await stubNetwork(page);
    const numbers = [
      {
        e164: ['+', '7', '843', '2345678'].join(''),
        display: ['+7', '843', '234', '56', '78'].join(' '),
      },
      {
        e164: ['+', '7', '701', '2345678'].join(''),
        display: ['+7', '701', '234', '5678'].join(' '),
      },
      {
        e164: ['+', '375', '801', '5550178'].join(''),
        display: ['+375', '801', '555', '0178'].join(' '),
      },
      {
        e164: gbExample.number,
        display: gbExample.formatInternational(),
      },
      {
        e164: '+14155550199',
        display: '+1 415 555 0199',
      },
    ];
    const query = numbers
      .map((item) => `phone=${encodeURIComponent(item.e164)}`)
      .join('&');
    await page.goto(`${fixture}?${query}`);

    for (const item of numbers) {
      const detailsLink = page.getByRole('link', {
        name: item.display,
        exact: true,
      });
      await expect(detailsLink).toBeVisible();
      await expect(detailsLink).toHaveAttribute('href', `tel:${item.e164}`);

      const callChip = page.getByRole('link', {
        name: `Call ${item.display}`,
        exact: true,
      });
      await expect(callChip).toBeVisible();
      await expect(callChip).toHaveAttribute('href', `tel:${item.e164}`);
    }
  });

  test('supports keyboard open, filter, Escape-to-number, Tab order, and Enter save', async ({
    page,
  }) => {
    await stubNetwork(page);
    await page.goto(fixture);

    await page.getByRole('button', { name: 'Add phone', exact: true }).click();
    const trigger = page.getByRole('button', {
      name: /^Country code:/,
    });
    const input = page.getByRole('textbox', { name: 'Phone' });
    const save = page.getByRole('button', { name: 'Save', exact: true });

    await expect(input).toBeFocused();

    // Verify full Tab cycle with no extra wrapper stop:
    // Phone field -> Save -> Country picker -> Phone field, and Shift+Tab back.
    await page.keyboard.press('Tab');
    await expect(save).toBeFocused();
    await page.keyboard.press('Tab');
    await expect(trigger).toBeFocused();
    await page.keyboard.press('Tab');
    await expect(input).toBeFocused();
    await page.keyboard.press('Tab');
    await expect(save).toBeFocused();
    await page.keyboard.press('Shift+Tab');
    await expect(input).toBeFocused();
    await page.keyboard.press('Shift+Tab');
    await expect(trigger).toBeFocused();
    await page.keyboard.press('Shift+Tab');
    await expect(save).toBeFocused();

    // Escape closes the editor and returns focus to Add phone.
    await page.keyboard.press('Escape');
    await expect(input).toHaveCount(0);
    await expect(
      page.getByRole('button', { name: 'Add phone', exact: true })
    ).toBeFocused();
    await page.getByRole('button', { name: 'Add phone', exact: true }).click();
    await expect(input).toBeFocused();

    // Enter opens picker; typing filters; Escape closes only the picker and returns focus to number field.
    await trigger.focus();
    await page.keyboard.press('Enter');
    const search = page.getByRole('combobox', {
      name: 'Search countries or codes',
    });
    await expect(search).toBeFocused();
    await search.fill('Germany');
    await expect(page.getByRole('option', { name: /Germany/ })).toBeVisible();

    await page.keyboard.press('Escape');
    await expect(search).toHaveCount(0);
    await expect(input).toBeFocused();

    // Space opens picker with cleared search; Escape closes it back to number field.
    await trigger.focus();
    await page.keyboard.press('Space');
    await expect(search).toBeFocused();
    await expect(search).toHaveValue('');
    await page.keyboard.press('Escape');
    await expect(search).toHaveCount(0);
    await expect(input).toBeFocused();

    // ArrowDown opens picker; search by dialing code and select via keyboard:
    // typing highlights the first match, the primary country, so Enter picks it.
    await trigger.focus();
    await page.keyboard.press('ArrowDown');
    await expect(search).toBeFocused();
    await search.fill('+44');
    const ukOption = page.getByRole('option', { name: /United Kingdom/ });
    await expect(ukOption).toHaveAttribute('data-highlighted');
    // The arrows move on from there and back.
    await page.keyboard.press('ArrowDown');
    await expect(ukOption).not.toHaveAttribute('data-highlighted');
    await page.keyboard.press('ArrowUp');
    await expect(ukOption).toHaveAttribute('data-highlighted');
    await page.keyboard.press('Enter');

    await expect(
      page.getByRole('button', { name: 'Country code: United Kingdom (+44)' })
    ).toHaveText('+44');
    await expect(input).toBeFocused();

    // National number with trunk 0 drops the 0 and saves E.164 on Enter.
    await input.pressSequentially(`0${gbExample.nationalNumber}`);
    await expect(input).toHaveValue(gbExample.formatNational());
    await input.press('Enter');
    await expect(page.getByTestId('saved-phones')).toHaveText(gbExample.number);
  });
});

test.describe('CRM phone country picker (en-GB default)', () => {
  test.use({ locale: 'en-GB' });

  test('defaults to United Kingdom (+44) and drops national trunk 0', async ({
    page,
  }) => {
    await stubNetwork(page);
    await page.goto(fixture);

    await page.getByRole('button', { name: 'Add phone', exact: true }).click();
    await expect(
      page.getByRole('button', { name: 'Country code: United Kingdom (+44)' })
    ).toHaveText('+44');

    const input = page.getByRole('textbox', { name: 'Phone' });
    await input.pressSequentially(`0${gbExample.nationalNumber}`);
    await expect(input).toHaveValue(gbExample.formatNational());
    await input.press('Enter');
    await expect(page.getByTestId('saved-phones')).toHaveText(gbExample.number);
  });
});

test.describe('CRM phone country picker (touch PickerSheet)', () => {
  test.use({
    locale: 'en-US',
    viewport: { width: 390, height: 844 },
    hasTouch: true,
    isMobile: true,
  });

  test('opens the country picker in PickerSheet on touch and saves E.164', async ({
    page,
  }) => {
    await stubNetwork(page);
    await page.goto(fixture);

    await page.getByRole('button', { name: 'Add phone', exact: true }).click();
    const trigger = page.getByRole('button', {
      name: 'Country code: United States (+1)',
    });
    await expect(trigger).toBeVisible();
    await trigger.click();

    const search = page.getByRole('textbox', {
      name: 'Search countries or codes',
    });
    await expect(search).toBeVisible();
    await search.fill('United Kingdom');
    await page.getByRole('option', { name: /United Kingdom/ }).click();

    await expect(
      page.getByRole('button', { name: 'Country code: United Kingdom (+44)' })
    ).toHaveText('+44');

    const input = page.getByRole('textbox', { name: 'Phone' });
    const save = page.getByRole('button', { name: 'Save', exact: true });
    await input.fill('7400x12');
    await expect(input).toHaveValue('7400 12');
    await save.click();
    await expect(page.getByRole('alert')).toHaveText(
      'This number is too short.'
    );
    await expect(page.getByTestId('saved-log')).toHaveText('');

    await input.fill(`0${gbExample.nationalNumber}9`);
    await expect(input).toHaveValue(gbExample.formatNational());
    await expect(page.getByRole('alert')).toHaveCount(0);
    await save.click();
    await expect(page.getByTestId('saved-phones')).toHaveText(gbExample.number);
    const formattedGb = gbExample.formatInternational();
    await expect(
      page.getByRole('link', { name: formattedGb, exact: true })
    ).toHaveAttribute('href', `tel:${gbExample.number}`);
    await expect(
      page.getByRole('link', { name: `Call ${formattedGb}`, exact: true })
    ).toHaveAttribute('href', `tel:${gbExample.number}`);
  });
});

test.describe('CRM phone country picker (touch tablet Dialog + PickerSheet)', () => {
  test.use({
    locale: 'en-US',
    viewport: { width: 1024, height: 768 },
    hasTouch: true,
    isMobile: false,
  });

  test('cancelling the country sheet via its backdrop preserves the phone dialog and draft across mouse and touch', async ({
    page,
  }) => {
    await stubNetwork(page);
    await page.goto(fixture);

    await page.getByRole('button', { name: 'Add phone', exact: true }).click();
    const input = page.getByRole('textbox', { name: 'Phone' });
    await expect(input).toBeVisible();
    await input.fill('7400');

    const trigger = page.getByRole('button', {
      name: 'Country code: United States (+1)',
    });
    await trigger.click();

    const search = page.getByRole('textbox', {
      name: 'Search countries or codes',
    });
    const listbox = page.getByRole('listbox', { name: 'Country code' });
    await expect(listbox).toBeVisible();
    await search.click();
    await search.fill('United Kingdom');
    await page.getByRole('option', { name: /United Kingdom/ }).click();

    // Dialog stayed open, country updated, and draft survived.
    const ukTrigger = page.getByRole('button', {
      name: 'Country code: United Kingdom (+44)',
    });
    await expect(ukTrigger).toHaveText('+44');
    await expect(input).toHaveValue('7400');

    // Re-opening the sheet and clicking its backdrop with a mouse/trackpad
    // cancels only the country sheet, preserving the dialog, country, and draft.
    await ukTrigger.click();
    await expect(listbox).toBeVisible();
    await page.mouse.click(10, 10);
    await expect(search).toHaveCount(0);
    await expect(input).toBeVisible();
    await expect(ukTrigger).toHaveText('+44');
    await expect(input).toHaveValue('7400');

    // Touch tap on the sheet backdrop also cancels only the country sheet.
    await ukTrigger.tap();
    await expect(listbox).toBeVisible();
    await page.touchscreen.tap(10, 10);
    await expect(search).toHaveCount(0);
    await expect(input).toBeVisible();
    await expect(ukTrigger).toHaveText('+44');
    await expect(input).toHaveValue('7400');

    // Touch-tapping an unfiltered country option keeps the parent dialog and draft open.
    await ukTrigger.tap();
    await expect(listbox).toBeVisible();
    await page.getByRole('option', { name: /Afghanistan/ }).tap();
    await expect(search).toHaveCount(0);
    await expect(
      page.getByRole('button', { name: 'Country code: Afghanistan (+93)' })
    ).toHaveText('+93');
    await expect(input).toBeVisible();
    await expect(input).toHaveValue('74 00');

    // Clicking outside the dialog once the sheet is closed dismisses the editor.
    await page.mouse.click(10, 10);
    await expect(input).toHaveCount(0);
  });
});
