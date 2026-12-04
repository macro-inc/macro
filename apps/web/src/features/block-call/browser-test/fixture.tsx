/**
 * A saved call whose owner stopped and resumed its recording twice: the real
 * recording timeline, player, part tabs and transcript over three parts that
 * each play a bundled clip, with no call service. The page's record stands in
 * for `GET /call/record/{id}`; nothing reaches an account.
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
import { fireAndForget } from '@core/util/fireAndForget';
import { EntityProvider } from '@entity';
import DownloadSimple from '@icon/system/regular/download-simple.svg';
import { MaybeTauriProvider } from '@macro/tauri';
import { authKeys, type UserInfoData } from '@queries/auth/user-info';
import { staticChannelDirectory } from '@queries/channel/directory';
import { queryClient } from '@queries/client';
import type { CallRecord } from '@service-call/client';
import { Router } from '@solidjs/router';
import { QueryClientProvider } from '@tanstack/solid-query';
import { Button } from '@ui';
import { createMemo, createSignal, Show } from 'solid-js';
import { render } from 'solid-js/web';
import sampleUrl from '../../block-video/browser-test/sample.webm?url';
import { CallRecordingParts } from '../component/CallRecording/CallRecordingParts';
import { CallRecordingVideo } from '../component/CallRecording/CallRecordingVideo';
import { CallTranscript } from '../component/CallTranscript';
import { recordingGaps } from '../core/recording-parts';
import { createRecordingDownload } from '../primitives/recording-download';
import { createRecordingPlayback } from '../primitives/recording-playback';
import { createRecordingTimeline } from '../primitives/recording-timeline';
import { transcriptEmptyText } from '../utils';

const params = new URLSearchParams(location.search);
document.documentElement.dataset.touchDevice = String(isTouchDevice());
applyTheme(params.get('theme') === 'light' ? 'Macro Light' : 'Macro Dark');
initializeLexical();

const ME = 'macro|owner@example.com';
queryClient.setQueryData(authKeys.userInfo.queryKey, {
  authenticated: true,
  id: ME,
  permissions: [],
} as unknown as UserInfoData);

const at = (minute: number, second = 0) =>
  new Date(Date.UTC(2026, 6, 27, 18, minute, second)).toISOString();
const SPEAKERS = [ME, 'macro|guest-speaker@example.com'];
const said = [
  [0, 1, 'Let’s start with the roadmap.'],
  [0, 8, 'The first milestone moved a week.'],
  [5, 2, 'Back on the record: the budget.'],
  [5, 9, 'We can cover it from the Q3 line.'],
  [10, 1, 'Last part: who owns the follow-ups?'],
  [10, 6, 'I will send the notes.'],
] as const;

// Recorded 18:00, stopped 18:00:20; resumed 18:05, stopped 18:05:20; resumed
// 18:10 until the call ended at 18:10:20.
const record = {
  callId: '00000000-0000-7000-8000-0000000ca110',
  startedAt: at(0),
  endedAt: at(10, 20),
  recordingStartedAt: at(0),
  recordingUrl: sampleUrl,
  recordingStoppedAt: null,
  recordingParts: [
    [0, at(0), at(0, 20)],
    [1, at(5), at(5, 20)],
    [2, at(10), at(10, 20)],
  ].map(([index, startedAt, stoppedAt]) => ({
    index: Number(index),
    startedAt: String(startedAt),
    stoppedAt: String(stoppedAt),
    recordingStartedAt: String(startedAt),
    recordingUrl: `${sampleUrl}#part-${index}`,
  })),
  guests: [],
  transcript: said.map(([minute, second, content], i) => ({
    transcriptId: `segment-${i}`,
    sequenceNum: i + 1,
    speakerId: SPEAKERS[i % 2],
    content,
    startedAt: at(minute, second),
  })),
} as Partial<CallRecord> as CallRecord;

// `?deleted`: its owner stopped and deleted the recording partway, and
// nothing was recorded after: no parts, no transcript, and who deleted it.
const deletedRecord = {
  ...record,
  recordingUrl: null,
  recordingParts: [],
  transcript: [],
  recordingStoppedAt: at(0, 20),
  recordingDiscardedAt: at(0, 20),
  recordingDiscardedBy: ME,
  recordingEnabled: true,
} as Partial<CallRecord> as CallRecord;

declare global {
  interface Window {
    recordingFixture: { partPosition: () => number; time: () => number };
  }
}

function Recording(props: { record: CallRecord }) {
  const record = props.record;
  const [videoRef, setVideoRef] = createSignal<HTMLVideoElement>();
  const playback = createRecordingPlayback(videoRef);
  const timeline = createRecordingTimeline(
    () => record,
    videoRef,
    createSignal(0)
  );
  const gaps = createMemo(() => recordingGaps(record));
  const download = createRecordingDownload(
    () => record,
    () => 'Weekly sync',
    timeline.partPosition
  );
  window.recordingFixture = {
    partPosition: timeline.partPosition,
    time: () => videoRef()?.currentTime ?? 0,
  };
  return (
    <div class="mx-auto grid w-full max-w-[1100px] gap-6 p-4 lg:grid-cols-[minmax(0,1fr)_420px]">
      <Show when={timeline.activePart()}>
        {(part) => (
          <section class="flex min-w-0 flex-col gap-3">
            <div class="overflow-hidden rounded-2xl">
              <CallRecordingVideo
                url={part().url}
                playback={playback}
                onTimeUpdate={timeline.handleTimeUpdate}
                onLoaded={timeline.handlePartLoaded}
                onEnded={timeline.handleEnded}
                setVideoRef={setVideoRef}
              />
            </div>
            <CallRecordingParts
              parts={timeline.parts()}
              position={timeline.partPosition()}
              onSelect={timeline.selectPart}
            />
            {/* The header's Download item, which follows the part that plays. */}
            <Button
              variant="secondary"
              size="sm"
              class="self-start"
              onClick={() =>
                fireAndForget(download.start(), 'call-recording-download')
              }
            >
              <DownloadSimple class="size-4" />
              {download.label()}
            </Button>
          </section>
        )}
      </Show>
      <aside class="h-[70dvh] min-h-0 overflow-hidden rounded-2xl bg-surface">
        <CallTranscript.Root
          transcript={record.transcript}
          record={record}
          emptyText={transcriptEmptyText(record)}
          timelineStartMs={timeline.timelineStartMs()}
          activeSequenceNum={timeline.activeSequenceNum()}
          playing={!playback.paused()}
          videoSeekGeneration={timeline.videoSeekGeneration()}
          onSeekToSeconds={timeline.seekToSeconds}
          active
          gaps={gaps()}
        >
          <CallTranscript.ScrollArea>
            <CallTranscript.Header />
            <CallTranscript.Content />
          </CallTranscript.ScrollArea>
        </CallTranscript.Root>
      </aside>
    </div>
  );
}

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
                      <main class="h-dvh overflow-y-auto bg-page text-ink">
                        <Recording
                          record={
                            params.has('deleted') ? deletedRecord : record
                          }
                        />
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
