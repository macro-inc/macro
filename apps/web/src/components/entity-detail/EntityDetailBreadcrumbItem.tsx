import { ViewBreadcrumbs } from '@app/components/view-shell';
import type { EntityAppearance } from '@app/features/entity-appearance/core/appearance';
import { ChannelTitleIcon } from '@channel/components/ChannelTopIcon';
import { useSplitDisplayName } from '@components/app/split-layout/layoutUtils';
import {
  EntityIcon,
  type EntityIconSelector,
} from '@core/component/EntityIcon';
import { fileTypeToBlockName } from '@core/constant/allBlocks';
import { useItemIdentity } from '@queries/preview';
import type { ItemEntity } from '@queries/preview/types';
import { type JSX, Show } from 'solid-js';
import { DocumentTitleHoverCard } from './DocumentTitleHoverCard';
import type {
  EntityDetailNavigationEntry,
  EntityDetailTarget,
} from './entity-detail-target';

function breadcrumbIcon(target: EntityDetailTarget): EntityIconSelector {
  if (target.type === 'document') {
    return (target.subType?.type ??
      target.fileType ??
      'unknown') as EntityIconSelector;
  }
  return fileTypeToBlockName(target.type, true);
}

function breadcrumbChannelId(target: EntityDetailTarget): string | undefined {
  if (target.type === 'channel') return target.id;
  if (target.type === 'channel_message' || target.type === 'channel_thread') {
    return target.channelId;
  }
}
function fallbackBreadcrumbName(target: EntityDetailTarget) {
  if (target.fallbackName) return target.fallbackName;

  if (target.type === 'document' && target.subType?.type === 'task') {
    return 'New Task';
  }
  if (
    target.type === 'channel' ||
    target.type === 'channel_message' ||
    target.type === 'channel_thread'
  ) {
    return 'Channel';
  }
  return 'Untitled';
}

function BreadcrumbItem(props: {
  entry: EntityDetailNavigationEntry;
  order: number;
  name: string;
  setsSplitDisplayName?: boolean;
  appearance?: EntityAppearance | null;
  fileMenu?: JSX.Element;
}) {
  useSplitDisplayName(() =>
    props.setsSplitDisplayName ? props.name : undefined
  );

  const button = (item: { isActive: () => boolean; onSelect: () => void }) => (
    <ViewBreadcrumbs.Button
      class="gap-1.5"
      isActive={item.isActive()}
      onClick={item.onSelect}
      tooltip={props.entry.data.type === 'document' ? undefined : props.name}
    >
      <Show
        when={breadcrumbChannelId(props.entry.data)}
        fallback={
          <EntityIcon
            targetType={breadcrumbIcon(props.entry.data)}
            appearance={props.appearance}
            size="xs"
            class="shrink-0"
          />
        }
      >
        {(channelId) => (
          <ChannelTitleIcon channelId={channelId()} suppressClick />
        )}
      </Show>
      <span class="truncate">{props.name}</span>
    </ViewBreadcrumbs.Button>
  );

  return (
    <ViewBreadcrumbs.Item
      value={props.entry.value}
      metadata={props.entry.data}
      order={props.order}
    >
      {(item) => {
        const title = () => (
          <Show
            when={props.entry.data.type === 'document'}
            fallback={button(item)}
          >
            <DocumentTitleHoverCard
              documentId={props.entry.data.id}
              name={props.name}
            >
              {button(item)}
            </DocumentTitleHoverCard>
          </Show>
        );
        return (
          <Show when={props.fileMenu} fallback={title()}>
            {(fileMenu) => (
              <div class="flex min-w-0 items-center">
                {title()}
                <div class="shrink-0">{fileMenu()}</div>
              </div>
            )}
          </Show>
        );
      }}
    </ViewBreadcrumbs.Item>
  );
}

function LiveBreadcrumbItem(props: {
  entry: EntityDetailNavigationEntry;
  order: number;
  previewItem: ItemEntity;
  setsSplitDisplayName?: boolean;
  fileMenu?: JSX.Element;
}) {
  const accessible = useItemIdentity(() => props.previewItem);
  const name = () => {
    const current = accessible()?.rawName;
    if (current?.trim()) return current;

    return fallbackBreadcrumbName(props.entry.data);
  };

  return (
    <BreadcrumbItem
      entry={props.entry}
      order={props.order}
      name={name()}
      appearance={accessible()?.appearance}
      setsSplitDisplayName={props.setsSplitDisplayName ?? false}
      fileMenu={props.fileMenu}
    />
  );
}

export function EntityDetailBreadcrumbItem(props: {
  entry: EntityDetailNavigationEntry;
  order: number;
  setsSplitDisplayName?: boolean;
  /** Beside the title, as a loaded file's breadcrumb shows its menu. */
  fileMenu?: JSX.Element;
}) {
  return (
    <LiveBreadcrumbItem
      entry={props.entry}
      order={props.order}
      previewItem={{
        id: breadcrumbChannelId(props.entry.data) ?? props.entry.data.id,
        type: breadcrumbChannelId(props.entry.data)
          ? 'channel'
          : props.entry.data.type,
      }}
      setsSplitDisplayName={props.setsSplitDisplayName ?? false}
      fileMenu={props.fileMenu}
    />
  );
}
