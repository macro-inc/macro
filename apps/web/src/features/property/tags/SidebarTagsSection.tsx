import { CollapsibleSection, ViewSidebar } from '@app/components/view-shell';
import { t } from '@app/lib/i18n';
import PlusIcon from '@icon/system/regular/plus.svg';
import { useCurrentTeamQuery } from '@queries/team/teams';
import type { TagScope } from '@service-properties/generated/schemas/tagScope';
import { Skeleton } from '@ui/components/Skeleton';
import { createSignal, Show } from 'solid-js';
import { TagTree } from './components/tag-tree';
import type { TagTreeNode, TreeTag } from './core/tag-tree';
import { TagEditorDialog } from './TagEditorDialog';
import { useTagSetsReady, useTagTree } from './tag-sets-context';

export type SidebarTagsSectionProps = {
  /** Tag option ids the view is currently showing. */
  activeIds: readonly string[];
  /** Receives the selection a row click asks for; the host stores it. */
  onActiveIdsChange: (ids: string[]) => void;
  open: boolean;
  onOpenChange: (open: boolean) => void;
  /** Runs after a row is chosen, for hosts that show the section in a menu. */
  onNavigate?: () => void;
  /**
   * Tag sets the section lists. New tags are created in the first scope, and
   * the editor offers team sharing only when `team` is included. Defaults to
   * personal and team.
   */
  scopes?: readonly TagScope[];
};

function nodeScope(node: TagTreeNode): TreeTag['scope'] | undefined {
  return node.tag?.scope ?? node.children.map(nodeScope).find(Boolean);
}

/**
 * A sidebar row is a destination, not a checkbox: choosing a tag shows that
 * tag alone, and choosing an active tag drops it from the selection.
 */
export function selectSidebarTag(
  activeIds: readonly string[],
  id: string
): string[] {
  if (activeIds.includes(id)) {
    return activeIds.filter((activeId) => activeId !== id);
  }
  return [id];
}

/**
 * The Tags section of a list view's sidebar: every tag the user can apply,
 * with the active ones highlighted, plus a shortcut to create one. Reads tag
 * sets from the nearest `TagSetsProvider`.
 */
export function SidebarTagsSection(props: SidebarTagsSectionProps) {
  const fullTree = useTagTree();
  const tagsReady = useTagSetsReady();
  const tree = () => {
    const scopes = props.scopes;
    if (!scopes) return fullTree();
    return fullTree().filter((node) => {
      const scope = nodeScope(node);
      return scope !== undefined && scopes.includes(scope);
    });
  };
  const [expanded, setExpanded] = createSignal<Record<string, boolean>>({});
  const containsActiveTag = (node: TagTreeNode): boolean =>
    Boolean(node.tag && props.activeIds.includes(node.tag.id)) ||
    node.children.some(containsActiveTag);
  const isExpanded = (node: TagTreeNode): boolean =>
    expanded()[node.id] ?? node.children.some(containsActiveTag);
  const toggle = (node: TagTreeNode) => {
    const nextOpen = !isExpanded(node);
    setExpanded((current) => ({ ...current, [node.id]: nextOpen }));
  };
  const teamQuery = useCurrentTeamQuery();
  const [creating, setCreating] = createSignal(false);
  const teamAvailable = () =>
    (props.scopes?.includes('team') ?? true) &&
    teamQuery.isSuccess &&
    Boolean(teamQuery.data?.team);
  const createScope = () => props.scopes?.[0] ?? 'user';

  return (
    <CollapsibleSection.Root
      sectionId="tags"
      sectionLabel={t('viewMenus.tags')}
      open={props.open}
      onOpenChange={props.onOpenChange}
    >
      <CollapsibleSection.Header>
        <CollapsibleSection.Trigger class="flex-1">
          <span class="min-w-0 truncate">{t('viewMenus.tags')}</span>
          <CollapsibleSection.Indicator />
        </CollapsibleSection.Trigger>
        <CollapsibleSection.Action
          type="button"
          aria-label={t('taskProperties.newTag')}
          onClick={() => setCreating(true)}
        >
          <PlusIcon class="size-3.5" />
        </CollapsibleSection.Action>
      </CollapsibleSection.Header>
      <CollapsibleSection.Content>
        <Show
          when={tree().length > 0}
          fallback={
            <Show
              when={tagsReady()}
              fallback={
                <Skeleton.List
                  label={t('taskProperties.loadingTags')}
                  variant="nav"
                  count={3}
                />
              }
            >
              <p class="px-3 py-2 text-sm text-ink-extra-muted">
                {t('taskProperties.noTagsYet')}
              </p>
            </Show>
          }
        >
          <ViewSidebar.Nav aria-label={t('viewMenus.tags')}>
            <TagTree
              nodes={tree()}
              activeIds={props.activeIds}
              isExpanded={isExpanded}
              onToggle={toggle}
              onSelect={(id) => {
                props.onActiveIdsChange(selectSidebarTag(props.activeIds, id));
                props.onNavigate?.();
              }}
            />
          </ViewSidebar.Nav>
        </Show>
      </CollapsibleSection.Content>
      <TagEditorDialog
        open={creating()}
        mode={{ type: 'create', initialScope: createScope() }}
        teamAvailable={teamAvailable()}
        onClose={() => setCreating(false)}
      />
    </CollapsibleSection.Root>
  );
}
