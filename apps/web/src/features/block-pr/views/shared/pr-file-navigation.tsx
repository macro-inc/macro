import { useChanges } from '@app/features/changes/changes';
import { t } from '@app/lib/i18n';
import { useFlow } from '@app/observability/flow';
import { fireAndForget } from '@core/util/fireAndForget';
import CaretDown from '@icon/system/regular/caret-down.svg';
import CaretUp from '@icon/system/regular/caret-up.svg';
import Chat from '@icon/system/regular/chat.svg';
import File from '@icon/system/regular/file.svg';
import { Button, CountBadge } from '@ui';
import { type JSX, Show } from 'solid-js';
import { usePrPage } from '../../context/pr-page-context';
import { prDiffTooLarge } from '../../primitives/pr-diff-state';
import {
  prAdjacentFile,
  prAdjacentUnviewedFile,
  prReviewIslandVisible,
} from '../../primitives/pr-page-state';
import { PrChangesActions } from './pr-changes-actions';

export function usePrFileSelection() {
  const { page } = usePrPage();
  const { layout, review } = useChanges();
  const flow = useFlow();
  return (path: string) =>
    fireAndForget(
      flow.task('pr.navigate-file', async (span) => {
        const id = page()?.id;
        if (id) span.setAttr('pr.id', id);
        layout.open();
        review.activate(path);
      }),
      'pr-file-navigation'
    );
}

/** Navigation shared by the desktop picker and the parent-owned phone drawers. */
export function PrFileNavigation(props: {
  trigger: JSX.Element;
  onFile?: (path: string) => void;
}) {
  const { page, actions } = usePrPage();
  const { model, review } = useChanges();
  const openFile = usePrFileSelection();
  const paths = () => model.files().map((file) => file.path);
  const hasViewed = () =>
    page()?.viewedFiles !== undefined && actions.markViewed.available();
  const viewedCount = () =>
    paths().filter((path) => page()?.viewedFiles?.includes(path)).length;
  const neighbor = (direction: -1 | 1) => {
    if (hasViewed()) {
      return prAdjacentUnviewedFile(
        paths(),
        page()?.viewedFiles ?? [],
        review.active(),
        direction
      );
    }
    const current =
      paths()[Math.max(0, paths().indexOf(review.active() ?? ''))];
    return prAdjacentFile(paths(), current, direction);
  };
  const jump = (direction: -1 | 1) => {
    const path = neighbor(direction);
    if (!path) return;
    if (props.onFile) props.onFile(path);
    else openFile(path);
  };

  return (
    <>
      {props.trigger}
      <Show when={hasViewed()}>
        <span class="px-1 text-xs text-ink-muted">
          {t('prPage.viewedProgress', {
            count: viewedCount(),
            total: paths().length,
          })}
        </span>
      </Show>
      <Button
        size="icon-sm"
        variant="ghost"
        aria-label={t(
          hasViewed() ? 'prPage.previousFile' : 'prPage.previousFileAll'
        )}
        disabled={!neighbor(-1)}
        onClick={() => jump(-1)}
      >
        <CaretUp class="size-4 touch:size-5" />
      </Button>
      <Button
        size="icon-sm"
        variant="ghost"
        aria-label={t(hasViewed() ? 'prPage.nextFile' : 'prPage.nextFileAll')}
        disabled={!neighbor(1)}
        onClick={() => jump(1)}
      >
        <CaretDown class="size-4 touch:size-5" />
      </Button>
    </>
  );
}

/** Phone parent keeps FloatRegion and its Files and Review drawers. */
export function PrPhoneReviewIslandContent(props: {
  onFiles: () => void;
  onReview: () => void;
  onFile?: (path: string) => void;
}) {
  const { page, actions } = usePrPage();
  const { model, review, layout } = useChanges();
  const position = () =>
    Math.max(
      0,
      model.files().findIndex((file) => file.path === review.active())
    ) + 1;
  return (
    <Show
      when={
        !prDiffTooLarge(model.changeset()) &&
        prReviewIslandVisible(layout.changesVisible(), model.files().length)
      }
    >
      <PrFileNavigation
        onFile={props.onFile}
        trigger={
          <Button
            size="sm"
            variant="ghost"
            aria-label={t('prPage.filePositionLabel', {
              count: position(),
              total: model.files().length,
            })}
            onClick={props.onFiles}
          >
            <File class="size-4 touch:size-5" aria-hidden="true" />
            {t('prPage.filePosition', {
              count: position(),
              total: model.files().length,
            })}
          </Button>
        }
      />
      <PrChangesActions />
      <Show when={actions.submitReview.available()}>
        <Button size="sm" variant="ghost" onClick={props.onReview}>
          <Chat class="size-5" />
          {t('prPage.review')}
          <Show when={page()?.pendingComments.length}>
            <CountBadge count={page()?.pendingComments.length ?? 0} />
          </Show>
        </Button>
      </Show>
    </Show>
  );
}
