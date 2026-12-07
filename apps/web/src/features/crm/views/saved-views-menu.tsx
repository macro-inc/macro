import { toast } from '@core/component/Toast/Toast';
import { fireAndForget } from '@core/util/fireAndForget';
import FloppyDiskIcon from '@icon/system/regular/floppy-disk.svg';
import LinkIcon from '@icon/system/regular/link.svg';
import PushPinIcon from '@icon/system/regular/push-pin.svg';
import StackIcon from '@icon/system/regular/stack.svg';
import TrashIcon from '@icon/system/regular/trash.svg';
import { Button, ButtonGroup, cn, copyFromMenu, Dropdown, Tabs } from '@ui';
import { createSignal, For, type JSX, Show } from 'solid-js';
import { unwrap } from 'solid-js/store';
import { CrmListSkeleton } from '../components/list-state';
import { useCrmContext } from '../context/crm-context';
import { useCrmWorkspace } from '../context/workspace-context';
import type { CrmViewConfig } from '../core/saved-view';
import { useApplyCrmView } from './apply-view';
import {
  useCrmPermissions,
  usePersonalCrmViews,
  useTeamCrmViews,
  useCrmUserId as useUserId,
} from './use-crm';

/**
 * Saved-view row: the name applies the view; trailing hover actions pin it
 * as the default, copy its share link (closing the menu), or delete it. The pin stays visible
 * on the current default.
 */
const SavedViewRow = (props: {
  name: string;
  isDefault?: boolean;
  onApply: () => void;
  onCopyLink: () => void;
  onSetDefault?: () => void;
  onDelete?: () => void;
}) => (
  <div class="group rounded-lg w-full flex items-center gap-0.5 pl-2 pr-1 hover:bg-ink/5">
    <button
      type="button"
      class="flex-1 min-w-0 truncate py-1.5 text-left text-sm"
      onClick={props.onApply}
    >
      {props.name}
    </button>
    <Show when={props.isDefault && !props.onSetDefault}>
      <PushPinIcon class="size-3.5 shrink-0 text-ink-muted" />
    </Show>
    <Show when={props.onSetDefault}>
      {(onSetDefault) => (
        <Button
          aria-label={props.isDefault ? 'Remove default' : 'Set as default'}
          tooltip={props.isDefault ? 'Remove default' : 'Set as default'}
          variant="ghost"
          size="icon-sm"
          class={cn(
            'size-6 shrink-0 p-1 text-ink-muted',
            !props.isDefault &&
              'opacity-0 group-hover:opacity-100 focus-visible:opacity-100'
          )}
          onClick={() => onSetDefault()()}
        >
          <PushPinIcon class="size-3.5" />
        </Button>
      )}
    </Show>
    <Button
      aria-label="Copy link"
      tooltip="Copy link"
      variant="ghost"
      size="icon-sm"
      class="size-6 shrink-0 p-1 text-ink-muted opacity-0 group-hover:opacity-100 focus-visible:opacity-100"
      onClick={props.onCopyLink}
    >
      <LinkIcon class="size-3.5" />
    </Button>
    <Show when={props.onDelete}>
      {(onDelete) => (
        <Button
          aria-label="Delete view"
          tooltip="Delete view"
          variant="ghost"
          size="icon-sm"
          class="size-6 shrink-0 p-1 text-ink-muted opacity-0 group-hover:opacity-100 focus-visible:opacity-100"
          onClick={() => onDelete()()}
        >
          <TrashIcon class="size-3.5" />
        </Button>
      )}
    </Show>
  </div>
);

const EmptyViewsHint = (props: { children: JSX.Element }) => (
  <div class="px-2 py-1.5 text-xs text-ink-extra-muted">{props.children}</div>
);

/**
 * Saved-views dropdown for the Customers view: personal and team-shared
 * snapshots of the full view state (filters, search, sort, tab), plus share
 * links that encode the same state into the URL (see
 * `queries/saved-view-codec.ts`).
 */
