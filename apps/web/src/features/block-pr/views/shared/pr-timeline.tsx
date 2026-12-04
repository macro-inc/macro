import { DiffExcerpt } from '@app/components/diff-view/DiffExcerpt';
import { parsePatch } from '@app/components/diff-view/model/patch';
import { CollapsibleSection } from '@app/components/view-shell';
import { useChanges } from '@app/features/changes/changes';
import { t } from '@app/lib/i18n';
import { beginInteraction, useFlow } from '@app/observability/flow';
import {
  StaticMarkdown,
  StaticMarkdownContext,
} from '@core/component/LexicalMarkdown/component/core/StaticMarkdown';
import { fireAndForget } from '@core/util/fireAndForget';
import { plainMessageLine } from '@core/util/plain-message-line';
import ArrowBendUpLeft from '@icon/system/regular/arrow-bend-up-left.svg';
import CaretDown from '@icon/system/regular/caret-down.svg';
import CheckCircle from '@icon/system/regular/check-circle.svg';
import File from '@icon/system/regular/file.svg';
import GitCommit from '@icon/system/regular/git-commit.svg';
import { normalizeGithubMarkdown } from '@macro-inc/lexical-core';
import type { FileDiffMetadata } from '@pierre/diffs';
import { Key } from '@solid-primitives/keyed';
import { Badge, Button, cn, Layer, ToggleSwitch, Tooltip } from '@ui';
import { CollapseTransition } from '@ui/components/CollapseTransition';
import {
  createMemo,
  createSignal,
  createUniqueId,
  type JSX,
  Match,
  Show,
  Switch,
} from 'solid-js';
import { createStore } from 'solid-js/store';
import { usePrPage } from '../../context/pr-page-context';
import type {
  PrPageComment,
  PrPageReadModel,
} from '../../context/pr-page-read-model';
import { prCommentIsOutdated } from '../../primitives/create-pr-thread-disclosure';
import { prCommentDiffContext } from '../../primitives/pr-comment-diff';
import { parsePrSuggestion } from '../../primitives/pr-page-state';
import {
  type PrPageTimelineItem,
  prPageTimelineFeed,
} from '../../primitives/pr-page-timeline';
import { isGithubBotLogin } from '../../util/githubMarkdown';
import { PrExpandableBody } from './pr-expandable-body';
import { PrGithubAvatar, PrOpenedDate } from './pr-header';

export function PrCommentBody(props: {
  comment: PrPageComment;
  pending?: boolean;
}) {
  const { actions } = usePrPage();
  const flow = useFlow();
  const suggestion = () => parsePrSuggestion(props.comment.body);
  const commit = () =>
    fireAndForget(
      flow.task('pr.commit-suggestion', async () => {
        await actions.commitSuggestion.run?.(props.comment.id);
      }),
      'pr-suggestion'
    );
  return (
    <PrExpandableBody>
      <StaticMarkdownContext>
        <div class="ph-no-capture flex min-w-0 flex-col gap-3 overflow-x-auto text-sm wrap-break-word">
          <Switch>
            <Match when={suggestion()}>
              {(value) => (
                <>
                  <Show when={value().before}>
                    <StaticMarkdown
                      markdown={normalizeGithubMarkdown(value().before)}
                      target="internal"
                    />
                  </Show>
                  <Layer offset={1}>
                    <div class="flex flex-col gap-2 overflow-hidden rounded-lg bg-surface p-3">
                      <span class="text-xs text-ink-muted">
                        {t('prPage.suggestion')}
                      </span>
                      <pre class="overflow-x-auto whitespace-pre-wrap font-mono text-sm text-success">
                        {value().suggestion}
                      </pre>
                      <Show
                        when={
                          !props.pending && actions.commitSuggestion.available()
                        }
                      >
                        <div>
                          <Button
                            size="sm"
                            variant="secondary"
                            onClick={commit}
                          >
                            {t('prPage.commitSuggestion')}
                          </Button>
                        </div>
                      </Show>
                    </div>
                  </Layer>
                  <Show when={value().after}>
                    <StaticMarkdown
                      markdown={normalizeGithubMarkdown(value().after)}
                      target="internal"
                    />
                  </Show>
                </>
              )}
            </Match>
            <Match when={true}>
              <StaticMarkdown
                markdown={normalizeGithubMarkdown(props.comment.body)}
                target="internal"
              />
            </Match>
          </Switch>
        </div>
      </StaticMarkdownContext>
    </PrExpandableBody>
  );
}

