import { t } from '@app/lib/i18n';
import type { InlineTagsPill } from '@property/tags/EntityRowTags';
import { TagDot } from '@property/tags/TagDot';
import { type ResolvedTag, useDocTags } from '@property/tags/useDocTags';
import { useSoupResolvedTags } from '@property/tags/useSoupResolvedTags';
import { EntityType } from '@service-properties/generated/schemas/entityType';
import type { SoupProperty } from '@service-storage/generated/schemas/soupProperty';
import { Badge, Tooltip } from '@ui';
import { cn } from '@ui/utils/classname';
import { For, Show } from 'solid-js';
import { Dynamic } from 'solid-js/web';

/** A project's tags among its property pills; editors pick them with `pill`. */
export function ProjectTags(props: {
  projectId: string;
  canEdit: boolean;
  /** `InlineTagsSheetPill` on touch, where tags are picked in a sheet. */
  pill: typeof InlineTagsPill;
}) {
  const docTags = useDocTags(props.projectId, EntityType.INITIATIVE);
  return (
    <Show
      when={props.canEdit}
      fallback={
        <For each={docTags.appliedTags()}>
          {(tag) => <TagBadge tag={tag} class="max-w-[30ch]" />}
        </For>
      }
    >
      <Dynamic
        component={props.pill}
        docTags={docTags}
        variant="secondary"
        size="xs"
        showPlaceholder
        class="shrink-0"
      />
    </Show>
  );
}

function TagBadge(props: { tag: ResolvedTag; class?: string }) {
  return (
    <Badge
      variant="secondary"
      size="xs"
      class={cn('min-w-0 gap-1.5', props.class)}
    >
      <TagDot color={props.tag.color} />
      <span class="min-w-0 truncate">{props.tag.label}</span>
    </Badge>
  );
}

/**
 * A row's tags for a viewer who can't edit the project: the row's chips and
 * overflow count, without the picker that would offer a write.
 */
export function ProjectRowReadOnlyTags(props: {
  properties: SoupProperty[] | undefined;
  maxVisible: number;
  class?: string;
}) {
  const tags = useSoupResolvedTags(() => props.properties);
  // A sole tag keeps its named chip, as editable rows do.
  const visible = () =>
    tags().length === 1 ? tags() : tags().slice(0, props.maxVisible);
  const hidden = () => tags().length - visible().length;
  return (
    <Show when={tags().length > 0}>
      <span class={cn('flex items-center gap-1', props.class)}>
        <For each={visible()}>
          {(tag) => (
            // The chip truncates long names; the tooltip keeps them readable.
            <Tooltip as="span" label={tag.label} class="min-w-0">
              <TagBadge tag={tag} class="max-w-[14ch]" />
            </Tooltip>
          )}
        </For>
        <Show when={hidden() > 0}>
          <Badge variant="secondary" size="xs" class="shrink-0">
            {visible().length > 0
              ? t('viewMenus.moreTagCount', { count: hidden() })
              : t('viewMenus.tagCount', { count: hidden() })}
          </Badge>
        </Show>
      </span>
    </Show>
  );
}
