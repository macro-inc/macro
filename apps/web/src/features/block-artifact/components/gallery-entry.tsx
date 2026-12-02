/**
 * One artifact in the team gallery: its name, who listed it, when its
 * version was saved and how often it was remixed. Desktop shows a card,
 * touch a row; both open it and remix it.
 */

import { formatLocale, t } from '@app/lib/i18n';
import GitFork from '@icon/system/regular/git-fork.svg';
import { Button, Card } from '@ui';
import type { GalleryItem } from '../core/gallery';

function updatedLabel(updatedAt: string): string {
  const date = new Intl.DateTimeFormat(formatLocale(), {
    dateStyle: 'medium',
  }).format(new Date(updatedAt));
  return t('artifacts.galleryUpdated', { date });
}

/** Who listed it, when it was saved, and how often it was remixed. */
function GalleryMeta(props: { item: GalleryItem }) {
  return (
    <>
      <span>{props.item.ownerName}</span>
      <span aria-hidden="true">·</span>
      <span>{updatedLabel(props.item.updatedAt)}</span>
      <span aria-hidden="true">·</span>
      <span>
        {t('artifacts.galleryRemixes', { count: props.item.remixCount })}
      </span>
    </>
  );
}

function RemixButton(props: {
  item: GalleryItem;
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

/** A gallery entry as a card, for desktop. */
export function GalleryCard(props: {
  item: GalleryItem;
  remixing: boolean;
  onOpen(shiftKey: boolean): void;
  onRemix(): void;
}) {
  return (
    <Card variant="raised" role="article" aria-label={props.item.name}>
      <Card.Header>
        <Card.Title class="truncate">{props.item.name}</Card.Title>
        <Card.Metadata class="gap-x-1.5">
          <GalleryMeta item={props.item} />
        </Card.Metadata>
      </Card.Header>
      <Card.Footer>
        <Card.Metadata>
          {t('artifacts.galleryVersion', {
            version: props.item.currentVersion,
          })}
        </Card.Metadata>
        <Card.Actions>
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

/** A gallery entry as a row, for touch: a tap opens it. */
export function GalleryRow(props: {
  item: GalleryItem;
  remixing: boolean;
  onOpen(): void;
  onRemix(): void;
}) {
  return (
    <li class="flex min-h-[44px] items-center gap-2 border-b border-edge-muted px-4 py-2">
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
      <RemixButton
        item={props.item}
        remixing={props.remixing}
        onRemix={props.onRemix}
      />
    </li>
  );
}