function PrReviewStatus(props: { review: PrPageComment }) {
  return (
    <Switch fallback={<span>{t('prPage.reviewed')}</span>}>
      <Match when={props.review.reviewState === 'approved'}>
        <CheckCircle class="size-3.5 text-success" />
        <span>{t('prPage.approved')}</span>
      </Match>
      <Match when={props.review.reviewState === 'changes_requested'}>
        <span class="text-failure">{t('prPage.changesRequested')}</span>
      </Match>
      <Match when={props.review.reviewState === 'dismissed'}>
        <span>{t('prPage.dismissed')}</span>
      </Match>
    </Switch>
  );
}

function PrTimelineReviewEvent(props: { review: PrPageComment }) {
  return (
    <div class="flex min-w-0 items-center gap-2 py-2 text-xs text-ink-muted">
      <Show when={props.review.authorLogin}>
        {(login) => <PrGithubAvatar login={login()} size="sm" />}
      </Show>
      <span class="min-w-0 truncate font-medium text-ink">
        {props.review.authorLogin}
      </span>
      <PrReviewStatus review={props.review} />
      <PrOpenedDate value={props.review.createdAt} />
    </div>
  );
}

function PrOutdatedBadge() {
  return (
    <Badge variant="violet" size="xs" class="ring-1 ring-inset ring-violet/25">
      {t('prPage.outdated')}
    </Badge>
  );
}
function PrCommentMetadata(props: {
  comment: PrPageComment;
  pending?: boolean;
}) {
  return (
    <>
      <span class="text-sm font-medium text-ink">
        {props.comment.authorLogin}
      </span>
      <Show
        when={props.pending}
        fallback={
          <Show when={props.comment.source === 'review'}>
            <PrReviewStatus review={props.comment} />
          </Show>
        }
      >
        <span class="text-accent">{t('prPage.pendingReview')}</span>
      </Show>
      <PrOpenedDate value={props.comment.createdAt} />
      <Show when={prCommentIsOutdated(props.comment)}>
        <PrOutdatedBadge />
      </Show>
    </>
  );
}

function PrCommentFileAnchor(props: {
  comment: PrPageComment;
  onFile?: (path: string) => void;
}) {
  return (
    <Show when={props.comment.path}>
      {(path) => (
        <button
          type="button"
          class="pointer-events-auto relative inline-flex min-w-0 max-w-full items-center gap-1 rounded bg-hover px-2 py-0.5 font-mono text-xs not-touch:hover:bg-active"
          onClick={() => props.onFile?.(path())}
        >
          <File class="size-3 shrink-0" />
          <span class="truncate">
            {path()}
            <Show when={props.comment.line ?? props.comment.originalLine}>
              {(line) => <>:{line()}</>}
            </Show>
          </span>
        </button>
      )}
    </Show>
  );
}

