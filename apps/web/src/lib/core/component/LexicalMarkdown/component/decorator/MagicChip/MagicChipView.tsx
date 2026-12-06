import CheckCircle from '@icon/system/fill/check-circle-fill.svg';
import QuestionCircle from '@icon/system/fill/question-fill.svg';
import WarningCircle from '@icon/system/fill/warning-circle-fill.svg';
import ArrowUpRight from '@icon/system/regular/arrow-up-right.svg';
import ArrowsIn from '@icon/system/regular/arrows-in.svg';
import { Badge, Button, Card, cn, Skeleton } from '@ui';
import { match } from 'ts-pattern';
import './magic-chip-morph.css';
import { type Component, createMemo, type ParentProps, Show } from 'solid-js';
import { MagicChipPullRequest } from './MagicChipPullRequest';
import {
  type MagicChipHeader,
  type MagicChipPresentation,
  presentationLine,
  presentationStatus,
} from './presentation';

type ChipStatus = {
  label: string;
  detail?: string;
  tone:
    | 'neutral'
    | 'active'
    | 'attention'
    | 'success'
    | 'failure'
    | 'tool'
    | 'stopped';
};

function MagicChipStatusIcon(props: { status: ChipStatus; loading?: boolean }) {
  const icon = () =>
    match(props.loading ? 'loading' : props.status.tone)
      .with('loading', () => <Skeleton.Circle size={4} />)
      .with('failure', () => (
        <WarningCircle aria-hidden="true" class="text-failure" />
      ))
      .with('stopped', () => (
        <span class="size-2.5 rounded-[1px] bg-ink-muted" />
      ))
      .with('success', () => (
        <CheckCircle aria-hidden="true" class="text-success" />
      ))
      .with('active', () => <span class="magic-chip-morph" />)
      .with('attention', () => (
        <QuestionCircle aria-hidden="true" class="text-warning" />
      ))
      .with('neutral', () => (
        <span class="size-2 rounded-full bg-ink-muted animate-pulse motion-reduce:animate-none" />
      ))
      .with('tool', () => <span class="magic-chip-morph" />)
      .exhaustive();

  return (
    <span
      aria-hidden="true"
      class="flex size-5 shrink-0 items-center justify-center [&>svg]:size-5"
      data-magic-chip-status-icon={
        props.loading ? 'loading' : props.status.tone
      }
    >
      {icon()}
    </span>
  );
}

function MagicChipStatusBadge(props: {
  status: ChipStatus;
  loading?: boolean;
}) {
  const tone = () => (props.loading ? 'active' : props.status.tone);
  return (
    <Show
      when={!props.loading}
      fallback={<Skeleton.Line size="xs" width={48} />}
    >
      <Badge
        size="xs"
        variant="ghost"
        class={cn(
          'min-w-0 max-w-52',
          tone() === 'success' && 'bg-success-bg text-success-ink',
          tone() === 'failure' && 'bg-failure-bg text-failure-ink',
          tone() === 'attention' && 'bg-warning-bg text-warning-ink',
          (tone() === 'active' ||
            tone() === 'neutral' ||
            tone() === 'stopped' ||
            tone() === 'tool') &&
            'bg-hover text-ink-muted'
        )}
      >
        <span
          class="truncate"
          classList={{
            'magic-chip-shimmer':
              !props.loading && props.status.label === 'Thinking',
          }}
        >
          {props.status.label}
        </span>
      </Badge>
    </Show>
  );
}

/** The card's rows as one skeleton while the session loads. */
function LoadingRegion(props: ParentProps<{ loading?: boolean }>) {
  return (
    <Show when={props.loading} fallback={props.children}>
      <Skeleton.Root label="Loading agent session">
        {props.children}
      </Skeleton.Root>
    </Show>
  );
}

/** The response card before its chunk loads, at the card's fixed height. */
export function MagicChipSkeleton() {
  return (
    <div class="my-2 w-full min-w-0">
      <Card depth={2} variant="raised" class="h-22 min-h-22 w-full p-3">
        <Skeleton.Root label="Loading agent session">
          <span class="flex h-6 items-center gap-2">
            <span class="flex size-5 items-center justify-center">
              <Skeleton.Circle size={4} />
            </span>
            <Skeleton.Line size="xs" width={64} />
            <Skeleton.Line size="xs" width={48} />
          </span>
          <span class="mt-1.5 flex h-8 items-center pl-7">
            <Skeleton.Line size="sm" width="4/5" />
          </span>
        </Skeleton.Root>
      </Card>
    </div>
  );
}

