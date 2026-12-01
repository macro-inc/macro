import type { InlineTagsPill } from '@property/tags/EntityRowTags';
import { TagDot } from '@property/tags/TagDot';
import { useDocTags } from '@property/tags/useDocTags';
import { EntityType } from '@service-properties/generated/schemas/entityType';
import { Badge } from '@ui';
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
          {(tag) => (
            <Badge
              variant="secondary"
              size="xs"
              class="min-w-0 max-w-[30ch] gap-1.5"
            >
              <TagDot color={tag.color} />
              <span class="min-w-0 truncate">{tag.label}</span>
            </Badge>
          )}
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
