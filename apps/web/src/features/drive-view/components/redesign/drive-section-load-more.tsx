import { t } from '@app/lib/i18n';
import { fireAndForget } from '@core/util/fireAndForget';
import { Button, Spinner } from '@ui';
import { For, Match, Switch } from 'solid-js';
import type { DriveSharedSection } from '../../context/drive-source';

/**
 * The foot of a Shared with me section that pages on its own: Load more for
 * that section only, its status while the next page loads, or Try again when
 * its read failed.
 */
export function DriveSectionLoadMore(props: {
  section: string;
  hasMore: boolean;
  loading: boolean;
  failed: boolean;
  onLoadMore: () => void;
}) {
  return (
    <Switch>
      <Match when={props.loading}>
        <div
          role="status"
          class="flex items-center justify-center gap-2 py-3 text-xs text-ink-muted"
        >
          <Spinner size="sm" decorative />
          <span>{t('drive.loadingMore')}</span>
        </div>
      </Match>
      <Match when={props.failed}>
        <div
          role="alert"
          class="flex items-center justify-center gap-2 py-3 text-xs text-ink-muted"
        >
          <span>{t('drive.sharedSectionLoadFailed')}</span>
          <Button
            variant="secondary"
            size="sm"
            aria-label={t('drive.tryAgainInSection', {
              section: props.section,
            })}
            onClick={() => props.onLoadMore()}
          >
            {t('drive.tryAgain')}
          </Button>
        </div>
      </Match>
      <Match when={props.hasMore}>
        <div class="flex justify-center py-3">
          <Button
            variant="secondary"
            size="sm"
            aria-label={t('drive.loadMoreInSection', {
              section: props.section,
            })}
            onClick={() => props.onLoadMore()}
          >
            {t('drive.loadMore')}
          </Button>
        </div>
      </Match>
    </Switch>
  );
}

/** A section's title, as its header and its paging controls name it. */
export function driveSharedSectionTitle(scope: DriveSharedSection['scope']) {
  return scope === 'direct'
    ? t('drive.sharedSectionDirectTitle')
    : t('drive.sharedSectionTeamOrChannelTitle');
}

/**
 * Every section's paging controls in one place, for views that show
 * Shared with me without section headers (the touch Grid) or with no rows
 * at all.
 */
export function DriveSectionsLoadMore(props: {
  sections: readonly DriveSharedSection[];
}) {
  return (
    <For each={props.sections}>
      {(section) => (
        <DriveSectionLoadMore
          section={driveSharedSectionTitle(section.scope)}
          hasMore={section.hasMore()}
          loading={section.isLoadingMore()}
          failed={section.failed()}
          onLoadMore={() =>
            fireAndForget(section.loadMore(), 'drive-section-load-more')
          }
        />
      )}
    </For>
  );
}
