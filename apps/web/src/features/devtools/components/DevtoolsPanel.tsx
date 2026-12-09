import type { DevtoolsSourceInfo } from '@app/lib/devtools';
import { devtoolsTabId } from '@app/lib/devtools/remote/bridge';
import { fireAndForget } from '@core/util/fireAndForget';
import { isTauri } from '@core/util/platform';
import ArrowSquareOutIcon from '@icon/system/regular/arrow-square-out.svg';
import { Telemetry } from '@macro-inc/observability';
import { Button, Skeleton, TabSelector } from '@ui';
import {
  createEffect,
  createMemo,
  createSignal,
  ErrorBoundary,
  For,
  on,
  Show,
  Suspense,
} from 'solid-js';
import { Dynamic } from 'solid-js/web';
import type { DevtoolsTab } from '../core/tab';
import { setDevtoolsWindow, useDevtoolsShell } from '../primitives/shell';
import { GenericTab } from './GenericTab';

const DEFINED_TABS = Object.values(
  import.meta.glob<{ default: DevtoolsTab }>('../tabs/*/definition.ts', {
    eager: true,
  })
)
  .map((module) => module.default)
  .sort((a, b) => a.order - b.order);

type ShownTab = Pick<DevtoolsTab, 'id' | 'title' | 'component' | 'mark'>;

/**
 * The devtools tabs for the shell's client: each defined tab by `order`, then
 * a generic tab for every source that has no tab of its own.
 */
export function DevtoolsPanel() {
  const shell = useDevtoolsShell();
  const [sources, setSources] = createSignal<DevtoolsSourceInfo[]>([]);
  const [selected, setSelected] = createSignal<string>();

  createEffect(
    on(shell.client, (client) => {
      // The last client's generic tabs must not read from this one.
      setSources([]);
      const load = async () => {
        const listed = await client.sources();
        // A slow answer must not replace the sources of a newer client.
        if (shell.client() !== client) return;
        const wanted = selected();
        setSources(listed);
        // A selected generic tab left with the last client's sources. When
        // it comes back, the tab list has not registered it yet and selects
        // its first tab instead: select it again.
        setSelected(wanted);
      };
      fireAndForget(load(), 'devtools');
    })
  );

  const tabs = createMemo<ShownTab[]>(() => {
    const defined = DEFINED_TABS.filter((tab) => tab.available?.() ?? true);
    const generic = sources()
      .filter((source) => !DEFINED_TABS.some((tab) => tab.id === source.id))
      .map((source) => ({
        id: source.id,
        title: source.title,
        component: (props: Parameters<DevtoolsTab['component']>[0]) => (
          <GenericTab client={props.client} source={source.id} />
        ),
      }));

    return [...defined, ...generic];
  });

  // The selected tab can go away with its source: fall back to the first.
  const shown = () =>
    tabs().find((tab) => tab.id === selected())?.id ?? tabs()[0]?.id;

  // Only this page's own sources can go to another window, and a Tauri
  // window shares no channel with a browser.
  const canPopOut = () => shell.client().kind === 'local' && !isTauri();
  const popOut = () => {
    // The build's base has no trailing slash (`/app`); the dev server's is `/`.
    const base = import.meta.env.BASE_URL.replace(/\/$/, '');
    const opened = window.open(
      `${base}/devtools.html?attach=${devtoolsTabId()}`,
      'macro-devtools',
      'popup,width=960,height=640'
    );
    // Null when the browser blocked the window: the panel stays.
    if (opened) setDevtoolsWindow('minimized', true);
  };

  return (
    <div class="flex min-h-0 flex-1 flex-col">
      <Show when={shell.label() !== undefined}>
        <div
          data-testid="devtools-client-banner"
          class="flex shrink-0 items-center justify-between gap-2 border-b border-edge-muted py-1 pl-3 pr-1 text-xs text-ink-muted"
        >
          <span class="truncate">Showing {shell.label()}</span>
          <Button variant="ghost" size="xs" onClick={shell.resetClient}>
            Back to live
          </Button>
        </div>
      </Show>
      <Show
        when={tabs().length > 0}
        fallback={
          <p class="p-3 text-sm text-ink-muted">
            No devtools source is registered.
          </p>
        }
      >
        <TabSelector.Root
          value={shown()}
          onChange={setSelected}
          class="flex min-h-0 flex-1 flex-col"
        >
          <TabSelector class="shrink-0 border-b border-edge-muted px-2 py-1">
            <TabSelector.List aria-label="Devtools tabs">
              <For each={tabs()}>
                {(tab) => (
                  <TabSelector.Tab value={tab.id}>
                    {tab.title}
                    <Show when={tab.mark}>
                      {(mark) => (
                        // The live client: a capture file can be open while
                        // the page records. Keyed, so a new one starts it again.
                        <Show when={shell.live()} keyed>
                          {(client) => (
                            <Dynamic component={mark()} client={client} />
                          )}
                        </Show>
                      )}
                    </Show>
                  </TabSelector.Tab>
                )}
              </For>
            </TabSelector.List>
            <Show when={canPopOut()}>
              <Button
                variant="ghost"
                size="icon-xs"
                class="ml-auto shrink-0"
                aria-label="Open in a new window"
                tooltip="Open in a new window"
                onClick={popOut}
              >
                <ArrowSquareOutIcon class="size-3.5" />
              </Button>
            </Show>
          </TabSelector>
          <For each={tabs()}>
            {(tab) => (
              <TabSelector.Panel
                value={tab.id}
                class="flex min-h-0 flex-1 flex-col"
              >
                {/* A tab that throws must not take the app down with it. */}
                <ErrorBoundary
                  fallback={(error) => {
                    Telemetry.error(error, { surface: 'devtools' });
                    return (
                      <p class="p-3 text-sm text-ink-muted">
                        This tab failed. The error was reported.
                      </p>
                    );
                  }}
                >
                  <Suspense
                    fallback={
                      <Skeleton.Root label={`Loading ${tab.title}`}>
                        <Skeleton.Text lines={4} class="p-3" />
                      </Skeleton.Root>
                    }
                  >
                    {/* Keyed, so a tab starts again on a new client. */}
                    <Show when={shell.client()} keyed>
                      {(client) => (
                        <Dynamic component={tab.component} client={client} />
                      )}
                    </Show>
                  </Suspense>
                </ErrorBoundary>
              </TabSelector.Panel>
            )}
          </For>
        </TabSelector.Root>
      </Show>
    </div>
  );
}