export function PrTimelineComment(props: {
  comment: PrPageComment;
  replies?: PrPageComment[];
  onFile?: (path: string) => void;
  diffs?: ReadonlyMap<string, FileDiffMetadata>;
  pending?: boolean;
  isReply?: boolean;
  /** Canonical review-thread root; omit outside the timeline. */
  threadRoot?: PrPageComment;
  threadContext?: JSX.Element;
}) {
  const { actions, threadDisclosure } = usePrPage();
  const flow = useFlow();
  const threadBodyId = createUniqueId();
  let authorLabel: HTMLSpanElement | undefined;
  const anchor = () => props.threadRoot ?? props.comment;
  const threadOpen = () =>
    props.threadRoot ? threadDisclosure.isOpen(props.threadRoot) : true;
  const isCollapsible = () =>
    props.threadRoot !== undefined &&
    threadDisclosure.isCollapsible(props.threadRoot);
  const preview = createMemo(() =>
    threadOpen()
      ? ''
      : plainMessageLine(
          normalizeGithubMarkdown(props.comment.body, { unwrapHtml: true })
        )
  );
  const setThreadOpen = (open: boolean) => {
    const root = props.threadRoot;
    if (!root || !threadDisclosure.isCollapsible(root)) return;
    const interaction = beginInteraction('pr.thread.toggle');
    try {
      threadDisclosure.setOpen(root, open);
    } finally {
      interaction.end();
    }
  };
  const diffContext = createMemo(() =>
    props.diffs ? prCommentDiffContext(anchor(), props.diffs) : undefined
  );
  const [reply, setReply] = createStore({
    open: false,
    body: '',
    pending: false,
  });
  const sendReply = async () => {
    if (reply.pending || !reply.body.trim() || !actions.reply.run) return;
    setReply('pending', true);
    try {
      await flow.task('pr.reply', async () => {
        await actions.reply.run?.(props.comment.id, reply.body.trim());
      });
      setReply({ open: false, body: '' });
    } finally {
      setReply('pending', false);
    }
  };
  const content = () => (
    <div class="flex min-w-0 flex-col gap-2">
      <Show when={anchor().path && (props.threadRoot || !diffContext())}>
        <div class="flex min-w-0">
          <PrCommentFileAnchor comment={anchor()} onFile={props.onFile} />
        </div>
      </Show>
      {props.threadContext}
      <Show when={diffContext()}>
        {(context) => (
          <DiffExcerpt
            showMore={t('prPage.showMore')}
            showLess={t('prPage.showLess')}
            context={context()}
            onFile={props.onFile}
          />
        )}
      </Show>
      <PrCommentBody comment={props.comment} pending={props.pending} />
      <Key each={props.replies ?? []} by="id">
        {(comment) => (
          <PrTimelineComment
            comment={comment()}
            onFile={props.onFile}
            diffs={props.diffs}
            isReply
          />
        )}
      </Key>
      <div class="flex items-center gap-1 empty:hidden">
        <Show
          when={
            !props.isReply &&
            !props.pending &&
            props.comment.source === 'review_comment' &&
            actions.reply.available()
          }
        >
          <Button
            size="sm"
            variant="ghost"
            onClick={() => setReply('open', !reply.open)}
          >
            {t('prPage.reply')}
          </Button>
        </Show>
        <Show
          when={
            !props.isReply &&
            !props.pending &&
            props.comment.source === 'review_comment' &&
            actions.resolveThread.available()
          }
        >
          <Button
            size="sm"
            variant="ghost"
            onClick={() =>
              fireAndForget(
                Promise.resolve(actions.resolveThread.run?.(props.comment.id)),
                'pr-resolve-thread'
              )
            }
          >
            {t('prPage.resolve')}
          </Button>
        </Show>
      </div>
      <Show when={reply.open}>
        <form
          class="flex flex-col gap-2"
          onSubmit={(event) => {
            event.preventDefault();
            fireAndForget(sendReply(), 'pr-reply');
          }}
        >
          <textarea
            aria-label={t('prPage.reply')}
            class="min-h-20 w-full rounded-md bg-input p-3 text-sm"
            value={reply.body}
            readOnly={reply.pending}
            onInput={(event) => setReply('body', event.currentTarget.value)}
          />
          <div class="flex items-center gap-2">
            <Button
              size="sm"
              type="submit"
              disabled={!reply.body.trim() || reply.pending}
            >
              {t('prPage.reply')}
            </Button>
            <Button
              size="sm"
              variant="ghost"
              onClick={() => setReply('open', false)}
            >
              {t('prPage.cancel')}
            </Button>
          </div>
        </form>
      </Show>
    </div>
  );
  return (
    <Show
      when={props.threadRoot}
      fallback={
        <article class="flex min-w-0 items-start gap-3 py-3">
          <Show when={props.comment.authorLogin}>
            {(login) => (
              <PrGithubAvatar
                login={login()}
                class="not-touch:size-(--user-icon-width) touch:size-8"
              />
            )}
          </Show>
          <div class="flex min-w-0 flex-1 flex-col gap-2">
            <div class="flex min-w-0 flex-wrap items-center gap-2 text-xs text-ink-muted">
              <PrCommentMetadata
                comment={props.comment}
                pending={props.pending}
              />
            </div>
            {content()}
          </div>
        </article>
      }
    >
      <CollapsibleSection.Root
        as="article"
        open={threadOpen()}
        onOpenChange={setThreadOpen}
        class="py-3"
      >
        <header class="flex min-w-0 items-center gap-3">
          <Show when={props.comment.authorLogin}>
            {(login) => (
              <PrGithubAvatar
                login={login()}
                class="not-touch:size-(--user-icon-width) touch:size-8"
              />
            )}
          </Show>
          <div class="flex min-w-0 flex-1 items-center gap-2 text-xs text-ink-muted">
            <Tooltip
              label={props.comment.authorLogin ?? ''}
              as="span"
              class="min-w-0"
              measureTarget={() => authorLabel}
            >
              <span
                ref={authorLabel}
                class="truncate text-sm font-medium text-ink"
              >
                {props.comment.authorLogin}
              </span>
            </Tooltip>
            <PrOpenedDate value={props.comment.createdAt} class="shrink-0" />
            <Show when={prCommentIsOutdated(anchor())}>
              <PrOutdatedBadge />
            </Show>
          </div>
        </header>
        <Show when={!threadOpen() && preview()}>
          <div class="min-w-0 pt-2 pl-11">
            <Button
              variant="ghost"
              size="sm"
              appearance="bare"
              fullWidth
              class="min-w-0 justify-start"
              aria-expanded={threadOpen()}
              aria-controls={threadBodyId}
              onClick={() => setThreadOpen(true)}
            >
              <span class="min-w-0 truncate text-left font-normal text-ink-muted">
                {preview()}
              </span>
            </Button>
          </div>
        </Show>
        {/* Keep the controls target mounted while the disclosure body is absent. */}
        <div id={threadBodyId} class="min-w-0">
          <CollapsibleSection.Content class="pt-2 pl-11">
            {content()}
          </CollapsibleSection.Content>
        </div>
        <Show when={isCollapsible()}>
          <div class="pt-2 pl-11">
            <Button
              variant="ghost"
              size="sm"
              aria-expanded={threadOpen()}
              aria-controls={threadBodyId}
              onClick={() => setThreadOpen(!threadOpen())}
            >
              {threadOpen() ? t('prPage.hideThread') : t('prPage.showThread')}
            </Button>
          </div>
        </Show>
      </CollapsibleSection.Root>
    </Show>
  );
}

