import '@fontsource-variable/inter';
import '../../../src/index.css';
import { fireAndForget } from '@core/util/fireAndForget';
import { QueryClientProvider } from '@tanstack/solid-query';
import { render } from 'solid-js/web';
import { DatabaseCard } from '../../../src/lib/core/component/LexicalMarkdown/component/decorator/DatabaseCard';
import { UserContextProvider } from '../../../src/lib/core/context/user';
import {
  authKeys,
  type UserInfoData,
} from '../../../src/lib/queries/auth/user-info';
import { queryClient } from '../../../src/lib/queries/client';
import { databasesKeys } from '../../../src/lib/queries/storage/keys';

const databaseId = '00000000-0000-4000-8000-000000000042';
const userId = 'macro|reader@example.com';
const viewer: UserInfoData = {
  authenticated: true,
  id: userId,
  userId,
  email: 'reader@example.com',
  name: 'Reader',
  permissions: [],
  licenseStatus: 'active',
  tutorialComplete: true,
  isAgent: false,
  hasChromeExt: false,
  hasTrialed: false,
  aiDataConsent: false,
  referralCode: '',
  createdAt: undefined,
  group: undefined,
};

queryClient.setQueryData(authKeys.userInfo.queryKey, viewer);

render(
  () => (
    <QueryClientProvider client={queryClient}>
      <UserContextProvider>
        <main class="mx-auto max-w-3xl p-3">
          <DatabaseCard
            blockName="database"
            documentId={databaseId}
            documentName="Private serialized title"
            key="database"
            theme={{}}
          />
          <button
            type="button"
            onClick={() =>
              fireAndForget(
                queryClient.invalidateQueries({
                  queryKey: databasesKeys.detail(databaseId).queryKey,
                }),
                'database-test'
              )
            }
          >
            Refresh database
          </button>
        </main>
      </UserContextProvider>
    </QueryClientProvider>
  ),
  document.getElementById('root')!
);
