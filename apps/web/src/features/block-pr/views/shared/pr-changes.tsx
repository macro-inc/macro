import {
  createDiffComments,
  DiffCounts,
  DiffView,
  StatusLetter,
} from '@app/components/diff-view';
import type { LineRange } from '@app/components/diff-view/model/lines';
import { parsePatch } from '@app/components/diff-view/model/patch';
import { useChanges } from '@app/features/changes/changes';
import { t } from '@app/lib/i18n';
import { useFlow } from '@app/observability/flow';
import { ScrollArea } from '@core/component/ScrollArea';
import { fireAndForget } from '@core/util/fireAndForget';
import ArrowsClockwise from '@icon/system/regular/arrows-clockwise.svg';
import ArrowsIn from '@icon/system/regular/arrows-in.svg';
import Chat from '@icon/system/regular/chat.svg';
import Copy from '@icon/system/regular/copy.svg';
import File from '@icon/system/regular/file.svg';
import Funnel from '@icon/system/regular/funnel.svg';
import MagnifyingGlass from '@icon/system/regular/magnifying-glass.svg';
import Sidebar from '@icon/system/regular/sidebar-simple.svg';
import * as Popover from '@kobalte/core/popover';
import { Key } from '@solid-primitives/keyed';
import { createResizeObserver } from '@solid-primitives/resize-observer';
import { Button, Card, Checkbox, CopyButton, cn, Dropdown, Input } from '@ui';
import { FileTree } from '@ui/components/FileTree';
import { createStickyDisplacement } from '@ui/utils/create-sticky-displacement';
import { buildFileTree, visibleNodes } from '@ui/utils/file-tree';
import { createMemo, createSignal, Match, Show, Switch } from 'solid-js';
import { createStore } from 'solid-js/store';
import { usePrPage } from '../../context/pr-page-context';
import { prDiffFileUrl, prDiffTooLarge } from '../../primitives/pr-diff-state';
import {
  prCommentHasInlineAnchor,
  prFileCommentCounts,
} from '../../primitives/pr-page-state';
import {
  prPageDiffThreads,
  prPageThreadHasRenderedRow,
} from '../../primitives/pr-page-timeline';
import { PrChangesActions } from './pr-changes-actions';
import { PrChangesSkeleton } from './pr-changes-skeleton';
import { PrDiffUnavailable } from './pr-diff-unavailable';
import { PrTimelineComment } from './pr-timeline';