export function PrDescription(props: { page: PrPageReadModel }) {
  return (
    <Show when={props.page.pullRequest.description}>
      <section class="flex min-w-0 flex-col gap-3 py-6">
        <Show when={props.page.pullRequest.authorLogin}>
          {(login) => (
            <div class="flex items-center gap-2 text-xs text-ink-muted">
              <PrGithubAvatar
                login={login()}
                class="not-touch:size-(--user-icon-width) touch:size-8"
              />
              <span class="text-sm font-medium text-ink">{login()}</span>
              <PrOpenedDate value={props.page.githubCreatedAt} opened />
            </div>
          )}
        </Show>
        <PrExpandableBody class="touch:[--pr-body-limit:300px]">
          <StaticMarkdownContext>
            <div class="ph-no-capture min-w-0 overflow-x-auto text-sm wrap-break-word">
              <StaticMarkdown
                markdown={normalizeGithubMarkdown(
                  props.page.pullRequest.description ?? ''
                )}
                target="internal"
              />
            </div>
          </StaticMarkdownContext>
        </PrExpandableBody>
      </section>
    </Show>
  );
}

export function PrTimeline(props: {
  page: PrPageReadModel;
  onFile: (path: string) => void;
}) {
  const { model } = useChanges();
  // The Changes owner keeps the patch gated; share one parse across this feed.
  const diffs = createMemo(() => {
    const patch = model?.patch?.();
    return patch === undefined ? undefined : parsePatch(patch);
  });
  const [hideBots, setHideBots] = createSignal(false);
  const [open, setOpen] = createSignal(true);
  const comments = createMemo(() => props.page.comments);
  const pushes = createMemo(() => props.page.pushes);
  const unfiltered = createMemo(() => prPageTimelineFeed(comments(), pushes()));
  const entries = createMemo(() =>
    hideBots() ? prPageTimelineFeed(comments(), pushes(), true) : unfiltered()
  );
  const hiddenBotCount = () =>
    unfiltered()
      .flatMap((entry) => {
        if (entry.kind === 'comment') return [entry.comment, ...entry.replies];
        if (entry.kind === 'review')
          return [
            entry.review,
            ...entry.threads.flatMap((thread) => [
              thread.comment,
              ...thread.replies,
            ]),
          ];
        return [];
      })
      .filter((comment) => isGithubBotLogin(comment.authorLogin)).length;
  return (
    <section class="flex min-w-0 flex-col gap-2 py-5">
      <div class="flex items-center justify-between gap-3 py-1">
        <h2 class="min-w-0 flex-1">
          <button
            type="button"
            class="flex w-full min-w-0 items-center gap-2 text-left text-sm text-ink-muted"
            aria-expanded={open()}
            onClick={() => setOpen(!open())}
          >
            <CaretDown
              class={cn('size-3.5 shrink-0', !open() && '-rotate-90')}
            />
            {t('prPage.discussion')}
          </button>
        </h2>
        <ToggleSwitch
          size="sm"
          label={t('prPage.hideBots')}
          checked={hideBots()}
          onChange={setHideBots}
        />
      </div>
      <CollapseTransition open={open()}>
        <div class="flex min-w-0 flex-col gap-2">
          <Show
            when={entries().length > 0}
            fallback={
              <div class="flex min-w-0 items-center gap-2 text-sm text-ink-muted">
                <Show
                  when={hideBots() && hiddenBotCount() > 0}
                  fallback={<span>{t('prPage.noCommentsYet')}</span>}
                >
                  <span>
                    {t('prPage.botCommentsHidden', { count: hiddenBotCount() })}
                  </span>
                  <Button
                    size="sm"
                    variant="ghost"
                    onClick={() => setHideBots(false)}
                  >
                    {t('prPage.show')}
                  </Button>
                </Show>
              </div>
            }
          >
            <Key each={entries()} by="key">
              {(entry) => (
                <PrTimelineItemView
                  item={entry()}
                  onFile={props.onFile}
                  diffs={diffs()}
                />
              )}
            </Key>
          </Show>
        </div>
      </CollapseTransition>
    </section>
  );
}

