import '@fontsource-variable/inter';
import '../../../../index.css';
import { isTouchDevice } from '@core/mobile/isTouchDevice';
import { Badge } from '@ui';
import { For, Show } from 'solid-js';
import { render } from 'solid-js/web';
import { macroDarkTheme } from '../../../theme/themes/macro-dark';
import { macroLightTheme } from '../../../theme/themes/macro-light';
import { themeCssVars } from '../../../theme/utils/themeCssVars';
import {
  IntegrationListRow,
  type IntegrationStatus,
  IntegrationsTable,
} from '../../connections/integrations-list';
import { ConnectorsOutageNotice } from '../../connections/outage-banner';
import { ConnectAction } from '../../integration-ui';
import { SettingsPage, SettingsSheetContext } from '../../primitives';

// `?width=<px>` sizes the page like a split pane, or a phone's Settings sheet
// on touch; `?dark` uses the dark theme; `?outage` shows the outage notice.
const params = new URLSearchParams(window.location.search);
const dark = params.has('dark');
const outage = params.has('outage');
const width = params.get('width');
for (const [key, token] of Object.entries(
  themeCssVars(dark ? macroDarkTheme : macroLightTheme)
))
  document.documentElement.style.setProperty(key, token);
document.documentElement.style.colorScheme = dark ? 'dark' : 'light';
document.documentElement.dataset.themeLight = String(!dark);
document.documentElement.dataset.touchDevice = String(isTouchDevice());

type Row = {
  name: string;
  beta?: boolean;
  kind: 'native' | 'mcp';
  description: string;
  categories: string[];
  status: IntegrationStatus;
  statusLabel?: string;
  actions: string[];
};

/** The shapes of the real list's rows: its widest actions and badges. */
const ROWS: Row[] = [
  {
    name: 'Gmail',
    kind: 'native',
    description: 'ada@example.com, grace@example.com',
    categories: ['Email', 'Calendar'],
    status: 'connected',
    statusLabel: '3 accounts',
    actions: ['Add account', 'Manage'],
  },
  {
    name: 'Outlook',
    beta: true,
    kind: 'native',
    description: 'ada@example.org',
    categories: ['Email', 'Calendar'],
    status: 'connected',
    actions: ['Add account', 'Manage'],
  },
  {
    name: 'Slack',
    kind: 'mcp',
    description: 'Macro AI can search conversations and post replies',
    categories: ['Chat', 'Agent tools'],
    status: 'available',
    actions: ['Import', 'Connect'],
  },
  {
    name: 'Claude Code, Codex, and ChatGPT',
    kind: 'mcp',
    description: 'Use your Macro workspace from Claude Code, Codex and ChatGPT',
    categories: ['AI apps'],
    status: 'available',
    actions: ['Set up'],
  },
];

function Actions(props: { labels: string[] }) {
  return (
    <For each={props.labels}>
      {(label) => (
        <ConnectAction
          label={label}
          onClick={() => {}}
          variant={
            label === 'Manage' || label === 'Set up' ? 'neutral' : 'connect'
          }
        />
      )}
    </For>
  );
}

const root = document.getElementById('root');
if (root)
  render(
    () => (
      <div
        data-pane
        class="h-dvh"
        style={{ width: width ? `${width}px` : '100%' }}
      >
        <SettingsSheetContext.Provider value={isTouchDevice()}>
          <SettingsPage
            title="Integrations"
            bodyClass="mt-6 gap-4"
            contentClass="max-w-none px-8"
          >
            <Show when={outage}>
              <ConnectorsOutageNotice />
            </Show>
            <IntegrationsTable>
              <For each={ROWS}>
                {(row) => (
                  <IntegrationListRow
                    icon={<span class="block size-5 rounded bg-ink/15" />}
                    name={row.name}
                    badge={
                      row.beta ? (
                        <Badge variant="outline" size="xs">
                          Beta
                        </Badge>
                      ) : undefined
                    }
                    kind={row.kind}
                    description={row.description}
                    categories={row.categories}
                    status={row.status}
                    statusLabel={row.statusLabel}
                  >
                    <Actions labels={row.actions} />
                  </IntegrationListRow>
                )}
              </For>
            </IntegrationsTable>
          </SettingsPage>
        </SettingsSheetContext.Provider>
      </div>
    ),
    root
  );
