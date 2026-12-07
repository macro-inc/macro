import { createMessageTranslation } from '@app/features/message-translation/message-translation';
import { formatLocale, t } from '@app/lib/i18n';
import { guestDisplayName, isCallGuestId } from '@channel/Call/call-identity';
import { CallWaveform } from '@channel/Call/components/CallWaveform';
import { Message } from '@channel/Message';
import { splitMessageContent } from '@channel/Message/agent-session-link';
import { SenderName } from '@channel/Message/SenderName';
import { CustomScrollbar } from '@core/component/CustomScrollbar';
import { StaticMarkdownContext } from '@core/component/LexicalMarkdown/component/core/StaticMarkdown';
import type { MessageData } from '@core/messages/types';
import { formatVideoTimestamp } from '@core/util/duration';
import ChatIcon from '@icon/system/regular/chat-circle.svg';
import CrosshairIcon from '@icon/system/regular/crosshair.svg';
import { senderFromStorageId } from '@queries/messages/message-sender';
import type { CallRecordTranscriptSegment } from '@service-storage/generated/schemas/callRecordTranscriptSegment';
import { Avatar, Button, Tooltip } from '@ui';
import { createContext, For, type JSX, Show, useContext } from 'solid-js';
import { Portal } from 'solid-js/web';
import type { RecordingGap } from '../core/recording-parts';
import {
  createTranscriptScroll,
  type TranscriptFollow,
} from '../primitives/transcript-scroll';
import { createTranscriptTimeline } from '../primitives/transcript-timeline';

type TranscriptRootProps = {
  transcript: CallRecordTranscriptSegment[];
  record?: { guests: Array<{ id: string; displayName: string }> };
  timelineStartMs: number | null;
  durationSeconds?: number;
  activeSequenceNum?: number | null;
  playing?: boolean;
  videoSeekGeneration?: number;
  onSeekToSeconds?: (seconds: number) => void;
  active?: boolean;
  messages?: MessageData[];
  /** Inline transcripts share the page scroller; cards own one. */
  scrollElement?: HTMLElement;
  /** Share follow actions with the enclosing page's custom scrollbar. */
  follow?: TranscriptFollow;
  /** Says why there is nothing to show, when the timeline is empty. */
  emptyText?: string;
  /** Says where the recording ended, after the timeline. */
  endText?: string;
  /** Where the owner stopped and then resumed the recording. */
  gaps?: RecordingGap[];
  children: JSX.Element;
};
type TranscriptContextValue = {
  props: TranscriptRootProps;
  scroll: ReturnType<typeof createTranscriptScroll>;
  timeline: ReturnType<typeof createTranscriptTimeline>;
};
const TranscriptContext = createContext<TranscriptContextValue>();

function useTranscript() {
  const context = useContext(TranscriptContext);
  if (!context)
    throw new Error('CallTranscript parts require CallTranscript.Root');
  return context;
}

function TranscriptRoot(props: TranscriptRootProps) {
  const scroll = createTranscriptScroll(props);
  const timeline = createTranscriptTimeline(props);
  return (
    <TranscriptContext.Provider value={{ props, scroll, timeline }}>
      <div
        class="relative flex min-h-0 flex-col"
        classList={{ 'h-full overflow-hidden': !props.scrollElement }}
      >
        {props.children}
      </div>
    </TranscriptContext.Provider>
  );
}

function TranscriptScrollArea(props: { children: JSX.Element }) {
  const context = useTranscript();
  return (
    <div
      ref={context.scroll.setScrollRef}
      classList={{
        'h-full min-h-0 flex-1 overflow-y-auto scrollbar-hidden':
          !context.props.scrollElement,
      }}
    >
      {props.children}
    </div>
  );
}

function TranscriptHeader() {
  return (
    <h3 class="px-3 py-3 text-sm font-semibold">
      {t('calls.detailTranscript')}
    </h3>
  );
}