export function CompanyViewsMenu(
  props: { hideLabel?: boolean; grouped?: boolean } = {}
) {
  const copyShareLink = useCrmContext().copyViewLink;
  const { soup, queryFilters, searchText, activeTab } = useCrmWorkspace();
  const personal = usePersonalCrmViews();
  const team = useTeamCrmViews();
  const { canEditCrm } = useCrmPermissions();
  const userId = useUserId();

  const [open, setOpen] = createSignal(false);
  const [saveFormOpen, setSaveFormOpen] = createSignal(false);
  const [saveName, setSaveName] = createSignal('');
  const [saveScope, setSaveScope] = createSignal<'personal' | 'team'>(
    'personal'
  );

  const captureCurrentView = (): CrmViewConfig => ({
    kind: 'crm',
    // JSON-safe snapshot — the store's state must not leak by reference.
    filters: structuredClone(unwrap(queryFilters.state)),
    clientFilters: {
      and: [...soup.predicates.andIds()],
      or: [...soup.predicates.orIds()],
    },
    searchText: searchText(),
    sort: soup.sort.active().map((s) => s.id),
    activeTab: activeTab(),
  });

  const applyCrmView = useApplyCrmView();

  const applyView = (config: CrmViewConfig) => {
    applyCrmView(config);
    setOpen(false);
  };

  const copyViewLink = (config: CrmViewConfig) => {
    fireAndForget(
      copyFromMenu(() => copyShareLink(config)),
      'crm-views'
    );
    setOpen(false);
  };

  const saveCurrentView = () => {
    const name = saveName().trim();
    if (!name) return;
    const config = captureCurrentView();
    if (saveScope() === 'team') {
      team.add(name, config);
    } else {
      personal.create.mutate({ name, config });
    }
    setSaveFormOpen(false);
    setSaveName('');
    setOpen(false);
    // The menu that lists the new view closes with the save.
    toast.success('View saved');
  };

  const canDeleteTeamView = (createdBy: string | undefined) =>
    canEditCrm() || (createdBy !== undefined && createdBy === userId());

  const handleOpenChange = (isOpen: boolean) => {
    setOpen(isOpen);
    if (!isOpen) {
      setSaveFormOpen(false);
      setSaveName('');
    }
  };

  const triggerSize = () => {
    if (!props.hideLabel) return 'sm';
    return 'icon-md';
  };

  return (
    <Dropdown open={open()} onOpenChange={handleOpenChange}>
      <Dropdown.Trigger
        tooltip={props.hideLabel ? 'Views' : undefined}
        as={props.grouped ? ButtonGroup.Button : Button}
        variant="ghost"
        size={triggerSize()}
        aria-label={props.hideLabel ? 'Views' : undefined}
      >
        <StackIcon class="size-4 touch:size-6 shrink-0 pointer-events-none" />
        <Show when={!props.hideLabel}>
          <span>Views</span>
        </Show>
      </Dropdown.Trigger>

      <Dropdown.Content class="w-64">
        <Dropdown.Group>
          <Dropdown.GroupLabel>My views</Dropdown.GroupLabel>
          <For
            each={personal.views()}
            fallback={
              <Show
                when={!personal.isLoading()}
                fallback={
                  <CrmListSkeleton label="Loading views" count={2} panel />
                }
              >
                <EmptyViewsHint>No saved views</EmptyViewsHint>
              </Show>
            }
          >
            {(view) => (
              <SavedViewRow
                name={view.name}
                isDefault={view.config.isDefault === true}
                onApply={() => applyView(view.config)}
                onCopyLink={() => copyViewLink(view.config)}
                onSetDefault={() =>
                  personal.setDefault.mutate({
                    id: view.config.isDefault ? undefined : view.id,
                  })
                }
                onDelete={() => personal.remove.mutate({ id: view.id })}
              />
            )}
          </For>
        </Dropdown.Group>

        <Dropdown.Group>
          <Dropdown.GroupLabel>Team views</Dropdown.GroupLabel>
          <For
            each={team.views()}
            fallback={
              <Show
                when={!team.isLoading()}
                fallback={
                  <CrmListSkeleton label="Loading views" count={2} panel />
                }
              >
                <EmptyViewsHint>No team views</EmptyViewsHint>
              </Show>
            }
          >
            {(view) => (
              <SavedViewRow
                name={view.name}
                isDefault={view.id === team.defaultViewId()}
                onApply={() => applyView(view.config as CrmViewConfig)}
                onCopyLink={() => copyViewLink(view.config as CrmViewConfig)}
                onSetDefault={
                  canEditCrm()
                    ? () =>
                        team.setDefault(
                          view.id === team.defaultViewId() ? undefined : view.id
                        )
                    : undefined
                }
                onDelete={
                  canDeleteTeamView(view.createdBy)
                    ? () => team.remove(view.id)
                    : undefined
                }
              />
            )}
          </For>
        </Dropdown.Group>

        <Dropdown.Group>
          <Show
            when={saveFormOpen()}
            fallback={
              <Dropdown.Item
                closeOnSelect={false}
                onSelect={() => setSaveFormOpen(true)}
              >
                <FloppyDiskIcon class="size-3.5 shrink-0 text-ink-muted" />
                <span class="flex-1 truncate">Save current view…</span>
              </Dropdown.Item>
            }
          >
            <div class="flex flex-col gap-1.5 p-1.5">
              <input
                ref={(el) => requestAnimationFrame(() => el.focus())}
                value={saveName()}
                onInput={(e) => setSaveName(e.currentTarget.value)}
                onKeyDown={(e) => {
                  // Keep character keys / Enter away from the menu's
                  // typeahead and item selection; Escape still closes.
                  if (e.key === 'Escape') return;
                  e.stopPropagation();
                  if (e.key === 'Enter') saveCurrentView();
                }}
                placeholder="View name"
                class={cn(
                  'w-full rounded-md border border-edge-muted bg-transparent px-2 py-1 text-sm',
                  'outline-none focus:border-accent placeholder:text-ink-placeholder'
                )}
              />
              <div class="flex items-center justify-between gap-1.5">
                <Tabs
                  touch="segmented"
                  size="sm"
                  aria-label="View visibility"
                  value={saveScope()}
                  onChange={(value) => setSaveScope(value)}
                  options={[
                    { value: 'personal', label: 'Personal' },
                    { value: 'team', label: 'Team' },
                  ]}
                />
                <Button
                  variant="secondary"
                  size="sm"
                  disabled={!saveName().trim()}
                  onClick={saveCurrentView}
                >
                  Save
                </Button>
              </div>
            </div>
          </Show>
          <Dropdown.CopyItem
            icon={<LinkIcon class="size-4" />}
            onCopy={() => copyShareLink(captureCurrentView())}
          >
            <span class="flex-1 truncate">Copy link to current view</span>
          </Dropdown.CopyItem>
        </Dropdown.Group>
      </Dropdown.Content>
    </Dropdown>
  );
}
