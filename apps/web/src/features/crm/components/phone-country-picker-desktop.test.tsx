import {
  cleanup,
  fireEvent,
  render,
  screen,
  waitFor,
} from '@solidjs/testing-library';
import userEvent from '@testing-library/user-event';
import { createSignal } from 'solid-js';
import { afterEach, beforeEach, expect, it, vi } from 'vitest';
import { filterPhoneCountries, getPhoneCountries } from '../core/phone';
import { PhoneCountryPickerDesktop } from './phone-country-picker-desktop';
import { layOutVirtualLists } from './virtual-list-layout';

const COUNTRIES = getPhoneCountries('en-US');

function mount() {
  const onSelect = vi.fn();
  const [open, setOpen] = createSignal(false);
  render(() => (
    <PhoneCountryPickerDesktop
      country="US"
      countries={COUNTRIES}
      open={open()}
      onOpenChange={setOpen}
      onSelect={onSelect}
      onReturnFocus={() => {}}
    />
  ));
  return onSelect;
}

async function typeSearch(text: string) {
  await userEvent.click(
    screen.getByRole('button', { name: /^Country code: United States/ })
  );
  const field = await screen.findByRole('combobox', {
    name: 'Search countries or codes',
  });
  await waitFor(() => expect(document.activeElement).toBe(field));
  await userEvent.type(field, text);
  return field;
}

const highlighted = () =>
  screen
    .queryAllByRole('option')
    .find((option) => option.hasAttribute('data-highlighted'))
    ?.textContent?.trim();

beforeEach(layOutVirtualLists);
afterEach(() => {
  cleanup();
  vi.restoreAllMocks();
  vi.unstubAllGlobals();
});

it('picks a lone matching country with Enter', async () => {
  const onSelect = mount();
  await typeSearch('germ');
  await waitFor(() => expect(highlighted()).toMatch(/^Germany/));
  await userEvent.keyboard('{Enter}');
  expect(onSelect).toHaveBeenCalledExactlyOnceWith('DE');
});

it('moves the arrows on from the first match', async () => {
  const onSelect = mount();
  const [first, second] = filterPhoneCountries(COUNTRIES, 'united');
  await typeSearch('united');
  await waitFor(() =>
    expect(highlighted()).toMatch(new RegExp(`^${first.name}`))
  );
  await userEvent.keyboard('{ArrowDown}{Enter}');
  expect(onSelect).toHaveBeenCalledExactlyOnceWith(second.country);
});

it('leaves the Enter that confirms an input method’s text to the input', async () => {
  const onSelect = mount();
  const field = await typeSearch('germ');
  await waitFor(() => expect(highlighted()).toMatch(/^Germany/));
  fireEvent.keyDown(field, { key: 'Enter', isComposing: true });
  expect(onSelect).not.toHaveBeenCalled();
});

it('closes when Enter picks the country already chosen', async () => {
  const onSelect = mount();
  await typeSearch('united states');
  await waitFor(() => expect(highlighted()).toMatch(/^United States/));
  await userEvent.keyboard('{Enter}');
  expect(onSelect).toHaveBeenCalledExactlyOnceWith('US');
  await waitFor(() =>
    expect(
      screen.queryByRole('combobox', { name: 'Search countries or codes' })
    ).toBeNull()
  );
});
