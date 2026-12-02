/**
 * What both gallery views show around the entries: loading, failure with
 * Retry, no team, and an empty or unmatched gallery.
 */

import { ListSkeleton } from '@app/components/view-shell/ListSkeleton';
import { t } from '@app/lib/i18n';
import { Button } from '@ui';
import { type JSX, Match, Switch } from 'solid-js';
import type { ArtifactGalleryModel } from '../../core/gallery';

function Notice(props: { title: string; body?: string; action?: JSX.Element }) {
  return (
    <div class="flex flex-col items-center gap-2 px-6 py-16 text-center text-sm">
      <p class="font-medium text-ink">{props.title}</p>
      {props.body ? <p class="max-w-sm text-ink-muted">{props.body}</p> : null}
      {props.action}
    </div>
  );
}

/** The gallery's state, or `children` once it has entries to show. */
export function GalleryBody(props: {
  model: ArtifactGalleryModel;
  children: JSX.Element;
}) {
  return (
    <Switch fallback={props.children}>
      <Match when={props.model.status() === 'loading'}>
        <ListSkeleton.Root label={t('artifacts.gallery')} class="px-4 pt-2">
          <ListSkeleton.Row>
            <ListSkeleton.Bar class="h-4 w-48" />
          </ListSkeleton.Row>
          <ListSkeleton.Row>
            <ListSkeleton.Bar class="h-4 w-40" />
          </ListSkeleton.Row>
          <ListSkeleton.Row>
            <ListSkeleton.Bar class="h-4 w-56" />
          </ListSkeleton.Row>
        </ListSkeleton.Root>
      </Match>
      <Match when={props.model.status() === 'error'}>
        <Notice
          title={t('artifacts.galleryLoadFailed')}
          action={
            <Button
              variant="secondary"
              size="sm"
              onClick={() => props.model.retry()}
            >
              {t('artifacts.galleryRetry')}
            </Button>
          }
        />
      </Match>
      <Match when={props.model.status() === 'no-team'}>
        <Notice title={t('artifacts.galleryNoTeam')} />
      </Match>
      <Match when={props.model.total() === 0}>
        <Notice
          title={t('artifacts.galleryEmpty')}
          body={t('artifacts.galleryEmptyBody')}
        />
      </Match>
      <Match when={props.model.items().length === 0}>
        <Notice title={t('artifacts.gallerySearchEmpty')} />
      </Match>
    </Switch>
  );
}
