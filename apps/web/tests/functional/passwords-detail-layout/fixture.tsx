import '../../../src/index.css';
import { PasswordsProvider } from '@app/features/passwords/context/passwords-context';
import type { PasswordItem } from '@app/features/passwords/core/types';
import { createFakePasswordSource } from '@app/features/passwords/tests/fake-source';
import {
  FIXTURE_SCOPE,
  noImport,
} from '@app/features/passwords/tests/fixture-scope';
import { VaultView } from '@app/features/passwords/views/vault-view';
import { macroDarkTheme } from '@app/features/theme/themes/macro-dark';
import { macroLightTheme } from '@app/features/theme/themes/macro-light';
import { themeCssVars } from '@app/features/theme/utils/themeCssVars';
import { SplitPanel } from '@components/app/split-panel';
import { UserContextProvider } from '@core/context/user';
import { isTouchDevice } from '@core/mobile/isTouchDevice';
import { fireAndForget } from '@core/util/fireAndForget';
import { authKeys } from '@queries/auth/keys';
import { queryClient } from '@queries/client';
import { QueryClientProvider } from '@tanstack/solid-query';
import { DragDropProvider } from '@thisbeyond/solid-dnd';
import { createSignal } from 'solid-js';
import { render } from 'solid-js/web';

const search = new URLSearchParams(location.search);
const themeMode = search.get('theme') === 'light' ? 'light' : 'dark';
const initialWidth = search.get('width');
const initialSelect = search.get('select') ?? undefined;

const theme = themeMode === 'light' ? macroLightTheme : macroDarkTheme;
for (const [key, token] of Object.entries(themeCssVars(theme)))
  document.documentElement.style.setProperty(key, token);
document.documentElement.dataset.themeLight = String(themeMode === 'light');
document.documentElement.dataset.touchDevice = String(isTouchDevice());

const CREATED_AT = '2026-12-10T10:00:00.000Z';
const UPDATED_AT = '2026-12-14T10:00:00.000Z';

const ITEM_PRIMARY: PasswordItem = {
  id: '019a0000-0000-7000-8000-000000000001',
  teamId: 'fixture-team',
  name: 'example.com',
  kind: 'login',
  url: 'https://example.com',
  folderId: null,
  favorite: false,
  version: 1,
  hasTotp: false,
  shared: false,
  shareCount: 0,
  canManage: true,
  canEdit: true,
  sharedWithTeam: false,
  credentialUse: null,
  createdAt: CREATED_AT,
  updatedAt: UPDATED_AT,
  lastUsedAt: null,
};

const ITEM_FAVORITE: PasswordItem = {
  id: '019a0000-0000-7000-8000-000000000002',
  teamId: 'fixture-team',
  name: 'Billing Portal',
  kind: 'login',
  url: 'https://billing.example.com',
  folderId: null,
  favorite: true,
  version: 1,
  hasTotp: false,
  shared: true,
  shareCount: 1,
  canManage: true,
  canEdit: true,
  sharedWithTeam: true,
  credentialUse: null,
  createdAt: CREATED_AT,
  updatedAt: UPDATED_AT,
  lastUsedAt: null,
};

const source = createFakePasswordSource([
  {
    item: ITEM_PRIMARY,
    values: {
      username: 'user@example.com',
      password: 'correct-horse-battery-staple',
      notes: 'Synthetic credential for layout testing',
      fields: [],
    },
  },
  {
    item: ITEM_FAVORITE,
    values: {
      username: 'billing@example.com',
      password: 'another-synthetic-secret',
      notes: '',
      fields: [],
    },
  },
]);

fireAndForget(
  source.metadata.createFolder('Engineering', null),
  'passwords-fixture'
);

queryClient.setQueryData(authKeys.userInfo.queryKey, {
  id: 'macro|owner@example.com',
  email: 'owner@example.com',
  authenticated: true,
});

const [paneWidth, setPaneWidth] = createSignal<number | undefined>(
  initialWidth ? Number(initialWidth) : undefined
);

declare global {
  interface Window {
    __setPaneWidth?: (width: number | undefined) => void;
  }
}
window.__setPaneWidth = setPaneWidth;

function Fixture() {
  return (
    <div
      class="flex bg-page text-ink"
      classList={{
        'h-dvh': paneWidth() !== undefined,
        'h-screen w-screen': paneWidth() === undefined,
      }}
      style={
        paneWidth() !== undefined ? { width: `${paneWidth()}px` } : undefined
      }
    >
      <div class="flex min-h-0 min-w-0 flex-1 flex-col bg-panel">
        <DragDropProvider>
          <SplitPanel.Root>
            <SplitPanel.Body>
              <PasswordsProvider
                value={{
                  scope: FIXTURE_SCOPE,
                  source,
                  metadata: source.metadata,
                  recipients: () => [],
                  recipientsLoading: () => false,
                  recipientsError: () => false,
                  writeClipboard: async () => {},
                  displayName: (accountId) => accountId.replace(/^macro\|/, ''),
                  ...noImport(),
                }}
              >
                <VaultView
                  focus={
                    initialSelect
                      ? { itemId: initialSelect, focusRequestId: 1 }
                      : undefined
                  }
                />
              </PasswordsProvider>
            </SplitPanel.Body>
          </SplitPanel.Root>
        </DragDropProvider>
      </div>
    </div>
  );
}

const root = document.getElementById('root');
if (root)
  render(
    () => (
      <QueryClientProvider client={queryClient}>
        <UserContextProvider>
          <Fixture />
        </UserContextProvider>
      </QueryClientProvider>
    ),
    root
  );