function TranscriptContent() {
  const { props, scroll, timeline } = useTranscript();
  return (
    <StaticMarkdownContext>
      <div
        class="flex flex-col gap-1 pb-6"
        classList={{ 'px-3': !props.scrollElement }}
      >
        <Show when={timeline().length === 0 && props.emptyText}>
          {(text) => <p class="px-3 py-3 text-sm text-ink-muted">{text()}</p>}
        </Show>
        <For each={timeline()}>
          {(item) => {
            if (item.kind === 'gap') {
              return <RecordingPaused gap={item.gap} />;
            }
            if (item.kind === 'chat') {
              const translation = createMessageTranslation({
                message: () => ({
                  ...item.message,
                  content: splitMessageContent(item.message).body,
                }),
                // The server translates the stored message; show its body as above.
                display: (content) =>
                  splitMessageContent({ ...item.message, content }).body,
                enabled: () =>
                  item.message.parent?.type === 'channel' &&
                  !item.message.deleted_at,
              });
              return (
                <Message.Root
                  message={item.message}
                  class="rounded-xl px-3 py-3"
                >
                  <div class="grid grid-cols-[24px_minmax(0,1fr)] gap-x-4 gap-y-0.5">
                    <div class="row-span-3">
                      <Message.SenderIcon />
                    </div>
                    <div class="flex flex-wrap items-center gap-2 text-xs">
                      <Message.SenderName />
                      <span class="flex items-center gap-1 rounded bg-hover px-1.5 py-0.5 text-ink-muted">
                        <ChatIcon class="size-3" />
                        {t('calls.detailChat')}
                      </span>
                      <Button
                        variant="ghost"
                        size="xs"
                        onClick={() => props.onSeekToSeconds?.(item.seconds)}
                      >
                        {formatVideoTimestamp(item.seconds)}
                      </Button>
                      <Message.Translation translation={translation} />
                    </div>
                    <Message.Content translation={translation} />
                    <Message.Attachments />
                  </div>
                </Message.Root>
              );
            }
            const segment = () => item.segment;
            const active = () =>
              segment().sequenceNum === props.activeSequenceNum;
            const guest = () =>
              isCallGuestId(props.record, segment().speakerId);
            const name = () =>
              guestDisplayName(props.record, segment().speakerId) ||
              t('calls.detailGuest');
            const message = (): MessageData => ({
              id: item.key,
              content: segment().content,
              sender: senderFromStorageId(segment().speakerId),
              sender_id: segment().speakerId,
              created_at: segment().startedAt,
              updated_at: segment().startedAt,
              attachments: [],
              reactions: [],
            });
            return (
              <div
                data-call-transcript-row
                ref={(element) =>
                  scroll.registerRow(segment().sequenceNum, element)
                }
              >
                <Message.Root
                  message={message()}
                  class="rounded-xl"
                  classList={{ 'bg-hover': active() }}
                >
                  <Tooltip.Root>
                    <Tooltip.Trigger
                      as="button"
                      type="button"
                      class="grid w-full grid-cols-[24px_minmax(0,1fr)] gap-x-4 gap-y-0.5 rounded-xl px-3 py-3 text-left"
                      onClick={() => {
                        if (item.seconds !== null)
                          props.onSeekToSeconds?.(item.seconds);
                      }}
                    >
                      <span class="row-span-2">
                        <Show
                          when={!guest()}
                          fallback={
                            <Avatar size="sm">
                              <Avatar.Fallback>
                                {name().charAt(0)}
                              </Avatar.Fallback>
                            </Avatar>
                          }
                        >
                          <Message.SenderIcon interactive={false} />
                        </Show>
                      </span>
                      <span class="flex min-w-0 items-center justify-between gap-2 text-xs">
                        <span class="min-w-0 flex-1 truncate text-sm font-medium">
                          <Show
                            when={guest()}
                            fallback={<SenderName message={message()} />}
                          >
                            {name()}
                          </Show>
                        </span>
                        <span class="flex shrink-0 items-center justify-end gap-2">
                          <Show when={active()}>
                            <CallWaveform
                              class="size-3 shrink-0"
                              live
                              speaking={props.playing ?? false}
                            />
                          </Show>
                          <Show when={item.seconds !== null}>
                            <span class="tabular-nums text-ink-muted">
                              {formatVideoTimestamp(item.seconds ?? 0)}
                            </span>
                          </Show>
                        </span>
                      </span>
                      <span class="whitespace-pre-wrap wrap-break-word text-sm leading-5 text-ink-muted">
                        {segment().content}
                      </span>
                    </Tooltip.Trigger>
                    <Tooltip.Portal>
                      <Tooltip.Content>
                        <Show
                          when={guest()}
                          fallback={<SenderName message={message()} />}
                        >
                          {name()}
                        </Show>
                      </Tooltip.Content>
                    </Tooltip.Portal>
                  </Tooltip.Root>
                </Message.Root>
              </div>
            );
          }}
        </For>
        <Show when={props.endText}>
          {(text) => (
            <p
              data-call-recording-stopped
              class="px-3 py-3 text-sm text-ink-muted"
            >
              {text()}
            </p>
          )}
        </Show>
      </div>
    </StaticMarkdownContext>
  );
}

