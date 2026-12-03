/**
 * One artifact on the Artifacts page: a picture of its page, its name,
 * its owner, when it was last saved and, for one in the team's gallery, how
 * often it was remixed. Desktop shows a card, touch a row; both open it,
 * remix it and add it to Home. Also the page's empty state.
 */

import { formatLocale, t } from '@app/lib/i18n';
import GitFork from '@icon/system/regular/git-fork.svg';
import House from '@icon/system/regular/house.svg';
import SquaresFour from '@icon/system/regular/squares-four.svg';
import { Button, Card } from '@ui';
import { Show } from 'solid-js';
import type { ArtifactItem } from '../core/gallery';
import { ArtifactThumbnail } from './artifact-thumbnail';

function updatedLabel(updatedAt: string): string {
  const date = new Intl.DateTimeFormat(formatLocale(), {
    dateStyle: 'medium',
  }).format(new Date(updatedAt));
  return t('artifacts.galleryUpdated', { date });
}

/** Whose it is, when it was saved, and how often it was remixed. */
function GalleryMeta(props: { item: ArtifactItem }) {
  return (
    <>
      <span>{props.item.ownerName}</span>
      <span aria-hidden="true">·</span>
      <span>{updatedLabel(props.item.updatedAt)}</span>
      <Show when={props.item.gallery}>
        {(gallery) => (
          <>
            <span aria-hidden="true">·</span>
            <span>
              {t('artifacts.galleryRemixes', { count: gallery().remixCount })}
            </span>
          </>
        )}
      </Show>
    </>
  );
}

function RemixButton(props: {
  item: ArtifactItem;
  remixing: boolean;
  onRemix(): void;
}) {
  return (
    <Button
      variant="ghost"
      size="sm"
      disabled={props.remixing}
      onClick={() => props.onRemix()}
    >
      <GitFork class="size-4" />
      {props.remixing ? t('artifacts.galleryRemixing') : t('artifacts.remix')}
    </Button>
  );
}

/** Add to Home, where the page offers it. */
function AddToHomeButton(props: { onAddToHome?: () => void }) {
  return (
    <Show when={props.onAddToHome}>
      {(add) => (
        <Button
          variant="ghost"
          size="icon-sm"
          aria-label={t('artifacts.homeAdd')}
          tooltip={{ content: t('artifacts.homeAdd') }}
          onClick={() => add()()}
        >
          <House class="size-4" />
        </Button>
      )}
    </Show>
  );
}

/** An artifact as a card, for desktop: its preview over its details. */
export function GalleryCard(props: {
  item: ArtifactItem;
  remixing: boolean;
  onOpen(shiftKey: boolean): void;
  onRemix(): void;
  /** Add it to the person's Home; absent where Home widgets are off. */
  onAddToHome?: () => void;
}) {
  return (
    <Card variant="raised" role="article" aria-label={props.item.name}>
      <Card.Media class="border-b border-edge-divider">
        <ArtifactThumbnail
          documentId={props.item.documentId}
          class="w-full"
          onOpen={() => props.onOpen(false)}
        />
      </Card.Media>
      <Card.Header>
        <Card.Title class="truncate">{props.item.name}</Card.Title>
        <Card.Metadata class="gap-x-1.5">
          <GalleryMeta item={props.item} />
        </Card.Metadata>
      </Card.Header>
      <Card.Footer>
        <Card.Metadata>
          <Show when={props.item.gallery}>
            {(gallery) =>
              t('artifacts.galleryVersion', {
                version: gallery().currentVersion,
              })
            }
          </Show>
        </Card.Metadata>
        <Card.Actions>
          <AddToHomeButton onAddToHome={props.onAddToHome} />
          <RemixButton
            item={props.item}
            remixing={props.remixing}
            onRemix={props.onRemix}
          />
          <Button
            variant="secondary"
            size="sm"
            onClick={(event: MouseEvent) => props.onOpen(event.shiftKey)}
          >
            {t('artifacts.galleryOpen')}
          </Button>
        </Card.Actions>
      </Card.Footer>
    </Card>
  );
}

/** An artifact as a row, for touch: its preview, then its details; a tap opens it. */
export function GalleryRow(props: {
  item: ArtifactItem;
  remixing: boolean;
  onOpen(): void;
  onRemix(): void;
  /** Add it to the person's Home; absent where Home widgets are off. */
  onAddToHome?: () => void;
}) {
  return (
    <li class="flex min-h-[44px] items-center gap-3 border-b border-edge-muted px-4 py-2">
      <ArtifactThumbnail
        documentId={props.item.documentId}
        class="w-16 rounded-md bg-hover"
        onOpen={() => props.onOpen()}
      />
      <button
        type="button"
        data-press-surface=""
        class="flex min-w-0 flex-1 flex-col items-start gap-0.5 text-left"
        onClick={() => props.onOpen()}
      >
        <span class="w-full truncate text-sm font-medium text-ink">
          {props.item.name}
        </span>
        <span class="flex w-full flex-wrap gap-x-1.5 text-xs text-ink-muted">
          <GalleryMeta item={props.item} />
        </span>
      </button>
      <AddToHomeButton onAddToHome={props.onAddToHome} />
      <RemixButton
        item={props.item}
        remixing={props.remixing}
        onRemix={props.onRemix}
      />
    </li>
  );
}

/**
 * The page with nothing to show: what is missing and, where it helps, how to
 * make an artifact (ask an agent).
 */
export function ArtifactsEmpty(props: {
  title: string;
  body: string;
  onAskAgent?: () => void;
}) {
  return (
    <div class="flex flex-col items-center gap-4 px-4 pt-18 text-center">
      <span
        aria-hidden="true"
        class="flex size-12 shrink-0 items-center justify-center rounded-xl bg-active"
      >
        <SquaresFour class="size-5 text-ink-muted" />
      </span>
      <div class="flex flex-col items-center gap-1">
        <h2 class="text-[17px] font-semibold leading-6 text-ink">
          {props.title}
        </h2>
        <p class="max-w-100 text-sm leading-5 text-ink-muted">{props.body}</p>
      </div>
      <Show when={props.onAskAgent}>
        {(ask) => (
          <Button variant="primary" size="md" onClick={() => ask()()}>
            {t('artifacts.askAgent')}
          </Button>
        )}
      </Show>
    </div>
  );
}
