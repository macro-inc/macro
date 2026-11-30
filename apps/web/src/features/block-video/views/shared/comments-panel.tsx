/**
 * The video's comments beside it: threads in playback order, each with the
 * moment it sits at, and the box that starts a new one at the playhead, on a
 * region of the frame, or on the whole video. The thread and the composer
 * inside are the comment store's.
 */

import { t } from '@app/lib/i18n';
import { MessageLoadError } from '@core/messages/MessageLoadError';
import { formatVideoTimestamp } from '@core/util/duration';
import { fireAndForget } from '@core/util/fireAndForget';
import CheckCircleIcon from '@icon/system/regular/check-circle.svg';
import ClockIcon from '@icon/system/regular/clock.svg';
import FilmStripIcon from '@icon/system/regular/film-strip.svg';
import SelectionIcon from '@icon/system/regular/selection.svg';
import SelectionPlusIcon from '@icon/system/regular/selection-plus.svg';
import XIcon from '@icon/system/regular/x.svg';
import { Button, Tabs } from '@ui';
import { createEffect, For, Match, on, Show, Switch } from 'solid-js';
import { Dynamic } from 'solid-js/web';
import type { CommentFilter, VideoCommentThread } from '../../core/comments';
import type { VideoReview } from '../../primitives/create-video-review';

function ThreadCard(props: {
  review: VideoReview;
  thread: VideoCommentThread;
}) {
  const review = () => props.review;
  const thread = () => props.thread;
  const open = () => review().openThread() === thread().id;
  const resolveLabel = () =>
    thread().resolved ? t('video.reopen') : t('video.resolve');

  return (
    <li
      class="flex flex-col gap-1 rounded-xl px-3 py-3"
      classList={{ 'bg-hover': open() || review().isAtPlayhead(thread()) }}
      data-testid="video-comment"
      data-thread={thread().id}
      data-open={open() ? 'true' : 'false'}
    >
      <div class="flex min-h-7 items-center gap-2 px-2 text-xs">
        <Show
          when={thread().anchor}
          fallback={
            <span class="flex items-center gap-1 rounded bg-hover px-1.5 py-0.5 text-ink-muted">
              <FilmStripIcon class="size-3" />
              {t('video.wholeVideo')}
            </span>
          }
        >
          {(anchor) => (
            <>
              <Button
                class="-ml-2"
                variant="ghost"
                size="xs"
                aria-label={t('video.goToMoment', {
                  time: formatVideoTimestamp(anchor().timeMs / 1000),
                })}
                aria-expanded={open()}
                data-testid="video-comment-time"
                onClick={() => review().toggleThread(thread())}
              >
                <span class="tabular-nums">
                  {formatVideoTimestamp(anchor().timeMs / 1000)}
                </span>
              </Button>
              <Show when={anchor().region}>
                <span class="flex items-center gap-1 rounded bg-hover px-1.5 py-0.5 text-ink-muted">
                  <SelectionIcon class="size-3" />
                  {t('video.regionTag')}
                </span>
              </Show>
            </>
          )}
        </Show>
        <Show when={review().store.canComment()}>
          <Button
            class="ml-auto"
            variant="ghost"
            size="icon-xs"
            aria-label={resolveLabel()}
            tooltip={resolveLabel()}
            data-testid="video-comment-resolve"
            onClick={() =>
              fireAndForget(
                review().store.setResolved(thread().id, !thread().resolved),
                'video-comments'
              )
            }
          >
            <CheckCircleIcon
              class="size-4"
              classList={{ 'text-accent': thread().resolved }}
            />
          </Button>
        </Show>
      </div>
      <Dynamic component={review().store.Thread} threadId={thread().id} />
    </li>
  );
}

