import { SearchBar } from '@app/components/view-shell/SearchBar';
import type { DevtoolsClient, Json } from '@app/lib/devtools';
import { fireAndForget } from '@core/util/fireAndForget';
import { Button, Skeleton, Tabs } from '@ui';
import { createSignal, For, Match, onCleanup, Show, Switch } from 'solid-js';
import { createStore, reconcile } from 'solid-js/store';
import { type FlagRow, flagsSnapshotSchema } from '../../core/flags';

const SOURCE = 'flags';
const REFRESH_MS = 1000;

const ORIGIN_LABELS: Record<FlagRow['origin'], string> = {
  override: 'local override',
  env: 'env',
  default: 'default',
  posthog: 'PostHog',
  unanswered: 'no PostHog answer',
};

const OVERRIDE_OPTIONS = [
  { value: 'on', label: 'On' },
  { value: 'off', label: 'Off' },
  { value: 'none', label: 'None' },
] as const;

type Override = (typeof OVERRIDE_OPTIONS)[number]['value'];

/** The override in storage, which is the one the flag has after a reload. */
function storedOverride(row: FlagRow): Override {
  const stored =
    row.stored !== undefined
      ? row.stored
      : row.origin === 'override'
        ? row.value
        : null;
  if (stored === null) return 'none';
  return stored ? 'on' : 'off';
}

/**
 * Every feature flag with what decided it, and a control to force each on or
 * off. A forced value is stored at once and applies after a reload.
 */
export default function FlagsTab(props: { client: DevtoolsClient }) {
  // `unavailable`: the client has no flags snapshot this tab can read.
  const [status, setStatus] = createSignal<'loading' | 'ready' | 'unavailable'>(
    'loading'
  );
  const [rows, setRows] = createStore<FlagRow[]>([]);
  const [query, setQuery] = createSignal('');
  const [onlyOverridden, setOnlyOverridden] = createSignal(false);
  // A capture file has no page to change.
  const readOnly = () => props.client.kind === 'file';

  const load = async () => {
    const parsed = flagsSnapshotSchema.safeParse(
      await props.client.snapshot(SOURCE)
    );
    // Keyed by id, so a row and its control stay mounted across a change.
    setRows(reconcile(parsed.success ? parsed.data.flags : [], { key: 'id' }));
    setStatus(parsed.success ? 'ready' : 'unavailable');
  };
  fireAndForget(load(), 'devtools');
  // A quick control can change an override while this tab is open, and the
  // source reports no event. A capture file's snapshot does not change.
  if (props.client.kind !== 'file') {
    const timer = setInterval(
      () => fireAndForget(load(), 'devtools'),
      REFRESH_MS
    );
    onCleanup(() => clearInterval(timer));
  }

  const act = (action: string, args: Json = null) => {
    const run = async () => {
      await props.client.act(SOURCE, action, args);
      await load();
    };
    fireAndForget(run(), 'devtools');
  };

  const overridden = () => rows.filter((row) => storedOverride(row) !== 'none');
  const needsReload = () => rows.some((row) => row.stored !== undefined);
  const shown = () => {
    const text = query().trim().toLowerCase();
    return (onlyOverridden() ? overridden() : rows).filter((row) =>
      row.id.toLowerCase().includes(text)
    );
  };

  return (
    <Switch>
      <Match when={status() === 'loading'}>
        <Skeleton.Root label="Loading flags">
          <Skeleton.Text lines={4} class="p-3" />
        </Skeleton.Root>
      </Match>
      <Match when={status() === 'unavailable'}>
        <p class="p-3 text-sm text-ink-muted">
          This client has no feature flags to show.
        </p>
      </Match>
      <Match when={status() === 'ready'}>
        <div class="flex min-h-0 flex-1 flex-col">
          <Show when={needsReload() && !readOnly()}>
            <div
              data-testid="flags-reload-bar"
              class="flex shrink-0 items-center justify-between gap-2 border-b border-edge-muted py-1 pl-3 pr-1 text-xs text-ink-muted"
            >
              <span>Overrides apply after a reload.</span>
              <Button size="xs" onClick={() => act('reload')}>
                Reload to apply
              </Button>
            </div>
          </Show>
          <div class="flex shrink-0 flex-wrap items-center gap-2 border-b border-edge-muted p-2">
            <SearchBar
              label="Search flags"
              placeholder="Search flags"
              size="sm"
              class="min-w-40 flex-1"
              value={query()}
              onValueChange={setQuery}
            />
            <Button
              variant="ghost"
              size="sm"
              aria-pressed={onlyOverridden()}
              onClick={() => setOnlyOverridden((only) => !only)}
            >
              Overridden ({overridden().length})
            </Button>
            <Button
              variant="ghost"
              size="sm"
              disabled={readOnly() || overridden().length === 0}
              onClick={() => act('clearOverrides')}
            >
              Reset all
            </Button>
          </div>
          <ul class="min-h-0 flex-1 overflow-auto">
            <For
              each={shown()}
              fallback={
                <li class="p-3 text-sm text-ink-muted">No flag matches.</li>
              }
            >
              {(row) => (
                <li
                  data-testid="flag-row"
                  class="flex flex-wrap items-center justify-between gap-x-3 gap-y-1 border-b border-edge-muted px-3 py-1.5 touch:min-h-11"
                >
                  <div class="min-w-0">
                    <div class="truncate font-mono text-xs">{row.id}</div>
                    <div class="text-xs text-ink-muted">
                      {row.value ? 'On' : 'Off'} from{' '}
                      {ORIGIN_LABELS[row.origin]}
                      <Show
                        when={
                          row.posthog !== undefined && row.origin !== 'posthog'
                        }
                      >
                        {' · '}PostHog says {row.posthog ? 'on' : 'off'}
                      </Show>
                      <Show when={!row.overridable}>
                        {' · '}takes no override
                      </Show>
                      <Show when={row.stored !== undefined}>
                        {' · '}changes after a reload
                      </Show>
                    </div>
                  </div>
                  <Tabs
                    aria-label={`Override ${row.id}`}
                    size="xs"
                    touch="grouped"
                    options={OVERRIDE_OPTIONS}
                    disabled={readOnly() || !row.overridable}
                    value={storedOverride(row)}
                    onChange={(choice) =>
                      act('setOverride', {
                        id: row.id,
                        value: choice === 'none' ? null : choice === 'on',
                      })
                    }
                  />
                </li>
              )}
            </For>
          </ul>
        </div>
      </Match>
    </Switch>
  );
}
