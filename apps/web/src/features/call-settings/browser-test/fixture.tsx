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
import { RecordingConsentNotice } from '../../channel/Call/components/RecordingConsentNotice';
import { RecordingIndicator } from '../../channel/Call/components/RecordingIndicator';
import { createRecordingConsent } from '../../channel/Call/primitives/create-recording-consent';
import { macroDarkTheme } from '../../theme/themes/macro-dark';
import { macroLightTheme } from '../../theme/themes/macro-light';
import { themeCssVars } from '../../theme/utils/themeCssVars';
import { CallSettings } from '../call-settings';
import { answerCallServiceInPage } from './preview-service';

// `?dark` renders in the dark theme; `?view=join` is a participant joining;
// `?preview` answers the call service in the page (see preview-service.ts).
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
if (params.has('preview')) answerCallServiceInPage(CALL_ID);

/**
 * A participant joining a call over the real join request, with the real
 * consent gate, notice and Recording pill the call surfaces mount; only the
 * media connection is a stand-in: the microphone they would publish.
 */
function Join() {
  const [activeCallId, setActiveCallId] = createSignal<string | null>(null);
  const [microphone, setMicrophone] = createSignal(false);
  const consent = createRecordingConsent();
  const join = async () => {
    const token = await requestCallToken(CALL_ID);
    consent.connecting(token);
    setActiveCallId(token.callId);
    // Joins with the microphone on, unless the call asks for consent first.
    if (consent.hasConsent(token.callId)) setMicrophone(true);
    else consent.joined(token.callId, { microphone: true, camera: false });
  };
  const toggleMicrophone = (callId: string) => {
    if (microphone()) return setMicrophone(false);
    if (!consent.hasConsent(callId))
      return consent.attempted(callId, 'microphone');
    setMicrophone(true);
  };
  return (
    <div class="flex flex-col items-start gap-4 p-8 text-ink">
      <Show
        when={activeCallId()}
        fallback={
          <>
            <p>Not in a call</p>
            <Button onClick={() => fireAndForget(join(), 'fixture')}>
              Join call
            </Button>
          </>
        }
      >
        {(callId) => (
          <>
            <RecordingIndicator
              status={consent.recorded(callId()) ? 'recording' : 'off'}
            />
            <p>In the call</p>
            <p>{microphone() ? 'Microphone on' : 'Microphone off'}</p>
            <Button onClick={() => toggleMicrophone(callId())}>
              {microphone() ? 'Mute' : 'Unmute'}
            </Button>
            <RecordingConsentNotice
              open={consent.noticeOpen(callId())}
              disconnecting={false}
              onJoin={() => {
                if (consent.consent(callId()).microphone) setMicrophone(true);
              }}
              onDisconnect={() => setActiveCallId(null)}
            />
          </>
        )}
      </Show>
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