function TranscriptScrollbar() {
  const { props, scroll } = useTranscript();
  return (
    <Show when={!props.scrollElement}>
      <CustomScrollbar
        scrollContainer={scroll.scrollRef}
        onScrollIntent={scroll.stopFollowing}
      />
    </Show>
  );
}

function TranscriptSync(props: {
  mount?: HTMLElement;
  surface?: 'surface' | 'inset';
}) {
  const { props: transcript, scroll } = useTranscript();
  const showSync = () => {
    if (transcript.active === false) return false;
    if (scroll.following() || scroll.activeVisible()) return false;
    return transcript.activeSequenceNum != null;
  };
  const button = () => (
    <div
      class="pointer-events-auto rounded-full border border-edge-muted shadow-menu"
      classList={{
        'bg-inset': props.surface === 'inset',
        'bg-surface': props.surface !== 'inset',
      }}
    >
      <Button variant="secondary" size="sm" onClick={scroll.sync}>
        <CrosshairIcon class="size-4" />
        {t('calls.detailSyncToVideo')}
      </Button>
    </div>
  );
  return (
    <Show when={showSync()}>
      <Show
        when={props.mount}
        fallback={
          <div
            class="pointer-events-none inset-x-0 bottom-4 z-20 flex justify-center py-2"
            classList={{
              absolute: !transcript.scrollElement,
              sticky: !!transcript.scrollElement,
            }}
          >
            {button()}
          </div>
        }
      >
        {(target) => (
          <Portal mount={target()}>
            <div class="flex justify-center">{button()}</div>
          </Portal>
        )}
      </Show>
    </Show>
  );
}

export const CallTranscript = {
  Root: TranscriptRoot,
  ScrollArea: TranscriptScrollArea,
  Header: TranscriptHeader,
  Content: TranscriptContent,
  Scrollbar: TranscriptScrollbar,
  Sync: TranscriptSync,
};

/** Marks where the owner stopped the recording until they resumed it. */
function RecordingPaused(props: { gap: RecordingGap }) {
  const time = (ms: number) =>
    new Intl.DateTimeFormat(formatLocale(), { timeStyle: 'short' }).format(
      new Date(ms)
    );
  return (
    <div
      data-call-recording-gap
      role="separator"
      class="flex items-center gap-3 px-3 py-3 text-xs text-ink-muted"
    >
      <span aria-hidden="true" class="h-px flex-1 bg-edge-divider" />
      <span>
        {t('calls.detailRecordingPaused', {
          from: time(props.gap.fromMs),
          to: time(props.gap.toMs),
        })}
      </span>
      <span aria-hidden="true" class="h-px flex-1 bg-edge-divider" />
    </div>
  );
}
