/**
 * What both Artifacts views show around the entries: loading, failure with
 * Retry, no artifacts at all (ask an agent to make one), an empty tab, and a
 * search that matches nothing.
 */

import { t } from '@app/lib/i18n';
import { Button } from '@ui';
import { type JSX, Match, Switch } from 'solid-js';
import { match } from 'ts-pattern';
import { ArtifactsEmpty } from '../../components/gallery-entry';
import type { ArtifactsPageModel, ArtifactsTab } from '../../core/gallery';

function emptyTab(tab: ArtifactsTab) {
  return match(tab)
    .with('all', 'yours', () => ({
      title: t('artifacts.yoursEmpty'),
      body: t('artifacts.emptyBody'),
      ask: true,
    }))
    .with('shared', () => ({
      title: t('artifacts.sharedEmpty'),
      body: t('artifacts.sharedEmptyBody'),
      ask: false,
    }))
    .with('team', () => ({
      title: t('artifacts.galleryEmpty'),
      body: t('artifacts.galleryEmptyBody'),
      ask: false,
    }))
    .exhaustive();
}

/** The page's state, or `children` once the tab has entries to show. */
export function GalleryBody(props: {
  model: ArtifactsPageModel;
  /** Placeholders shaped like the view's entries. */
  skeleton: JSX.Element;
  children: JSX.Element;
}) {
  const empty = () => emptyTab(props.model.tab());
  return (
    <Switch fallback={props.children}>
      <Match when={props.model.status() === 'loading'}>{props.skeleton}</Match>
      <Match when={props.model.status() === 'error'}>
        <div
          role="alert"
          class="flex flex-col items-center gap-3 px-4 pt-18 text-center text-sm"
        >
          <p class="text-ink-muted">{t('artifacts.galleryLoadFailed')}</p>
          <Button
            variant="secondary"
            size="md"
            onClick={() => props.model.retry()}
          >
            {t('artifacts.galleryRetry')}
          </Button>
        </div>
      </Match>
      <Match when={props.model.total() === 0}>
        <ArtifactsEmpty
          title={t('artifacts.empty')}
          body={t('artifacts.emptyBody')}
          onAskAgent={props.model.askAgent}
        />
      </Match>
      <Match when={props.model.tabTotal() === 0}>
        <ArtifactsEmpty
          title={empty().title}
          body={empty().body}
          onAskAgent={empty().ask ? props.model.askAgent : undefined}
        />
      </Match>
      <Match when={props.model.items().length === 0}>
        <p class="px-4 pt-18 text-center text-sm text-ink-muted">
          {t('artifacts.gallerySearchEmpty')}
        </p>
      </Match>
    </Switch>
  );
}