function DraftAnchor(props: { review: VideoReview }) {
  const review = () => props.review;
  const marked = () => review().draftRegion() !== null;
  const momentLabel = () =>
    t('video.commentAt', {
      time: formatVideoTimestamp(review().draftTimeMs() / 1000),
    });

  return (
    <div class="flex flex-wrap items-center gap-1" data-testid="video-draft">
      <Button
        variant="secondary"
        size="xs"
        aria-pressed={review().timed()}
        tooltip={
          review().timed()
            ? t('video.wholeVideoHint')
            : t('video.commentAtHint')
        }
        data-testid="video-draft-moment"
        onClick={() => review().setTimed(!review().timed())}
      >
        <Show
          when={review().timed()}
          fallback={<FilmStripIcon class="size-3.5" />}
        >
          <ClockIcon class="size-3.5" />
        </Show>
        <span class="tabular-nums">
          {review().timed() ? momentLabel() : t('video.wholeVideo')}
        </span>
      </Button>
      <Switch>
        <Match when={marked()}>
          <Button
            variant="secondary"
            size="xs"
            aria-label={t('video.removeRegion')}
            tooltip={t('video.removeRegion')}
            data-testid="video-draft-region"
            onClick={() => review().cancelRegion()}
          >
            <SelectionIcon class="size-3.5" />
            {t('video.regionMarked')}
            <XIcon class="size-3" />
          </Button>
        </Match>
        <Match when={!marked()}>
          <Button
            variant="ghost"
            size="xs"
            aria-pressed={review().drawing()}
            data-testid="video-draft-region"
            onClick={() =>
              review().drawing()
                ? review().cancelRegion()
                : review().startRegion()
            }
          >
            <SelectionPlusIcon class="size-3.5" />
            {t('video.markRegion')}
          </Button>
        </Match>
      </Switch>
    </div>
  );
}

export function CommentsPanel(props: { review: VideoReview }) {
  const review = () => props.review;
  const store = () => review().store;
  let list: HTMLUListElement | undefined;

  // Scrolling is the DOM's: a thread opened from the timeline or the frame
  // comes into view in the list.
  createEffect(
    on(
      () => review().openThread(),
      (threadId) => {
        if (!threadId) return;

        list
          ?.querySelector(`[data-thread="${CSS.escape(threadId)}"]`)
          ?.scrollIntoView({ block: 'nearest', behavior: 'smooth' });
      }
    )
  );

  const filters = (): {
    value: CommentFilter;
    label: string;
    count: number;
  }[] =>
    [
      { value: 'open' as const, label: t('video.commentsOpen') },
      { value: 'resolved' as const, label: t('video.commentsResolved') },
    ].map((filter) => ({ ...filter, count: review().countOf(filter.value) }));

  return (
    <div
      class="flex size-full min-h-0 flex-col text-ink"
      data-testid="video-comments-panel"
    >
      <div class="flex shrink-0 items-center justify-between gap-2 px-3 py-2">
        <h3 class="px-3 py-1 font-semibold text-sm">{t('video.comments')}</h3>
        <Tabs
          aria-label={t('video.commentsFilter')}
          size="xs"
          options={filters()}
          value={review().filter()}
          onChange={review().setFilter}
        />
      </div>
      <div class="scrollbar-hidden min-h-0 flex-1 overflow-y-auto overscroll-contain">
        <Switch>
          <Match when={store().failed()}>
            <div class="px-3 py-3">
              <MessageLoadError onRetry={store().retry}>
                {t('video.commentsFailed')}
              </MessageLoadError>
            </div>
          </Match>
          <Match when={store().loading()}>
            <div class="flex flex-col gap-3 px-6 py-3" aria-busy="true">
              <div class="skeleton-shimmer h-4 w-2/3 rounded bg-skeleton" />
              <div class="skeleton-shimmer h-4 w-1/2 rounded bg-skeleton" />
            </div>
          </Match>
          <Match when={review().listed().length === 0}>
            <div
              class="flex flex-col gap-1 px-6 py-6 text-sm"
              data-testid="video-comments-empty"
            >
              <Show
                when={review().filter() === 'open'}
                fallback={
                  <span class="text-ink-muted">
                    {t('video.noResolvedComments')}
                  </span>
                }
              >
                <span class="font-medium">{t('video.noComments')}</span>
                <Show when={store().canComment()}>
                  <span class="text-ink-muted leading-5">
                    {t('video.noCommentsHint')}
                  </span>
                </Show>
              </Show>
            </div>
          </Match>
          <Match when={review().listed().length > 0}>
            <ul ref={list} class="flex flex-col gap-1 px-3 pb-6">
              {/* By id: a card keeps its thread's reply box and draft while
                  the comments around it change. */}
              <For each={review().listedIds()}>
                {(threadId) => (
                  <Show when={review().thread(threadId)}>
                    {(thread) => (
                      <ThreadCard review={review()} thread={thread()} />
                    )}
                  </Show>
                )}
              </For>
            </ul>
          </Match>
        </Switch>
      </div>
      <Show when={store().canComment()}>
        <div class="flex shrink-0 flex-col gap-2 px-3 pt-1 pb-3">
          <DraftAnchor review={review()} />
          <Dynamic
            component={store().Composer}
            anchor={review().draftAnchor}
            onPosted={review().posted}
            onStartTyping={review().holdFrame}
          />
        </div>
      </Show>
    </div>
  );
}
