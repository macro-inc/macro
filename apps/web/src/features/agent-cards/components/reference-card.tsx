import {
  lastRefreshedAt,
  useRefreshes,
} from '@app/features/block-artifact/queries/refresh';
import {
  EntityIcon,
  type EntityIconSelector,
} from '@core/component/EntityIcon';
import { useItemPreviewData } from '@core/component/ItemPreview';
import { formatDate } from '@core/util/date';
import ArrowUpRight from '@icon/system/regular/arrow-up-right.svg';
import { isAccessiblePreviewItem } from '@queries/preview/types';
import type { ItemType } from '@service-storage/client';
import { Item } from '@ui';
import { type JSX, Show } from 'solid-js';
import { itemKind } from '../core/labels';
import type { CardItemType } from '../core/types';
import { Card, CardSingle } from './kit/card';

/** The card types the preview service loads by id, and as what. */
export type LoadableType = Exclude<CardItemType, 'calendar_event'>;

export const PREVIEW_TYPES: Record<LoadableType, ItemType> = {
  document: 'document',
  database: 'database',
  email_thread: 'email',
  project: 'project',
  channel: 'channel',
  routine: 'routine',
  form: 'form',
  initiative: 'initiative',
};

const FALLBACK_ICONS: Record<Exclude<LoadableType, 'document'>, string> = {
  database: 'database',
  email_thread: 'email',
  project: 'project',
  channel: 'channel',
  routine: 'routine',
  form: 'form',
  initiative: 'initiative',
};

/** The icon an item gets before it loads: what the agent said it was. */
export function fallbackIcon(
  type: LoadableType,
  fileType?: string | null
): EntityIconSelector {
  if (type === 'document') {
    return (fileType?.toLowerCase() || 'md') as EntityIconSelector;
  }
  return FALLBACK_ICONS[type] as EntityIconSelector;
}

/** The arrow a card that opens its item ends with. */
export function OpenArrow() {
  return (
    <ArrowUpRight
      class="size-4 flex-none text-ink-subtle transition-colors group-hover/card:text-ink-muted"
      aria-hidden="true"
    />
  );
}

/**
 * One item as a card, from values already worked out: its media, its name
 * and a line about it. Always 72 tall; the whole card opens the item when it
 * can be opened.
 */
export function ReferenceCardView(props: {
  media: JSX.Element;
  title: string;
  meta: string;
  onOpen?: (event: MouseEvent) => void;
  /** Out of reach: no access, or gone. */
  muted?: boolean;
  /** Gone: the title is struck through. */
  deleted?: boolean;
}) {
  return (
    <Card
      width="compact"
      height={72}
      onOpen={props.onOpen}
      label={`Open ${props.title}`}
      muted={props.muted}
      data-agent-card="reference"
    >
      <CardSingle
        media={props.media}
        title={props.title}
        struck={props.deleted}
        description={props.meta}
        trailing={
          <Show when={props.onOpen}>
            <OpenArrow />
          </Show>
        }
      />
    </Card>
  );
}

/**
 * One workspace item, loaded with the viewer's own access: what a card or a
 * row shows of it. Before the item loads, and for a viewer who cannot open
 * it, the title is its kind and the meta says why it cannot be opened -
 * never what is inside.
 */
export function useReferenceItem(
  props: () => { type: LoadableType; id: string; fileType?: string | null },
  options: {
    /** Say when an artifact's data was last refreshed: one more read. */
    refreshSummary?: boolean;
  } = {}
) {
  const data = useItemPreviewData(() => ({
    id: props().id,
    type: PREVIEW_TYPES[props().type],
  }));
  const preview = () => data.item();
  const accessible = () => {
    const item = preview();
    return isAccessiblePreviewItem(item) ? item : undefined;
  };
  const missing = () => {
    const item = preview();
    return item.loading ? undefined : item.access;
  };
  const fileType = () =>
    accessible()?.fileType ?? props().fileType ?? undefined;
  const kind = () => itemKind(props().type, fileType());
  const title = () => (accessible() ? data.name() : undefined) || kind();
  // An artifact stands for the data its routines keep current, so its card
  // says when they last did, in place of when its page last changed.
  const isArtifact = () =>
    !!options.refreshSummary &&
    !!accessible() &&
    props().type === 'document' &&
    fileType()?.toLowerCase() === 'artifact';
  const refreshes = useRefreshes(() => props().id, isArtifact);
  const refreshedAt = () =>
    isArtifact() && refreshes.isSuccess
      ? lastRefreshedAt(refreshes.data)
      : undefined;
  const meta = () => {
    if (missing() === 'no_access') return `${kind()} · You don't have access`;
    if (missing() === 'does_not_exist') return `${kind()} · Deleted`;
    const refreshed = refreshedAt();
    if (refreshed) return `${kind()} · Refreshed ${formatDate(refreshed)}`;
    const isEmail = props().type === 'email_thread';
    const owner = isEmail ? accessible()?.owner : undefined;
    const updatedAt = accessible()?.updatedAt;
    const updated = updatedAt ? formatDate(updatedAt) : undefined;
    return [
      kind(),
      owner,
      updated && (isEmail ? updated : `Updated ${updated}`),
    ]
      .filter(Boolean)
      .join(' · ');
  };
  const open = (event: MouseEvent) => {
    const item = accessible();
    if (!item) return;
    data.onPreviewClick(
      item.type,
      item.id,
      item.fileType,
      item.subType?.type,
      event.shiftKey
    );
  };
  const icon = (): EntityIconSelector =>
    accessible()
      ? data.targetType()
      : fallbackIcon(props().type, props().fileType);
  return {
    title,
    meta,
    icon,
    /** Opens the item; absent while it cannot be opened. */
    open: () => (accessible() ? open : undefined),
    muted: () => missing() === 'no_access' || missing() === 'does_not_exist',
    deleted: () => missing() === 'does_not_exist',
  };
}

/** One workspace item as a card; see {@link useReferenceItem}. */
export function ReferenceCard(props: {
  type: LoadableType;
  id: string;
  fileType?: string | null;
}) {
  const item = useReferenceItem(() => props, { refreshSummary: true });
  return (
    <ReferenceCardView
      media={
        <Item.Media class="self-center">
          <EntityIcon targetType={item.icon()} size="sm" />
        </Item.Media>
      }
      title={item.title()}
      meta={item.meta()}
      onOpen={item.open()}
      muted={item.muted()}
      deleted={item.deleted()}
    />
  );
}
