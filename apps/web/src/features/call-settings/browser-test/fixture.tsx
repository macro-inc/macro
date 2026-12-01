import '@fontsource-variable/inter';
import '../../../index.css';
import { ToastRegion } from '@core/component/Toast/ToastRegion';
import { UserContextProvider } from '@core/context/user';
import { isTouchDevice } from '@core/mobile/isTouchDevice';
import { fireAndForget } from '@core/util/fireAndForget';
import { authKeys } from '@queries/auth/keys';
import { requestCallToken } from '@queries/call/call';
import { queryClient } from '@queries/client';
import { QueryClientProvider } from '@tanstack/solid-query';
import { Button, ImperativeDialogHost } from '@ui';
import { Layer } from '@ui/components/Layer';
import { createSignal, Show } from 'solid-js';
import { render } from 'solid-js/web';
import { RecordingNotice } from '../../channel/Call/components/RecordingNotice';
import { createRecordingNotice } from '../../channel/Call/primitives/create-recording-notice';
import { macroDarkTheme } from '../../theme/themes/macro-dark';
import { macroLightTheme } from '../../theme/themes/macro-light';
import { themeCssVars } from '../../theme/utils/themeCssVars';
import { CallSettings } from '../call-settings';

// `?dark` renders in the dark theme; `?view=join` is a participant joining.
const params = new URLSearchParams(window.location.search);
const dark = params.has('dark');
for (const [key, token] of Object.entries(
  themeCssVars(dark ? macroDarkTheme : macroLightTheme)
))
  document.documentElement.style.setProperty(key, token);
document.documentElement.style.colorScheme = dark ? 'dark' : 'light';
document.documentElement.dataset.themeLight = String(!dark);
document.documentElement.dataset.touchDevice = String(isTouchDevice());

queryClient.setQueryData(authKeys.userInfo.queryKey, {
  id: 'macro|ada@example.com',
  email: 'ada@example.com',
  authenticated: true,
});

const CALL_ID = '0198a1b2-c3d4-7e5f-8061-728394a5b6c7';

/**
 * A participant joining a call over the real join request and the notice the
 * call surfaces mount; only the media connection is a stand-in.
 */
function Join() {
  const [activeCallId, setActiveCallId] = createSignal<string | null>(null);
  const [left, setLeft] = createSignal(false);
  const notice = createRecordingNotice({
    connect: async (token) => {
      setActiveCallId(token.callId);
    },
    activeCallId,
  });
  const join = async () => {
    setLeft(false);
    await notice.connectWithToken(await requestCallToken(CALL_ID));
  };
  return (
    <div class="flex flex-col items-start gap-4 p-8 text-ink">
      <Show
        when={activeCallId()}
        fallback={
          <>
            <p>{left() ? 'You left the call' : 'Not in a call'}</p>
            <Button onClick={() => fireAndForget(join(), 'fixture')}>
              Join call
            </Button>
          </>
        }
      >
        <p>In the call</p>
      </Show>
      <RecordingNotice
        open={notice.open()}
        onContinue={notice.dismiss}
        onLeave={() => {
          notice.dismiss();
          setActiveCallId(null);
          setLeft(true);
        }}
      />
    </div>
  );
}

const root = document.getElementById('root');
if (root)
  render(
    () => (
      <QueryClientProvider client={queryClient}>
        <UserContextProvider>
          <Layer>
            <div class="mx-auto h-dvh max-w-3xl">
              <Show
                when={params.get('view') === 'join'}
                fallback={<CallSettings />}
              >
                <Join />
              </Show>
            </div>
            <ImperativeDialogHost />
            <ToastRegion />
          </Layer>
        </UserContextProvider>
      </QueryClientProvider>
    ),
    root
  );