/** Fixed-height response card for a live agent session. */
export const MagicChipView: Component<{
  agentSessionId: string;
  presentation: MagicChipPresentation;
  header?: MagicChipHeader;
  loading?: boolean;
  inDocument?: boolean;
  selected?: boolean;
  onSelect?: () => void;
  onOpen?: () => void;
  onCollapse?: () => void;
}> = (props) => {
  const status = createMemo((): ChipStatus => {
    const activity = presentationStatus(props.presentation);
    const tone =
      props.presentation.kind === 'settled'
        ? 'success'
        : props.presentation.kind === 'asking'
          ? 'attention'
          : (activity.tone ?? 'active');
    return {
      label: activity.label,
      tone,
      // Tool details (commands, paths, etc.) stay inside the session.
      detail:
        tone === 'failure' || tone === 'stopped'
          ? activity.detail || activity.label
          : undefined,
    };
  });
  const line = createMemo(() => presentationLine(props.presentation));
  const preview = () => status().detail || line() || status().label;

  return (
    <div
      role="button"
      tabIndex={0}
      aria-label="Open agent session"
      class="my-2 w-full min-w-0 max-w-full text-left"
      data-magic-chip={props.agentSessionId}
      data-magic-chip-preview
      data-message-reply-preview={preview()}
      data-lexical-interactive
      on:click={(event) => {
        event.stopPropagation();
        if (
          event.target instanceof Element &&
          event.target.closest('button, a')
        )
          return;
        if (props.onSelect) props.onSelect();
        else props.onOpen?.();
      }}
      on:mousedown={(event) => event.preventDefault()}
      on:keydown={(event) => {
        if (
          event.target !== event.currentTarget ||
          (event.key !== 'Enter' && event.key !== ' ')
        )
          return;
        event.preventDefault();
        event.stopPropagation();
        props.onOpen?.();
      }}
    >
      <Card
        depth={2}
        variant="raised"
        contentEditable={false}
        data-magic-chip-card
        aria-label={`${props.header?.agent ?? 'Agent'} session`}
        aria-busy={props.loading}
        class={cn(
          '@container h-22 min-h-22 w-full min-w-0 shrink-0 overflow-hidden p-3',
          props.inDocument && props.selected && 'outline-4 outline-edge'
        )}
      >
        <LoadingRegion loading={props.loading}>
          <div class="flex h-6 min-w-0 items-center gap-2">
            <MagicChipStatusIcon status={status()} loading={props.loading} />
            <span class="min-w-0 truncate text-xs font-semibold">
              {props.header?.agent ?? 'Agent'}
            </span>
            <Show when={props.header?.model}>
              {(model) => (
                <span
                  class="hidden max-w-40 min-w-0 truncate text-xs text-ink-muted @[600px]:block"
                  data-magic-chip-model
                >
                  {model()}
                </span>
              )}
            </Show>
            <MagicChipStatusBadge status={status()} loading={props.loading} />
            <div class="min-w-0 flex-1" />
            <Show when={props.onCollapse}>
              <Button
                variant="ghost"
                size="icon-sm"
                aria-label="Collapse to mention"
                on:click={(event) => {
                  event.preventDefault();
                  event.stopPropagation();
                  props.onCollapse?.();
                }}
              >
                <ArrowsIn class="size-3.5 touch:size-6 shrink-0 pointer-events-none" />
              </Button>
            </Show>
            <Button
              variant="secondary"
              size="sm"
              class="aspect-square bg-transparent p-0 font-normal @[600px]:aspect-auto @[600px]:px-2"
              aria-label="Open session"
              disabled={props.loading || !props.onOpen}
              on:click={(event) => {
                event.stopPropagation();
                props.onOpen?.();
              }}
            >
              <span class="hidden @[600px]:inline">Open session</span>
              <ArrowUpRight aria-hidden="true" class="size-3" />
            </Button>
          </div>
          <div
            class="mt-1.5 flex h-8 min-w-0 items-center gap-2"
            data-magic-chip-output-row
          >
            <Show
              when={!props.loading}
              fallback={
                <div class="flex h-8 min-w-0 flex-1 items-center pl-7">
                  <Skeleton.Line size="sm" width="4/5" />
                </div>
              }
            >
              <Show
                when={!status().detail && props.header?.pullRequestUrl}
                fallback={
                  <p
                    class="h-8 min-w-0 flex-1 truncate pl-7 text-sm leading-8"
                    classList={{
                      italic:
                        status().tone === 'failure' ||
                        Boolean(status().detail) ||
                        !line(),
                    }}
                    data-magic-chip-body
                  >
                    {status().detail || line() || 'Nothing written yet'}
                  </p>
                }
              >
                {(url) => <MagicChipPullRequest url={url()} />}
              </Show>
            </Show>
          </div>
        </LoadingRegion>
      </Card>
    </div>
  );
};
