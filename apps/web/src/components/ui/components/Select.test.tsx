/** @vitest-environment jsdom */
import {
  cleanup,
  fireEvent,
  render,
  screen,
  waitFor,
} from '@solidjs/testing-library';
import { Show } from 'solid-js';
import { afterEach, expect, it } from 'vitest';
import { Layer } from './Layer';
import { Select, SelectFieldTrigger } from './Select';

afterEach(cleanup);

const OPTIONS = ['Status', 'Due date'];

it('stands a select opened from a menu one level deeper than usual', async () => {
  render(() => (
    <Layer depth={1}>
      <Select options={OPTIONS} defaultValue="Status" open>
        <Select.Trigger aria-label="Group by">
          <Select.Value<string>>
            {(state) => state.selectedOption()}
          </Select.Value>
        </Select.Trigger>
        <Select.Content depthOffset={1}>
          <Select.Listbox />
        </Select.Content>
      </Select>
    </Layer>
  ));
  await waitFor(() =>
    expect(
      screen
        .getByRole('listbox')
        .closest('[data-layer]')
        ?.getAttribute('data-depth')
    ).toBe('3')
  );
});

function GroupBySelect(props: { fieldTrigger?: boolean }) {
  const value = () => (
    <>
      <Select.Value<string>>{(state) => state.selectedOption()}</Select.Value>
      <Select.Icon />
    </>
  );
  return (
    <Select options={OPTIONS} defaultValue="Status">
      <Show
        when={props.fieldTrigger}
        fallback={
          <Select.Trigger aria-label="Group by">{value()}</Select.Trigger>
        }
      >
        <Select.Trigger as={SelectFieldTrigger} aria-label="Group by">
          {value()}
        </Select.Trigger>
      </Show>
      <Select.Content>
        <Select.Listbox />
      </Select.Content>
    </Select>
  );
}

async function chooseDueDate(trigger: HTMLElement) {
  expect(trigger.getAttribute('aria-haspopup')).toBe('listbox');
  expect(trigger.textContent).toBe('Status');
  trigger.focus();
  fireEvent.keyDown(trigger, { key: 'ArrowDown' });
  const option = await screen.findByRole('option', { name: 'Due date' });
  await waitFor(() => expect(document.activeElement?.role).toBe('option'));
  fireEvent.keyDown(document.activeElement ?? option, { key: 'ArrowDown' });
  expect(document.activeElement).toBe(option);
  fireEvent.keyDown(option, { key: 'Enter' });
  await waitFor(() => expect(trigger.textContent).toBe('Due date'));
  expect(trigger.getAttribute('aria-expanded')).toBe('false');
}

it('draws the trigger as a secondary small Button that opens the list', async () => {
  render(() => <GroupBySelect />);
  const trigger = screen.getByRole('button', { name: /Group by/ });
  expect(trigger.getAttribute('data-variant')).toBe('secondary');
  expect(trigger.getAttribute('data-size')).toBe('sm');
  await chooseDueDate(trigger);
});

it('renders the form-field trigger in place of the Button with as', async () => {
  render(() => <GroupBySelect fieldTrigger />);
  const trigger = screen.getByRole('button', { name: /Group by/ });
  expect(trigger.hasAttribute('data-variant')).toBe(false);
  expect(trigger.hasAttribute('variant')).toBe(false);
  expect(trigger.hasAttribute('size')).toBe(false);
  await chooseDueDate(trigger);
});
