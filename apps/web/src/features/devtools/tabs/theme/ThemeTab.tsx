import type { DevtoolsClient, Json } from '@app/lib/devtools';
import { fireAndForget } from '@core/util/fireAndForget';
import { RadioGroup, Skeleton, Tabs } from '@ui';
import { createSignal, For, Match, onCleanup, Show, Switch } from 'solid-js';
import { createStore, reconcile } from 'solid-js/store';
import {
  THEME_SOURCE,
  type ThemeSnapshot,
  themeSnapshotSchema,
} from '../../core/theme';

const MODE_OPTIONS = [
  { value: 'light', label: 'Light' },
  { value: 'dark', label: 'Dark' },
  { value: 'system', label: 'System' },
] as const;

/** Says what decides the theme on screen. */
function modeSentence(theme: ThemeSnapshot): string {
  if (theme.mode === 'system')
    return `Follows the device, which is ${theme.system} now.`;
  return `Fixed to ${theme.mode} mode.`;
}

/**
 * The app's theme: the one on screen, a switch for light, dark or system
 * mode, and every theme the app offers to pick from.
 */
export default function ThemeTab(props: { client: DevtoolsClient }) {
  // `unavailable`: the client has no theme snapshot this tab can read.
  const [status, setStatus] = createSignal<'loading' | 'ready' | 'unavailable'>(
    'loading'
  );
  const [theme, setTheme] = createStore<ThemeSnapshot>({
    mode: 'system',
    system: 'light',
    current: '',
    light: '',
    dark: '',
    themes: [],
  });
  // A capture file has no page to change.
  const readOnly = () => props.client.kind === 'file';

  const load = async () => {
    const parsed = themeSnapshotSchema.safeParse(
      await props.client.snapshot(THEME_SOURCE)
    );
    // Keyed by id, so a theme's row keeps the focus when it is picked.
    if (parsed.success) setTheme(reconcile(parsed.data, { key: 'id' }));
    setStatus(parsed.success ? 'ready' : 'unavailable');
  };
  fireAndForget(load(), 'devtools');
  // Settings, the command menu and the device change the theme too.
  onCleanup(
    props.client.subscribe(THEME_SOURCE, () =>
      fireAndForget(load(), 'devtools')
    )
  );

  const act = (action: string, args: Json) => {
    const run = async () => {
      await props.client.act(THEME_SOURCE, action, args);
      await load();
    };
    fireAndForget(run(), 'devtools');
  };

  const currentName = () =>
    theme.themes.find((listed) => listed.id === theme.current)?.name ??
    'Unsaved theme';

  return (
    <Switch>
      <Match when={status() === 'loading'}>
        <Skeleton.Root label="Loading the theme">
          <Skeleton.Text lines={4} class="p-3" />
        </Skeleton.Root>
      </Match>
      <Match when={status() === 'unavailable'}>
        <p class="p-3 text-sm text-ink-muted">
          This client has no theme to show.
        </p>
      </Match>
      <Match when={status() === 'ready'}>
        <div class="min-h-0 flex-1 overflow-auto text-xs">
          <div class="flex flex-wrap items-center justify-between gap-x-3 gap-y-2 border-b border-edge-muted px-3 py-2">
            <div class="min-w-0">
              <div data-testid="theme-current" class="truncate text-sm">
                {currentName()}
              </div>
              <div data-testid="theme-mode" class="text-ink-muted">
                {modeSentence(theme)}
              </div>
            </div>
            <Tabs
              aria-label="Theme mode"
              size="xs"
              touch="grouped"
              options={MODE_OPTIONS}
              disabled={readOnly()}
              value={theme.mode}
              onChange={(mode) => act('setMode', mode)}
            />
          </div>
          <RadioGroup
            size="sm"
            class="gap-0"
            disabled={readOnly()}
            value={theme.current}
            onChange={(id) => act('setTheme', id)}
          >
            <div class="px-3 pt-2 pb-1 text-ink-muted">
              <RadioGroup.Label class="font-medium">Themes</RadioGroup.Label>
              <RadioGroup.Description>
                <Show
                  when={!readOnly()}
                  fallback="A capture file shows the theme the page had."
                >
                  Picking a theme fixes the mode to that theme's own.
                </Show>
              </RadioGroup.Description>
            </div>
            <For each={theme.themes}>
              {(listed) => (
                <RadioGroup.Item
                  value={listed.id}
                  class="border-b border-edge-muted px-3 py-1.5 not-touch:hover:bg-hover touch:min-h-11"
                >
                  <RadioGroup.ItemControl />
                  {/* The label stretches over its row, so a click anywhere picks the theme. */}
                  <RadioGroup.ItemLabel class="min-w-0 flex-1 truncate after:absolute after:inset-0">
                    {listed.name}
                  </RadioGroup.ItemLabel>
                  <RadioGroup.ItemDescription class="shrink-0 text-ink-muted">
                    {listed.mode}
                    <Show when={listed.id === theme.light}>
                      {' · '}light mode shows it
                    </Show>
                    <Show when={listed.id === theme.dark}>
                      {' · '}dark mode shows it
                    </Show>
                  </RadioGroup.ItemDescription>
                </RadioGroup.Item>
              )}
            </For>
          </RadioGroup>
        </div>
      </Match>
    </Switch>
  );
}
