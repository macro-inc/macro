import { cleanup, fireEvent, render, screen } from '@solidjs/testing-library';
import userEvent from '@testing-library/user-event';
import { createSignal } from 'solid-js';
import { afterEach, expect, it, vi } from 'vitest';
import type { RecordOption } from '../core/pipeline-record';
import { RecordSearch } from './record-search';

// A company row's icon reads its logo through the live preview query and
// GraphQL cache, which this test has no data for; there it can loop and use
// memory until the worker is killed. The rows' icons aren't under test.
vi.mock('@core/component/CrmRecordIcon', () => ({ CrmRecordIcon: () => null }));

afterEach(cleanup);

const COMPANIES: RecordOption[] = [
  { id: 'acme', name: 'Acme', detail: 'acme.example.com' },
  { id: 'acme-labs', name: 'Acme Labs', detail: 'labs.example.com' },
  { id: 'acme-west', name: 'Acme West', detail: 'west.example.com' },
];

function renderSearch() {
  const [options, setOptions] = createSignal(COMPANIES);
  const onPick = vi.fn();
  const onCreate = vi.fn();
  render(() => (
    <RecordSearch
      recordType="company"
      options={options()}
      loading={false}
      onPick={onPick}
      onCreate={onCreate}
    />
  ));
  const input = screen.getByRole('combobox', { name: 'Find or add a company' });
  return { input, onPick, onCreate, setOptions };
}

it('picks the first match with Enter', async () => {
  const { input, onPick } = renderSearch();

  await userEvent.type(input, 'acme{Enter}');

  expect(onPick).toHaveBeenCalledExactlyOnceWith(COMPANIES[0]);
});

it('adds the company typed with Enter when nothing matches', async () => {
  const { input, onCreate } = renderSearch();

  await userEvent.type(input, 'Initech{Enter}');

  expect(onCreate).toHaveBeenCalledExactlyOnceWith('Initech');
});

it('keeps an arrowed row highlighted when the records reload', async () => {
  const { input, onPick, setOptions } = renderSearch();

  await userEvent.type(input, 'acme{ArrowDown}{ArrowDown}');
  setOptions(COMPANIES.map((company) => ({ ...company })));
  await userEvent.keyboard('{Enter}');

  expect(onPick).toHaveBeenCalledExactlyOnceWith(COMPANIES[2]);
});

it('leaves the Enter that confirms an input method’s text to the input', async () => {
  const { input, onPick, onCreate } = renderSearch();

  await userEvent.type(input, 'acme');
  fireEvent.keyDown(input, { key: 'Enter', isComposing: true });

  expect(onPick).not.toHaveBeenCalled();
  expect(onCreate).not.toHaveBeenCalled();
});
