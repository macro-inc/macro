import '../../../src/index.css';
import { DEFAULT_DARK_THEME } from '@app/features/theme/constants';
import { applyTheme } from '@app/features/theme/utils/themeUtils';
import {
  ContextMenuContent,
  ContextMenuTrigger,
  MenuItem,
} from '@core/component/ContextMenu';
import { trackInputModality } from '@core/mobile/inputModality';
import { isTouchDevice } from '@core/mobile/isTouchDevice';
import CheckIcon from '@icon/system/regular/check.svg';
import CopyIcon from '@icon/system/regular/copy.svg';
import { ContextMenu } from '@kobalte/core/context-menu';
import { ChipCombobox, Dropdown, Select, SelectFieldTrigger } from '@ui';
import { createSignal, For } from 'solid-js';
import { render } from 'solid-js/web';

const GROUPINGS = ['Status', 'Due date', 'Assignee'];
const DOMAINS = [
  { value: 'acme.com', label: 'acme.com' },
  { value: 'globex.example', label: 'globex.example' },
];
const COLUMNS = Array.from({ length: 30 }, (_, index) => `Column ${index + 1}`);

function Fixture() {
  const [subtasks, setSubtasks] = createSignal(true);
  const [domains, setDomains] = createSignal<string[]>([]);
  return (
    <div class="flex flex-col items-start gap-6 p-8">
      {/* Reference colours for the spec. */}
      <span data-testid="ink" class="text-ink" />
      <span data-testid="ink-muted" class="text-ink-muted" />
      <span data-testid="failure-ink" class="text-failure-ink" />
      <span data-testid="success" class="text-success" />
      <span data-testid="accent" class="text-accent" />

      <Select options={GROUPINGS} defaultValue="Status">
        <Select.Trigger aria-label="Group by">
          <Select.Value<string>>
            {(state) => state.selectedOption()}
          </Select.Value>
          <Select.Icon />
        </Select.Trigger>
        <Select.Content>
          <Select.Listbox />
        </Select.Content>
      </Select>

      <Select options={GROUPINGS} defaultValue="Due date">
        <Select.Trigger
          as={SelectFieldTrigger}
          aria-label="Sort by"
          class="w-44"
        >
          <Select.Value<string>>
            {(state) => state.selectedOption()}
          </Select.Value>
          <Select.Icon />
        </Select.Trigger>
        <Select.Content>
          <Select.Listbox />
        </Select.Content>
      </Select>

      <Dropdown>
        <Dropdown.Trigger>Actions</Dropdown.Trigger>
        <Dropdown.Content>
          <Dropdown.Item>
            <CopyIcon data-testid="muted-icon" class="text-ink-muted" />
            Rename
          </Dropdown.Item>
          <Dropdown.Item>
            <CheckIcon data-testid="accent-icon" class="text-accent" />
            Duplicate
          </Dropdown.Item>
          <Dropdown.CheckboxItem
            checked={subtasks()}
            onChange={setSubtasks}
            closeOnSelect={false}
          >
            Show subtasks
          </Dropdown.CheckboxItem>
          <Dropdown.Item disabled>Archive</Dropdown.Item>
          <Dropdown.Item class="text-success">Mark done</Dropdown.Item>
          <Dropdown.Item class="text-failure-ink data-highlighted:text-failure-ink">
            Delete
          </Dropdown.Item>
        </Dropdown.Content>
      </Dropdown>

      <Dropdown>
        <Dropdown.Trigger>Columns</Dropdown.Trigger>
        <Dropdown.Content
          header={<input aria-label="Search columns" class="px-3 py-2" />}
          footer={<Dropdown.Item>Reset</Dropdown.Item>}
        >
          <For each={COLUMNS}>
            {(column) => <Dropdown.Item>{column}</Dropdown.Item>}
          </For>
        </Dropdown.Content>
      </Dropdown>

      <Dropdown>
        <Dropdown.Trigger>Short columns</Dropdown.Trigger>
        <Dropdown.Content class="max-h-40">
          <For each={COLUMNS}>
            {(column) => <Dropdown.Item>{column}</Dropdown.Item>}
          </For>
        </Dropdown.Content>
      </Dropdown>

      <ContextMenu>
        <ContextMenuTrigger class="rounded-lg border border-edge-frame p-4">
          Task row
        </ContextMenuTrigger>
        <ContextMenu.Portal>
          <ContextMenuContent>
            <MenuItem text="Open" />
            <MenuItem text="Copy link" />
            <MenuItem
              text="Pin"
              selectorType="checkbox"
              checked
              closeOnSelect={false}
            />
            <MenuItem
              text="Delete task"
              class="text-failure-ink data-highlighted:text-failure-ink"
            />
          </ContextMenuContent>
        </ContextMenu.Portal>
      </ContextMenu>

      <ChipCombobox
        values={domains()}
        onChange={setDomains}
        options={DOMAINS}
        addLabel={(value) => `Add ${value}`}
        removeLabel={(label) => `Remove ${label}`}
        aria-label="Domains"
      />
    </div>
  );
}

const root = document.getElementById('root');
if (root) {
  document.documentElement.dataset.touchDevice = String(isTouchDevice());
  trackInputModality();
  applyTheme(
    new URLSearchParams(location.search).get('theme') ?? DEFAULT_DARK_THEME
  );
  render(() => <Fixture />, root);
}