function PrTimelineItemView(props: {
  item: PrPageTimelineItem;
  onFile: (path: string) => void;
  diffs?: ReadonlyMap<string, FileDiffMetadata>;
}) {
  const [contextOpen, setContextOpen] = createSignal(false);
  return (
    <Switch>
      <Match when={props.item.kind === 'comment' ? props.item : undefined}>
        {(entry) => (
          <PrTimelineComment
            comment={entry().comment}
            replies={entry().replies}
            onFile={props.onFile}
            diffs={props.diffs}
            threadRoot={
              entry().comment.source === 'review_comment'
                ? (entry().replyTo ?? entry().comment)
                : undefined
            }
            threadContext={
              <Show when={entry().replyTo}>
                {(root) => (
                  <div class="flex min-w-0 flex-col gap-2">
                    <button
                      type="button"
                      class="flex min-w-0 items-center gap-2 text-left text-xs text-ink-extra-muted not-touch:hover:text-ink"
                      aria-expanded={contextOpen()}
                      onClick={() => setContextOpen(!contextOpen())}
                    >
                      <ArrowBendUpLeft class="size-3.5 shrink-0" />
                      <Show when={root().authorLogin}>
                        {(login) => (
                          <PrGithubAvatar login={login()} size="sm" />
                        )}
                      </Show>
                      <span class="shrink-0 font-medium">
                        {root().authorLogin}
                      </span>
                      <span class="min-w-0 truncate text-ink-subtle">
                        {root().body.replace(/\s+/g, ' ').trim()}
                      </span>
                      <CaretDown
                        class={cn(
                          'size-3 shrink-0',
                          !contextOpen() && '-rotate-90'
                        )}
                      />
                    </button>
                    <Show when={contextOpen()}>
                      <StaticMarkdownContext>
                        <blockquote class="ph-no-capture m-0 min-w-0 pl-9 text-sm text-ink-muted wrap-break-word">
                          <StaticMarkdown
                            markdown={normalizeGithubMarkdown(root().body)}
                            target="internal"
                          />
                        </blockquote>
                      </StaticMarkdownContext>
                    </Show>
                  </div>
                )}
              </Show>
            }
          />
        )}
      </Match>
      <Match when={props.item.kind === 'review' ? props.item : undefined}>
        {(entry) => (
          <div class="flex min-w-0 flex-col gap-2">
            <Show
              when={entry().review.body}
              fallback={<PrTimelineReviewEvent review={entry().review} />}
            >
              <PrTimelineComment comment={entry().review} />
            </Show>
            <Show when={entry().threads.length}>
              <div class="flex min-w-0 flex-col gap-2 pl-4 touch:pl-3">
                <Key each={entry().threads} by="key">
                  {(thread) => (
                    <PrTimelineItemView
                      item={thread()}
                      onFile={props.onFile}
                      diffs={props.diffs}
                    />
                  )}
                </Key>
              </div>
            </Show>
          </div>
        )}
      </Match>
      <Match when={props.item.kind === 'push' ? props.item : undefined}>
        {(entry) => (
          <PrTimelineEvent
            label={entry().label}
            createdAt={entry().createdAt}
          />
        )}
      </Match>
    </Switch>
  );
}

export function PrTimelineEvent(props: { label: string; createdAt: string }) {
  return (
    <div class="flex items-center gap-3 py-2 text-xs text-ink-muted">
      <GitCommit class="size-4" />
      <span>{props.label}</span>
      <PrOpenedDate value={props.createdAt} />
    </div>
  );
}
