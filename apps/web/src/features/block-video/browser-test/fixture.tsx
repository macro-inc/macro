/**
 * The video review over a bundled clip and comments kept in memory, under
 * the providers the app shell gives every page; no authentication, storage,
 * or message service. `?readonly` is a viewer who may not comment, `?seed`
 * starts with a few comments from someone else, and `?width=` sets the
 * width of the pane.
 */

import '@app/index.css';
import { applyTheme } from '@app/features/theme/utils/themeUtils';
import { AnalyticsContextProvider } from '@app/lib/analytics/analytics-context';
import { PosthogProvider } from '@app/lib/analytics/posthog';
import { initializeLexical } from '@core/component/LexicalMarkdown/init';
import { ChannelDirectoryProvider } from '@core/context/channels';
import { EmailLinksContextProvider } from '@core/context/emailLinks';
import { QuickAccessProvider } from '@core/context/quickAccess/QuickAccessProvider';
import { UserContextProvider } from '@core/context/user';
import { useHotKeyRoot } from '@core/hotkey/hotkeys';
import { isTouchDevice } from '@core/mobile/isTouchDevice';
import { EntityProvider } from '@entity';
import { MaybeTauriProvider } from '@macro/tauri';
import { authKeys, type UserInfoData } from '@queries/auth/user-info';
import { staticChannelDirectory } from '@queries/channel/directory';
import { queryClient } from '@queries/client';
import { Router } from '@solidjs/router';
import { QueryClientProvider } from '@tanstack/solid-query';
import { render } from 'solid-js/web';
import { VideoReview } from '../video-review';
import { createMemoryComments, FIXTURE_ME } from './memory-comments';
import sampleUrl from './sample.webm?url';

const params = new URLSearchParams(location.search);
document.documentElement.dataset.touchDevice = String(isTouchDevice());
applyTheme(params.get('theme') === 'light' ? 'Macro Light' : 'Macro Dark');
initializeLexical();

// The signed-in person, as the app's identity query would answer.
queryClient.setQueryData(authKeys.userInfo.queryKey, {
  authenticated: true,
  id: FIXTURE_ME,
  permissions: [],
} as unknown as UserInfoData);

const comments = createMemoryComments({ canComment: !params.has('readonly') });

if (params.has('seed')) {
  comments.arrive('The logo is cut off on the left here', {
    timeMs: 4000,
    region: { x: 0.05, y: 0.1, width: 0.3, height: 0.35 },
  });
  comments.arrive('Hold this shot a beat longer', {
    timeMs: 9500,
    region: null,
  });
  comments.arrive('Same note as above', { timeMs: 9600, region: null });
  comments.arrive('Music comes in too loud', { timeMs: 15_000, region: null });
  comments.arrive('Great cut overall, nearly there', null);
}

declare global {
  interface Window {
    videoFixture: typeof comments;
  }
}
window.videoFixture = comments;

function Fixture() {
  useHotKeyRoot();

  return (
    <QueryClientProvider client={queryClient}>
      <MaybeTauriProvider>
        <AnalyticsContextProvider>
          <PosthogProvider>
            <EntityProvider>
              <UserContextProvider>
                <EmailLinksContextProvider>
                  <ChannelDirectoryProvider
                    directory={staticChannelDirectory(() => [])}
                  >
                    <QuickAccessProvider>
                      <main class="flex h-dvh flex-col bg-page text-ink">
                        <div
                          class="min-h-0 flex-1 overflow-hidden"
                          style={{ width: params.get('width') ?? '100%' }}
                        >
                          <VideoReview
                            videoUrl={
                              params.has('unsupported') ? undefined : sampleUrl
                            }
                            fileType="webm"
                            comments={comments.store}
                          />
                        </div>
                      </main>
                    </QuickAccessProvider>
                  </ChannelDirectoryProvider>
                </EmailLinksContextProvider>
              </UserContextProvider>
            </EntityProvider>
          </PosthogProvider>
        </AnalyticsContextProvider>
      </MaybeTauriProvider>
    </QueryClientProvider>
  );
}

const root = document.getElementById('root');
if (!root) throw new Error('Missing fixture root');

render(() => <Router root={() => <Fixture />}>{[]}</Router>, root);
