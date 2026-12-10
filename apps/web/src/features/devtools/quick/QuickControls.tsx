import { SearchBar } from '@app/components/view-shell/SearchBar';
import type { DevtoolsClient } from '@app/lib/devtools';
import { fireAndForget } from '@core/util/fireAndForget';
import ArrowDownIcon from '@icon/system/regular/arrow-down.svg';
import ArrowUpIcon from '@icon/system/regular/arrow-up.svg';
import SlidersIcon from '@icon/system/regular/sliders-horizontal.svg';
import { Popover } from '@kobalte/core/popover';
import { Button, Checkbox, MenuLayer } from '@ui';
import { createSignal, For, onCleanup, Show } from 'solid-js';
import { createStore, reconcile } from 'solid-js/store';
import {
  chosenControls,
  moved,
  quickChoice,
  setQuickChoice,
  shownControls,
  toggled,
} from './choice';
import { type OfferedControl, offeredControls } from './registry';

const REFRESH_MS = 1000;

/**
 * The popover that picks which controls the row shows, and in what order.
 * Chosen controls come first, in their order.
 */
function Customize(props: { offered: OfferedControl[] }) {
  const [query, setQuery] = createSignal('');
  const chosen = () => chosenControls(props.offered, quickChoice());
  const listed = () => {
    const text = query().trim().toLowerCase();
    const rest = props.offered.filter((control) => !chosen().includes(control));
    return [...chosen(), ...rest].filter((control) =>
      control.label.toLowerCase().includes(text)
    );
  };
  // Starts from the chosen controls that are offered now, so a move always
  // passes a control the list shows.
  const change = (next: (ids: string[]) => string[]) =>
    setQuickChoice(next(chosen().map((control) => control.id)));

  return (
    <Popover placement="bottom-end">
      <Popover.Trigger
        as={Button}
        variant="ghost"
        size="icon-xs"
        aria-label="Customize quick controls"
      >
        <SlidersIcon class="size-3.5" />
      </Popover.Trigger>
      <Popover.Portal>
        <MenuLayer>
          <Popover.Content class="menu-surface z-action-menu flex max-h-80 w-72 flex-col outline-none">
            <Popover.Title class="sr-only">
              Customize quick controls
            </Popover.Title>
            <div class="flex shrink-0 items-center gap-1 border-b border-edge-muted p-2">
              <SearchBar
                label="Search quick controls"
                placeholder="Search quick controls"
                size="sm"
                class="min-w-0 flex-1"
                value={query()}
                onValueChange={setQuery}
              />
              <Button
                variant="ghost"
                size="xs"
                disabled={quickChoice() === undefined}
                onClick={() => setQuickChoice(undefined)}
              >
                Reset
              </Button>
            </div>
            <ul class="min-h-0 flex-1 overflow-auto py-1">
              <For
                each={listed()}
                fallback={
                  <li class="px-3 py-1 text-xs text-ink-muted">
                    No control matches.
                  </li>
                }
              >
                {(control) => (
                  <li class="flex min-h-7 items-center gap-1 px-3 text-xs">
                    <Checkbox
                      size="sm"
                      class="min-w-0 flex-1"
                      checked={chosen().includes(control)}
                      onChange={() => change((ids) => toggled(ids, control.id))}
                    >
                      <Checkbox.Control />
                      <Checkbox.Label class="truncate">
                        {control.label}
                      </Checkbox.Label>
                    </Checkbox>
                    <Show
                      when={chosen().includes(control)}
                      fallback={
                        <span class="text-ink-muted">{control.source}</span>
                      }
                    >
                      <Button
                        variant="ghost"
                        size="icon-xs"
                        aria-label={`Move ${control.label} up`}
                        onClick={() =>
                          change((ids) => moved(ids, control.id, -1))
                        }
                      >
                        <ArrowUpIcon class="size-3" />
                      </Button>
                      <Button
                        variant="ghost"
                        size="icon-xs"
                        aria-label={`Move ${control.label} down`}
                        onClick={() =>
                          change((ids) => moved(ids, control.id, 1))
                        }
                      >
                        <ArrowDownIcon class="size-3" />
                      </Button>
                    </Show>
                  </li>
                )}
              </For>
            </ul>
          </Popover.Content>
        </MenuLayer>
      </Popover.Portal>
    </Popover>
  );
}

/**
 * The row of quick controls for the page's own client, then the button that
 * opens Customize. No source reports when its state changes, so the row reads
 * every snapshot again each second and after each click.
 */
export function QuickControls(props: { client: DevtoolsClient }) {
  const [offered, setOffered] = createStore<OfferedControl[]>([]);

  const load = async () => {
    // Keyed by id, so a button stays mounted, and focused, across a read.
    setOffered(reconcile(await offeredControls(props.client), { key: 'id' }));
  };
  const run = async (control: OfferedControl) => {
    await props.client.act(control.source, control.action, control.args);
    await load();
  };

  fireAndForget(load(), 'devtools');
  const timer = setInterval(
    () => fireAndForget(load(), 'devtools'),
    REFRESH_MS
  );
  onCleanup(() => clearInterval(timer));

  return (
    <div
      role="group"
      aria-label="Quick controls"
      class="flex min-w-0 flex-wrap items-center gap-1"
    >
      <For each={shownControls(offered, quickChoice())}>
        {(control) => (
          <Button
            variant="ghost"
            size="xs"
            class="max-w-48"
            aria-pressed={control.on}
            onClick={() => fireAndForget(run(control), 'devtools')}
          >
            <Show when={control.on !== undefined}>
              <span
                aria-hidden="true"
                class="size-1.5 shrink-0 rounded-full border border-current"
                classList={{ 'bg-current': control.on }}
              />
            </Show>
            <span class="truncate">{control.label}</span>
          </Button>
        )}
      </For>
      <Customize offered={offered} />
    </div>
  );
}
