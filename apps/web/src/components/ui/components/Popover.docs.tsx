import { defineDoc } from '@app/features/ui-gallery/types';
import { createSignal } from 'solid-js';
import { Button } from './Button';
import { Popover } from './Popover';
import { Select } from './Select';
import { ToggleSwitch } from './ToggleSwitch';

const GROUPINGS = ['None', 'Status', 'Priority', 'Assignee'];

// #region demo:form-controls
function FormControlsDemo() {
  const [grouping, setGrouping] = createSignal('Status');
  const [emptyGroups, setEmptyGroups] = createSignal(false);
  const [subtasks, setSubtasks] = createSignal(true);

  return (
    <Popover>
      <Popover.Trigger as={Button} variant="secondary">
        Display
      </Popover.Trigger>
      <Popover.Content class="w-64">
        <Popover.Title class="sr-only">Display options</Popover.Title>
        <Popover.Section>
          <Select<string>
            options={GROUPINGS}
            value={grouping()}
            onChange={(value) => value && setGrouping(value)}
            class="flex items-center justify-between gap-3"
          >
            <Select.Label class="text-ink-muted">Group by</Select.Label>
            <Select.Trigger class="w-32">
              <Select.Value<string>>
                {(state) => state.selectedOption()}
              </Select.Value>
              <Select.Icon />
            </Select.Trigger>
            <Select.Content>
              <Select.Listbox />
            </Select.Content>
          </Select>
        </Popover.Section>
        <Popover.Section>
          <ToggleSwitch
            checked={emptyGroups()}
            onChange={setEmptyGroups}
            label="Show empty groups"
          />
          <ToggleSwitch
            checked={subtasks()}
            onChange={setSubtasks}
            label="Show subtasks"
          />
        </Popover.Section>
      </Popover.Content>
    </Popover>
  );
}
// #endregion

// #region demo:controlled
function ControlledDemo() {
  const [open, setOpen] = createSignal(false);

  return (
    <div class="flex flex-col items-end gap-3">
      <Popover open={open()} onOpenChange={setOpen} placement="bottom-end">
        <Popover.Trigger as={Button} variant="secondary">
          Share
        </Popover.Trigger>
        <Popover.Content class="w-64">
          <Popover.Section>
            <Popover.Title class="font-medium">Share this view</Popover.Title>
            <Popover.Description class="text-ink-muted">
              Anyone on the team can open a shared view.
            </Popover.Description>
            <Button size="sm" class="self-end" onClick={() => setOpen(false)}>
              Done
            </Button>
          </Popover.Section>
        </Popover.Content>
      </Popover>
      <span class="text-xs text-ink-subtle">
        Currently {open() ? 'open' : 'closed'}
      </span>
    </div>
  );
}
// #endregion

export default defineDoc({
  name: 'Popover',
  category: 'Overlays',
  description:
    'An anchored, non-modal panel for form controls: tabs, selects, switches. `Popover.Content` owns the portal, the menu surface, and its layer depth; `Popover.Section` pads a group of controls.',
  status: 'stable',
  import: "import { Popover } from '@ui';",
  exports: ['Popover'],
  propTypes: ['PopoverProps', 'PopoverContentProps'],
  demos: [
    {
      id: 'form-controls',
      title: 'Form controls',
      description:
        'The panel opens from its trigger and closes on Escape or a click outside. A select inside it opens its own list above the panel; closing that list leaves the panel open. Each section is one group of settings.',
      render: FormControlsDemo,
    },
    {
      id: 'controlled',
      title: 'Controlled and placed',
      description:
        '`open` and `onOpenChange` let the owner close the panel, here from the Done button. `placement` sets the side and alignment against the trigger; the panel flips when there is no room.',
      render: ControlledDemo,
    },
  ],
});
