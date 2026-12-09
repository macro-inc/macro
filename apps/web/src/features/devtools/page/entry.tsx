import '../../../index.css';
import '@fontsource-variable/inter';
import '@fontsource-variable/roboto-mono';
import { openDevtoolsChannel } from '@app/lib/devtools/remote/protocol';
import {
  createRemoteClient,
  type RemoteDevtoolsClient,
} from '@app/lib/devtools/remote/remote-client';
import { isTouchDevice } from '@core/mobile/isTouchDevice';
import { getPlatform } from '@core/util/platform';
import { applyTheme, resolveActiveThemeId } from '@theme/utils/themeUtils';
import { Button } from '@ui';
import { createEffect, createSignal, For, onCleanup, Show } from 'solid-js';
import { render } from 'solid-js/web';
import { DevtoolsPanel } from '../components/DevtoolsPanel';
import { createDevtoolsShell, DevtoolsShellContext } from '../primitives/shell';

/** A Macro tab that has devtools on, as it announced itself. */
type MacroTab = { tabId: string; title: string; url: string };

/**
 * Devtools in its own browser window, fed by a Macro tab that has devtools
 * on. `?attach=<tabId>` names the tab. Without it the page lists the tabs
 * that answer, and attaches to the one the user picks.
 *
 * The page asks no gate of its own: only a tab the gate allows answers it.
 */
function DevtoolsPage() {
  const [tabs, setTabs] = createSignal<MacroTab[]>([]);
  const [attachedId, setAttachedId] = createSignal(
    new URLSearchParams(location.search).get('attach')
  );
  const [client, setClient] = createSignal<RemoteDevtoolsClient>();

  const channel = openDevtoolsChannel((message) => {
    if (message.type === 'bye')
      setTabs((known) => known.filter((tab) => tab.tabId !== message.tabId));
    if (message.type !== 'hello') return;

    const { tabId, title, url } = message;
    setTabs((known) => [
      ...known.filter((tab) => tab.tabId !== tabId),
      { tabId, title, url },
    ]);
    if (tabId !== attachedId()) return;

    // The only place a client is made. After the tab reloads, its new page
    // forwards nothing until it is asked again, so the tabs start over on a
    // new client.
    client()?.close();
    setClient(createRemoteClient(tabId));
  });
  const askWho = () => channel.post({ type: 'who' });

  const pick = (tabId: string) => {
    setAttachedId(tabId);
    // A reload of this window attaches to the same tab.
    history.replaceState(null, '', `?attach=${encodeURIComponent(tabId)}`);
    askWho();
  };

  // The tab stops forwarding to a window that goes. A window the browser
  // kept for Back asks again when it comes back.
  const onHide = () => client()?.close();
  const onShow = (event: PageTransitionEvent) => {
    if (event.persisted) askWho();
  };
  window.addEventListener('pagehide', onHide);
  window.addEventListener('pageshow', onShow);
  onCleanup(() => {
    window.removeEventListener('pagehide', onHide);
    window.removeEventListener('pageshow', onShow);
    client()?.close();
    channel.close();
  });
  askWho();

  const attachedTab = () => tabs().find((tab) => tab.tabId === attachedId());
  createEffect(() => {
    const title = attachedTab()?.title;
    document.title = title ? `Devtools · ${title}` : 'Devtools · Macro';
  });

  return (
    <div class="flex h-dvh flex-col">
      <Show
        when={client()}
        fallback={
          <main class="flex flex-col gap-3 p-4 text-sm">
            <h1 class="text-base font-medium">Devtools</h1>
            <Show when={attachedId() !== null}>
              <p class="text-ink-muted">
                Waiting for the Macro tab to answer. It answers when it loads
                with devtools on.
              </p>
            </Show>
            <Show
              when={tabs().length > 0}
              fallback={
                <p class="text-ink-muted">No Macro tab has devtools on.</p>
              }
            >
              <ul aria-label="Macro tabs" class="flex flex-col gap-1">
                <For each={tabs()}>
                  {(tab) => (
                    <li class="flex items-center gap-2">
                      <Button
                        variant="secondary"
                        size="sm"
                        onClick={() => pick(tab.tabId)}
                      >
                        {tab.title || 'Untitled tab'}
                      </Button>
                      <span class="truncate text-ink-muted">{tab.url}</span>
                    </li>
                  )}
                </For>
              </ul>
            </Show>
          </main>
        }
      >
        {(attached) => (
          <DevtoolsShellContext.Provider value={createDevtoolsShell(attached)}>
            <Show when={!attachedTab()}>
              <div
                role="status"
                class="flex shrink-0 items-center justify-between gap-2 border-b border-edge-muted py-1 pl-3 pr-1 text-xs text-ink-muted"
              >
                <span class="truncate">
                  The Macro tab closed or is reloading. Devtools attaches again
                  when it is back.
                </span>
                {/* A fresh load, so no client or tab of the last one is left. */}
                <Button
                  variant="ghost"
                  size="xs"
                  onClick={() => location.assign(location.pathname)}
                >
                  Pick another tab
                </Button>
              </div>
            </Show>
            <DevtoolsPanel />
          </DevtoolsShellContext.Provider>
        )}
      </Show>
    </div>
  );
}

document.documentElement.dataset.platform = getPlatform();
document.documentElement.dataset.touchDevice = String(isTouchDevice());
applyTheme(resolveActiveThemeId());

const root = document.getElementById('root');
if (root) render(() => <DevtoolsPage />, root);
