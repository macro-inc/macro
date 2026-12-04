import '@fontsource-variable/inter';
import '../../../index.css';
import { isTouchDevice } from '@core/mobile/isTouchDevice';
import { authKeys } from '@queries/auth/keys';
import { queryClient } from '@queries/client';
import { QueryClientProvider } from '@tanstack/solid-query';
import { render } from 'solid-js/web';
import { SetupBanner } from '../../calendar-view/components/SetupStatus';
import { VIEWER_ID } from './stubs/user-context';

document.documentElement.dataset.touchDevice = String(isTouchDevice());
// Account-scoped reads (the viewer's inboxes) check the signed-in identity.
queryClient.setQueryData(authKeys.userInfo.queryKey, {
  id: VIEWER_ID,
  authenticated: true,
});

/** The setup banner shown above the calendar grid, over the real inbox and calendar queries. */
function Fixture() {
  return (
    <QueryClientProvider client={queryClient}>
      <main class="w-[720px] bg-page py-2 text-ink">
        <SetupBanner data={undefined} />
      </main>
    </QueryClientProvider>
  );
}

const root = document.getElementById('root');
if (root) render(() => <Fixture />, root);
