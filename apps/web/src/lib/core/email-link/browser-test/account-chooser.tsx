// The real add-inbox flow, started the way a calendar entry point and the
// universal composer's Connect Google start it. The test answers the auth
// service's token and provider reads and aborts every other request.
import '@app/index.css';
import { applyTheme } from '@app/features/theme/utils/themeUtils';
import { UserContextProvider } from '@core/context/user';
import { useAddInboxFlow } from '@core/email-link';
import { authKeys } from '@queries/auth/keys';
import { queryClient } from '@queries/client';
import { QueryClientProvider } from '@tanstack/solid-query';
import { Button, ImperativeDialogHost } from '@ui';
import { createSignal } from 'solid-js';
import { render } from 'solid-js/web';

queryClient.setQueryData(authKeys.userInfo.queryKey, {
  id: 'macro|chooser@example.test',
  email: 'chooser@example.test',
  authenticated: true,
});

applyTheme('Macro Dark');

function Fixture() {
  const startAddInbox = useAddInboxFlow();
  const [ended, setEnded] = createSignal(0);
  const start = async (options: Parameters<typeof startAddInbox>[0]) => {
    await startAddInbox(options);
    setEnded((count) => count + 1);
  };
  return (
    <div class="flex flex-col items-start gap-3 bg-page p-6">
      <Button
        onClick={() =>
          start({ scopes: 'gmail_and_calendar', purpose: 'calendar' })
        }
      >
        From Calendar
      </Button>
      <Button
        onClick={() =>
          start({
            scopes: 'gmail_and_calendar',
            emailAddress: 'chooser@example.test',
          })
        }
      >
        From the composer
      </Button>
      <output data-testid="ended">{ended()}</output>
      <ImperativeDialogHost />
    </div>
  );
}

const root = document.getElementById('root');
if (!root) throw new Error('Fixture root missing');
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