type PrTreeState = {
  query: string;
  searchOpen: boolean;
  filter: 'all' | 'commented' | 'unviewed';
  popover: boolean;
  closedFolders: string[];
};
export function PrChangesView(props: {
  scroller?: HTMLDivElement;
  resizeTarget?: HTMLElement;
  contentClass?: string;
  onFile?: (path: string) => void;
  showTree?: boolean;
  showDiffStyle?: boolean;
  showControls?: boolean;
}) {
  const { page, actions } = usePrPage();
  const flow = useFlow();
  const { model, review, layout, diffStyle, setDiffStyle, context } =
    useChanges();
  const activateFile = (path: string) => {
    if (props.onFile) props.onFile(path);
    else review.activate(path);
  };
  const [toolbar, setToolbar] = createSignal<HTMLDivElement>();
  const [toolbarOrigin, setToolbarOrigin] = createSignal<HTMLDivElement>();
  const toolbarStuck = createStickyDisplacement(
    toolbar,
    () => props.scroller,
    toolbarOrigin,
    () => [props.resizeTarget]
  );
  const [root, setRoot] = createSignal<HTMLDivElement>();
  const [width, setWidth] = createSignal(0);
  createResizeObserver(root, (entries) => setWidth(entries.width));
  const treeAvailable = () =>
    (props.showTree ?? true) && !prDiffTooLarge(model.changeset());
  const docked = () => treeAvailable() && width() >= 1162;
  const canSplit = () => (props.showDiffStyle ?? true) && width() >= 720;
  const effectiveDiffStyle = () => (canSplit() ? diffStyle() : 'unified');
  const selectDiffStyle = (value: string) => {
    if (value === 'unified') setDiffStyle(value);
    if (value === 'split' && canSplit()) setDiffStyle(value);
  };
  const [tree, setTree] = createStore<PrTreeState>({
    query: '',
    searchOpen: false,
    filter: 'all',
    popover: false,
    closedFolders: [],
  });
  const notReady = () => {
    const state = model.state();
    return state.kind === 'not_ready' ? state : undefined;
  };
  const storedComments = createMemo(() => page()?.comments ?? []);
  const pendingComments = createMemo(() => page()?.pendingComments ?? []);
  const timeline = createMemo(() => page()?.timeline ?? []);
  const threads = createMemo(() =>
    prPageDiffThreads(timeline(), pendingComments())
  );
  const diffs = createMemo(() => parsePatch(model.patch() ?? ''));
  const inlineThreads = createMemo(() =>
    threads().filter((thread) => {
      const file = model
        .files()
        .find((file) => file.path === thread.comment.path);
      if (!file || file.binary || file.patchOmitted) return false;
      const diff =
        diffs().get(file.path) ??
        (file.previousPath ? diffs().get(file.previousPath) : undefined);
      return prPageThreadHasRenderedRow(thread.comment, diff);
    })
  );
  const counts = createMemo(() => prFileCommentCounts(storedComments()));
  const viewed = () => page()?.viewedFiles;
  const viewedCount = () =>
    model.files().filter((file) => viewed()?.includes(file.path)).length;
  const files = () =>
    model.files().filter((file) => {
      if (!file.path.toLowerCase().includes(tree.query.trim().toLowerCase()))
        return false;
      if (tree.filter === 'commented') return (counts()[file.path] ?? 0) > 0;
      if (tree.filter === 'unviewed') return !viewed()?.includes(file.path);
      return true;
    });
  const [draft, setDraft] = createSignal<{ range: LineRange; text: string }>();
  const comments = createDiffComments({
    items: inlineThreads,
    rangeOf: (thread): LineRange => ({
      path: thread.comment.path,
      side: thread.comment.diffSide,
      lineNumber: thread.comment.startLine ?? thread.comment.line,
      endLineNumber: thread.comment.line,
      startSide: thread.comment.startSide,
    }),
    draft: [draft, setDraft],
    canComment: () =>
      actions.addToReview.available() || actions.comment.available(),
    render: (spot) => (
      <div class="flex flex-col gap-3 px-3 py-2 font-sans">
        <Key
          each={spot.items}
          by={(thread) => `${thread.comment.source}:${thread.comment.id}`}
        >
          {(thread) => (
            <Card variant="filled" offset={1} class="border-0">
              <Card.Body class="px-3 py-0">
                <PrTimelineComment
                  comment={thread().comment}
                  replies={thread().replies}
                  pending={thread().pending}
                  onFile={activateFile}
                />
              </Card.Body>
            </Card>
          )}
        </Key>
        <Show when={spot.draft}>
          {(current) => (
            <Card variant="filled" offset={1} class="border-0">
              <Card.Body class="p-0">
                <form
                  class="flex flex-col gap-2 p-3 font-sans"
                  onSubmit={(event) => {
                    event.preventDefault();
                    fireAndForget(
                      submitLineComment(
                        actions.addToReview.available() ? 'review' : 'now'
                      ),
                      'pr-review-comment'
                    );
                  }}
                >
                  <textarea
                    class="min-h-20 w-full rounded-md bg-input p-3 text-sm"
                    aria-label={t('prPage.comment')}
                    value={current().text}
                    onInput={(event) =>
                      comments.editDraft(event.currentTarget.value)
                    }
                  />
                  <div class="flex flex-wrap items-center gap-2">
                    <Show when={actions.addToReview.available()}>
                      <Button
                        size="sm"
                        type="submit"
                        disabled={!current().text.trim() || actions.pending()}
                      >
                        {t('prPage.addToReview')}
                      </Button>
                    </Show>
                    <Show when={actions.comment.available()}>
                      <Button
                        size="sm"
                        type="button"
                        variant="secondary"
                        disabled={!current().text.trim() || actions.pending()}
                        onClick={() =>
                          fireAndForget(
                            submitLineComment('now'),
                            'pr-comment-now'
                          )
                        }
                      >
                        {t('prPage.commentNow')}
                      </Button>
                    </Show>
                    <Button
                      size="sm"
                      variant="ghost"
                      onClick={comments.cancelDraft}
                    >
                      {t('prPage.cancel')}
                    </Button>
                  </div>
                </form>
              </Card.Body>
            </Card>
          )}
        </Show>
      </div>
    ),
  });
  async function submitLineComment(mode: 'review' | 'now') {
    const current = comments.draft();
    if (!current || !current.text.trim() || actions.pending()) return;
    const available =
      mode === 'review'
        ? actions.addToReview.available()
        : actions.comment.available();
    if (!available) return;
    const anchor = {
      path: current.range.path,
      line: current.range.endLineNumber,
      diffSide: current.range.side,
      startLine: current.range.lineNumber,
      startSide: current.range.startSide,
    };
    await flow.task(
      mode === 'review' ? 'pr.add-to-review' : 'pr.comment-line',
      async () => {
        if (mode === 'review')
          await actions.addToReview.run?.({
            id: Date.now(),
            source: 'review_comment',
            ...anchor,
            body: current.text.trim(),
          });
        else await actions.comment.run?.(current.text.trim(), anchor);
      }
    );
    if (comments.draft() === current) comments.cancelDraft();
  }
  const refresh = () => fireAndForget(model.refresh(), 'pr-changes-refresh');
  const copyPath = async (path: string) => {
    const copied = await flow.task('pr.copy-path', () =>
      context.host.copyText(path)
    );
    if (!copied) context.host.notify(t('prPage.copyFailed'), 'failure');
    return copied;
  };
  const collapseFolders = () =>
    setTree(
      'closedFolders',
      visibleNodes(
        buildFileTree(model.files(), (file) => file.path),
        () => true
      ).flatMap(({ node }) => (node.kind === 'directory' ? [node.path] : []))
    );
  const TreeBody = () => (
    <div class="flex min-h-0 flex-1 flex-col">
      <div class="flex h-12 shrink-0 items-center gap-1 px-3">
        <span class="flex-1 text-sm">
          {t('prPage.files')} {model.files().length}
        </span>
        <Show when={viewed()}>
          <span class="text-xs text-ink-muted">
            {t('prPage.viewedProgress', {
              count: viewedCount(),
              total: model.files().length,
            })}
          </span>
        </Show>
        <Button
          size="icon-sm"
          variant="ghost"
          aria-label={t('prPage.searchFiles')}
          aria-expanded={tree.searchOpen}
          onClick={() =>
            setTree({
              searchOpen: !tree.searchOpen,
              query: tree.searchOpen ? '' : tree.query,
            })
          }
        >
          <MagnifyingGlass class="size-4" />
        </Button>
        <Button
          size="icon-sm"
          variant="ghost"
          aria-label={t('prPage.collapseFolders')}
          onClick={collapseFolders}
        >
          <ArrowsIn class="size-4" />
        </Button>
        <Dropdown>
          <Dropdown.Trigger
            as={Button}
            size="icon-sm"
            variant="ghost"
            aria-label={t('prPage.filterFiles')}
          >
            <Funnel class="size-4" />
          </Dropdown.Trigger>
          <Dropdown.Content>
            <Dropdown.Item onSelect={() => setTree('filter', 'all')}>
              {t('prPage.allFiles')}
            </Dropdown.Item>
            <Dropdown.Item onSelect={() => setTree('filter', 'commented')}>
              {t('prPage.commented')}
            </Dropdown.Item>
            <Show when={viewed()}>
              <Dropdown.Item onSelect={() => setTree('filter', 'unviewed')}>
                {t('prPage.unviewed')}
              </Dropdown.Item>
            </Show>
          </Dropdown.Content>
        </Dropdown>
      </div>
      <Show when={tree.searchOpen}>
        <div class="p-2">
          <Input
            type="search"
            aria-label={t('prPage.searchFiles')}
            placeholder={t('prPage.searchFiles')}
            value={tree.query}
            onInput={(event) => setTree('query', event.currentTarget.value)}
          />
        </div>
      </Show>
      <ScrollArea.Root class="flex-1">
        <ScrollArea.Viewport class="p-2">
          <FileTree.Root
            aria-label={t('prPage.files')}
            items={files()}
            path={(file) => file.path}
            selected={review.active()}
            closedPaths={tree.closedFolders}
            onClosedPathsChange={(paths) => setTree('closedFolders', paths)}
            showDirectoryDisclosure={false}
            onSelect={(file) => {
              activateFile(file.path);
              setTree('popover', false);
            }}
          >
            {(node) => (
              <>
                <FileTree.Icon>
                  <File class="size-4" />
                </FileTree.Icon>
                <FileTree.Name
                  class={
                    viewed()?.includes(node.path) &&
                    review.active() !== node.path
                      ? 'text-ink-extra-muted'
                      : undefined
                  }
                />
                <Show when={counts()[node.path]}>
                  <span class="inline-flex items-center gap-1 text-xs text-ink-muted">
                    <Chat class="size-3" />
                    {counts()[node.path]}
                  </span>
                </Show>
                <DiffCounts
                  additions={node.item.additions}
                  deletions={node.item.deletions}
                />
                <StatusLetter kind={node.item.kind} />
              </>
            )}
          </FileTree.Root>
          <Show when={files().length === 0}>
            <p class="p-3 text-sm text-ink-muted">{t('prPage.noFiles')}</p>
          </Show>
        </ScrollArea.Viewport>
        <ScrollArea.Scrollbar />
      </ScrollArea.Root>
    </div>
  );
  return (
    <div
      ref={setRoot}
      class="relative flex min-h-[calc(var(--pr-page-height)-var(--pr-body-header-offset,var(--pr-tabs-offset,var(--pr-tabs-height))))] min-w-0 @container/pr-changes"
    >
      <DiffView.Root
        files={model.files()}
        patch={model.patch() ?? ''}
        diffStyle={effectiveDiffStyle()}
        active={review.active()}
        collapse={{
          isCollapsed: review.isCollapsed,
          toggle: review.toggleCollapsed,
          toggleAll: review.toggleAllCollapsed,
          anyExpanded: review.anyExpanded,
        }}
      >
        <div class="flex min-w-0 flex-1 flex-col">
          <Show when={props.showControls ?? true}>
            <div
              ref={setToolbarOrigin}
              aria-hidden="true"
              class="h-0 shrink-0"
            />
            <div
              ref={setToolbar}
              class={cn(
                'sticky z-10 flex h-12 shrink-0 items-center gap-2 px-4 touch:px-(--mobile-chrome-gutter) not-touch:@min-[720px]/pr-changes:pl-14.5 not-touch:@min-[720px]/pr-changes:pr-6',
                toolbarStuck() && 'bg-surface'
              )}
              style={{
                top: 'var(--pr-tabs-offset, var(--pr-tabs-height, 0px))',
              }}
            >
              <Show when={props.showDiffStyle ?? true}>
                <Show
                  when={canSplit()}
                  fallback={
                    <span class="text-sm text-ink-muted">
                      {t('prPage.unified')}
                    </span>
                  }
                >
                  <DiffView.StyleToggle
                    value={effectiveDiffStyle()}
                    onChange={selectDiffStyle}
                    splitDisabled={!canSplit()}
                  />
                </Show>
              </Show>
              <span class="flex-1" />
              <div class="hidden items-center gap-1 @min-[401px]/pr-changes:flex">
                <DiffView.CollapseAll iconOnly />
                <Button
                  size="icon-sm"
                  variant="ghost"
                  aria-label={t('prPage.refresh')}
                  disabled={model.refreshing()}
                  onClick={refresh}
                >
                  <ArrowsClockwise class="size-4" />
                </Button>
              </div>
              <div class="@min-[401px]/pr-changes:hidden">
                <PrChangesActions />
              </div>
              <Show when={treeAvailable()}>
                <Popover.Root
                  open={!docked() && tree.popover}
                  onOpenChange={(open) => setTree('popover', open)}
                  placement="bottom-end"
                >
                  <Switch>
                    <Match when={docked()}>
                      <Button
                        size="icon-sm"
                        variant="ghost"
                        aria-label={t('prPage.tree')}
                        aria-expanded={layout.treeOpen()}
                        onClick={layout.toggleTree}
                      >
                        <Sidebar class="size-4" />
                      </Button>
                    </Match>
                    <Match when={!docked()}>
                      <Popover.Trigger
                        as={Button}
                        size="icon-sm"
                        variant="ghost"
                        aria-label={t('prPage.tree')}
                      >
                        <Sidebar class="size-4" />
                      </Popover.Trigger>
                    </Match>
                  </Switch>
                  <Popover.Portal>
                    <Popover.Content
                      class="menu-surface z-modal flex h-[min(--spacing(140),75vh)] w-80 max-w-[90vw] flex-col overflow-hidden rounded-xl"
                      aria-label={t('prPage.files')}
                    >
                      <TreeBody />
                    </Popover.Content>
                  </Popover.Portal>
                </Popover.Root>
              </Show>
            </div>
          </Show>
          <Show when={model.refreshError()}>
            {(error) => (
              <p role="status" class="px-4 py-2 text-sm text-failure">
                {error()}
              </p>
            )}
          </Show>
          <Switch>
            <Match when={model.patchStatus() === 'error'}>
              <div class="flex flex-1 flex-col items-center justify-center gap-3">
                <span class="text-sm text-ink-muted">
                  {t('prPage.loadChangesError')}
                </span>
                <Button
                  size="sm"
                  variant="secondary"
                  onClick={model.retryPatch}
                >
                  {t('prPage.retry')}
                </Button>
              </div>
            </Match>
            <Match
              when={
                model.patch() !== undefined && prDiffTooLarge(model.changeset())
              }
            >
              <PrDiffUnavailable
                reason={t('prPage.diffTooLarge')}
                url={page()?.pullRequest.url ?? context.host.pullRequestUrl()}
              />
            </Match>
            <Match
              when={model.patch() !== undefined && model.files().length > 0}
            >
              <DiffView.Stack
                scrollElement={props.scroller}
                stickyOffset={
                  props.showControls === false
                    ? 'var(--pr-tabs-offset, var(--pr-tabs-height, 0px))'
                    : 'calc(var(--pr-tabs-offset, var(--pr-tabs-height, 0px)) + 3rem)'
                }
                contentClass={cn('px-0', props.contentClass)}
                headerClass="h-12 border-0"
                fileClass="border-0"
                fileOffset={2}
                fileVariant="filled"
                collapseOnHeaderClick
                renderNote={(entry) =>
                  entry.file.patchOmitted && !entry.file.binary ? (
                    <PrDiffUnavailable
                      reason={t('prPage.diffTooLarge')}
                      url={prDiffFileUrl(
                        model.changeset(),
                        entry.file,
                        page()?.pullRequest.url ?? context.host.pullRequestUrl()
                      )}
                    />
                  ) : undefined
                }
                hunkSeparators="metadata"
                unsafeCSS="[data-separator] { background: rgb(from var(--color-accent) r g b / 0.1); color: var(--color-ink); }"
                footer={(entry) => (
                  <div class="px-3">
                    <Key
                      each={[
                        ...(page()?.timeline.flatMap((item) =>
                          item.kind === 'github-comment' &&
                          item.item.path === entry.file.path &&
                          !prCommentHasInlineAnchor(item.item)
                            ? [
                                {
                                  comment: item.item,
                                  replies: item.replies,
                                  pending: false,
                                },
                              ]
                            : []
                        ) ?? []),
                        ...threads().filter(
                          (thread) =>
                            thread.comment.path === entry.file.path &&
                            !prPageThreadHasRenderedRow(
                              thread.comment,
                              entry.diff
                            )
                        ),
                      ]}
                      by={(thread) =>
                        `${thread.comment.source}:${thread.comment.id}`
                      }
                    >
                      {(thread) => (
                        <Card variant="filled" offset={1} class="border-0">
                          <Card.Body class="px-3 py-0">
                            <PrTimelineComment
                              comment={thread().comment}
                              replies={thread().replies}
                              pending={thread().pending}
                              onFile={activateFile}
                            />
                          </Card.Body>
                        </Card>
                      )}
                    </Key>
                  </div>
                )}
                header={(entry) => (
                  <>
                    <DiffView.CollapseButton />
                    <StatusLetter kind={entry.file.kind} />
                    <span
                      class="min-w-0 flex-1 truncate text-sm font-medium"
                      title={entry.file.path}
                    >
                      {entry.file.path.split('/').at(-1)}{' '}
                      <span class="hidden font-normal text-ink-muted @min-[401px]/pr-changes:inline">
                        {entry.file.path.slice(
                          0,
                          entry.file.path.lastIndexOf('/') + 1
                        )}
                      </span>
                    </span>
                    <CopyButton
                      size="icon-sm"
                      variant="ghost"
                      aria-label={t('prPage.copyPath')}
                      icon={<Copy class="size-3.5" />}
                      onClick={() => copyPath(entry.file.path)}
                    />
                    <DiffView.FileCounts />
                    <Show when={counts()[entry.file.path]}>
                      <span class="inline-flex items-center gap-1 text-xs text-ink-muted">
                        <Chat class="size-3.5" />
                        {counts()[entry.file.path]}
                      </span>
                    </Show>
                    <Show when={actions.markViewed.available()}>
                      <Checkbox
                        size="sm"
                        aria-label={t('prPage.markViewed')}
                        checked={viewed()?.includes(entry.file.path) ?? false}
                        onChange={(value) =>
                          fireAndForget(
                            Promise.resolve(
                              actions.markViewed.run?.(entry.file.path, value)
                            ),
                            'pr-mark-viewed'
                          )
                        }
                      >
                        <Checkbox.Control />
                        <Checkbox.Label class="hidden text-xs text-ink-muted @min-[401px]/pr-changes:inline">
                          {t('prPage.viewed')}
                        </Checkbox.Label>
                      </Checkbox>
                    </Show>
                  </>
                )}
                annotations={comments.annotations}
                renderAnnotation={comments.renderAnnotation}
                selection={comments.selection}
                onSelectLines={comments.onSelectLines}
              />
            </Match>
            <Match when={notReady()}>
              {(state) => (
                <PrDiffUnavailable
                  reason={state().message}
                  url={page()?.pullRequest.url ?? context.host.pullRequestUrl()}
                />
              )}
            </Match>
            <Match
              when={
                model.state().kind === 'load_error' ||
                model.state().kind === 'failed'
              }
            >
              <div class="flex flex-1 flex-col items-center justify-center gap-3 text-sm text-ink-muted">
                <span>{t('prPage.loadChangesError')}</span>
                <Button size="sm" variant="secondary" onClick={refresh}>
                  {t('prPage.retry')}
                </Button>
              </div>
            </Match>
            <Match
              when={
                model.state().kind === 'loading' ||
                model.state().kind === 'capturing' ||
                model.patchStatus() === 'pending' ||
                (model.patch() === undefined && model.files().length > 0)
              }
            >
              <PrChangesSkeleton contentClass={props.contentClass} />
            </Match>
            <Match when={true}>
              <div class="flex flex-1 items-center justify-center text-sm text-ink-muted">
                {t('prPage.noChanges')}
              </div>
            </Match>
          </Switch>
        </div>
        <Show when={docked() && layout.treeOpen()}>
          <aside
            class="sticky flex w-90 shrink-0 flex-col self-start"
            style={{
              top: 'var(--pr-tabs-offset, var(--pr-tabs-height, 0px))',
              height:
                'calc(var(--pr-page-height) - var(--pr-body-header-offset, var(--pr-tabs-offset, var(--pr-tabs-height))))',
            }}
          >
            <TreeBody />
          </aside>
        </Show>
      </DiffView.Root>
    </div>
  );
}
