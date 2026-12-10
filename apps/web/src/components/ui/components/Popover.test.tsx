/** @vitest-environment jsdom */
import {
  cleanup,
  fireEvent,
  render,
  screen,
  waitFor,
} from '@solidjs/testing-library';
import { createSignal } from 'solid-js';
import { afterEach, expect, it, vi } from 'vitest';
import { Button } from './Button';
import { Layer } from './Layer';
import { Popover } from './Popover';
import { Select } from './Select';
import { ToggleSwitch } from './ToggleSwitch';

afterEach(cleanup);

const SORTS = ['Updated', 'Created'];

function DisplayPopover(props: {
  open?: boolean;
  onOpenChange?: (open: boolean) => void;
}) {
  const [sort, setSort] = createSignal('Updated');
  return (
    <Popover open={props.open} onOpenChange={props.onOpenChange}>
      <Popover.Trigger as={Button} variant="secondary">
        Display
      </Popover.Trigger>
      <Popover.Content>
        <Popover.Title class="sr-only">Display options</Popover.Title>
        <Popover.Section>
          <Select<string>
            options={SORTS}
            value={sort()}
            onChange={(value) => value && setSort(value)}
          >
            <Select.Trigger aria-label="Sort">
              <Select.Value<string>>
                {(state) => state.selectedOption()}
              </Select.Value>
            </Select.Trigger>
            <Select.Content>
              <Select.Listbox />
            </Select.Content>
          </Select>
          <ToggleSwitch label="Show empty groups" />
        </Popover.Section>
      </Popover.Content>
    </Popover>
  );
}

it('opens from its trigger as a dialog named by its title', () => {
  render(() => <DisplayPopover />);
  const trigger = screen.getByRole('button', { name: 'Display' });
  expect(trigger.getAttribute('aria-expanded')).toBe('false');
  expect(screen.queryByRole('dialog')).toBeNull();

  fireEvent.click(trigger);

  const dialog = screen.getByRole('dialog', { name: 'Display options' });
  expect(trigger.getAttribute('aria-expanded')).toBe('true');
  expect(trigger.getAttribute('aria-controls')).toBe(dialog.id);
});

it('asks to close on Escape', () => {
  const onOpenChange = vi.fn();
  render(() => <DisplayPopover open onOpenChange={onOpenChange} />);

  fireEvent.keyDown(screen.getByRole('dialog'), { key: 'Escape' });

  expect(onOpenChange).toHaveBeenCalledExactlyOnceWith(false);
});

it('asks to close on a press outside, but not on a press inside', async () => {
  const onOpenChange = vi.fn();
  render(() => (
    <>
      <DisplayPopover open onOpenChange={onOpenChange} />
      <p>Outside</p>
    </>
  ));
  const dialog = screen.getByRole('dialog');

  // Kobalte starts to listen for outside presses a tick after the panel mounts.
  await waitFor(() => {
    fireEvent.pointerDown(screen.getByText('Outside'));
    expect(onOpenChange).toHaveBeenCalledWith(false);
  });
  onOpenChange.mockClear();

  fireEvent.pointerDown(dialog);
  fireEvent.click(screen.getByRole('switch', { name: 'Show empty groups' }));

  expect(onOpenChange).not.toHaveBeenCalled();
});

// The select's listbox is portaled out of the panel's DOM, so only Kobalte's
// layer stack says that it belongs to the popover.
it('keeps a select inside it from closing the popover', async () => {
  const onOpenChange = vi.fn();
  render(() => <DisplayPopover open onOpenChange={onOpenChange} />);
  const dialog = screen.getByRole('dialog', { name: 'Display options' });
  const sort = screen.getByRole('button', { name: /Sort/ });

  fireEvent.keyDown(sort, { key: 'ArrowDown' });
  expect(sort.getAttribute('aria-expanded')).toBe('true');
  const listbox = await screen.findByRole('listbox');
  expect(dialog.contains(listbox)).toBe(false);
  fireEvent.pointerDown(screen.getByRole('option', { name: 'Created' }));
  fireEvent.keyDown(listbox, { key: 'Escape' });

  expect(sort.getAttribute('aria-expanded')).toBe('false');
  expect(onOpenChange).not.toHaveBeenCalled();
});

// The portal must keep the opener's logical Layer, as menus do.
it('paints one layer above its opener', () => {
  render(() => (
    <Layer depth={1}>
      <DisplayPopover open />
    </Layer>
  ));

  expect(
    screen
      .getByRole('dialog')
      .closest('[data-layer]')
      ?.getAttribute('data-depth')
  ).toBe('2');
});
