import { SearchBar } from '@app/components/view-shell/SearchBar';
import type { DevtoolsClient, Json } from '@app/lib/devtools';
import { fireAndForget } from '@core/util/fireAndForget';
import { Button, Skeleton, Tabs } from '@ui';
import { createSignal, For, Match, onCleanup, Show, Switch } from 'solid-js';
import { createStore, reconcile } from 'solid-js/store';
import {
  type FlagRow,
  type FlagsSnapshot,
  flagsSnapshotSchema,
  rowOverride,
  rowUnsaved,
} from '../../core/flags';

const SOURCE = 'flags';
const REFRESH_MS = 1000;

const ORIGIN_LABELS: Record<FlagRow['origin'], string> = {
  override: 'flagPig override',
  declared: 'feature-flags.json',
  flagpig: "flagPig's last answer",
  posthog: 'PostHog',
  env: 'env',
  default: 'default',
  unanswered: 'no answer',
};

const OVERRIDE_OPTIONS = [
  { value: 'on', label: 'On' },
  { value: 'off', label: 'Off' },
  { value: 'none', label: 'None' },
] as const;

type Override = (typeof OVERRIDE_OPTIONS)[number]['value'];

function overrideChoice(row: FlagRow): Override {
  const override = rowOverride(row);
  if (override === null) return 'none';
  return override ? 'on' : 'off';
}

/** What a row's subtitle adds after its origin. */
function rowDetails(row: FlagRow): string[] {
  const details: string[] = [];
  if (row.origin === 'override' && row.declared !== undefined)
    details.push(`declared ${row.declared ? 'on' : 'off'}`);
  if (rowUnsaved(row)) {
    details.push(
      row.saved === null || row.saved === undefined
        ? 'unsaved'
        : `unsaved (saved ${row.saved ? 'on' : 'off'})`
    );
  }
  if (row.kind === 'env') details.push('build setting');
  return details;
}

/**
 * Every feature flag with what decided it. On a local stack its remote flags
 * are flagPig's: a control flips one there at once, for the web app and the
 * services alike, and Save overrides writes them to the checkout's
 * `feature-flags.json.local`. Elsewhere it is read only.
 */
export default function FlagsTab(props: { client: DevtoolsClient }) {
  // `unavailable`: the client has no flags snapshot this tab can read.
  const [status, setStatus] = createSignal<'loading' | 'ready' | 'unavailable'>(
    'loading'
  );
  const [rows, setRows] = createStore<FlagRow[]>([]);
  const [state, setState] = createStore<Omit<FlagsSnapshot, 'flags'>>({
    source: 'posthog',
    writable: false,
    unsaved: false,
  });
  const [query, setQuery] = createSignal('');
  const [onlyOverridden, setOnlyOverridden] = createSignal(false);
  // A capture file has no flagPig to change.
  const writable = () => props.client.kind !== 'file' && state.writable;

  const load = async () => {
    const parsed = flagsSnapshotSchema.safeParse(
      await props.client.snapshot(SOURCE)
    );
    if (parsed.success) {
      const { flags, ...rest } = parsed.data;
      // Keyed by id, so a row and its control stay mounted across a change.
      setRows(reconcile(flags, { key: 'id' }));
      setState(reconcile(rest));
    }
    setStatus(parsed.success ? 'ready' : 'unavailable');
  };
  fireAndForget(load(), 'devtools');
  // flagPig changes under the tab (its dashboard, `just flagpig`, a quick
  // control). A capture file's snapshot does not change.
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

  const overridden = () => rows.filter((row) => row.origin === 'override');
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
          <Show when={state.note}>
            {(note) => (
              <p
                data-testid="flags-note"
                class="shrink-0 border-b border-edge-muted px-3 py-1.5 text-xs text-ink-muted"
              >
                {note()}
              </p>
            )}
          </Show>
          <Show when={writable() && state.unsaved}>
            <div
              data-testid="flags-unsaved-bar"
              class="flex shrink-0 items-center justify-between gap-2 border-b border-edge-muted py-1 pl-3 pr-1 text-xs text-ink-muted"
            >
              <span>Unsaved overrides: they last until flagPig restarts.</span>
              <Button size="xs" onClick={() => act('save')}>
                Save overrides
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
              disabled={!writable() || overridden().length === 0}
              onClick={() => act('clearOverrides')}
            >
              Clear
            </Button>
            <Button
              size="sm"
              disabled={!writable() || !state.unsaved}
              onClick={() => act('save')}
            >
              Save overrides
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
                      {rowDetails(row)
                        .map((detail) => ` · ${detail}`)
                        .join('')}
                    </div>
                  </div>
                  <Tabs
                    aria-label={`Override ${row.id}`}
                    size="xs"
                    touch="grouped"
                    options={OVERRIDE_OPTIONS}
                    disabled={!writable() || !row.overridable}
                    value={overrideChoice(row)}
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
