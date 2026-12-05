import { ViewSidebar } from '@app/components/view-shell';
import { ListSkeleton } from '@app/components/view-shell/ListSkeleton';
import { InlineNameInput } from '@app/features/drive-view/components/redesign/inline-name-input';
import { t } from '@app/lib/i18n';
import CaretDownIcon from '@icon/system/regular/caret-down.svg';
import FolderIcon from '@icon/system/regular/folder.svg';
import FolderOpenIcon from '@icon/system/regular/folder-open.svg';
import FolderPlusIcon from '@icon/system/regular/folder-plus.svg';
import FolderSimpleUserIcon from '@icon/system/regular/folder-simple-user.svg';
import HardDrivesIcon from '@icon/system/regular/hard-drives.svg';
import { Key } from '@solid-primitives/keyed';
import { Badge, cn, Tooltip } from '@ui';
import { For, Match, Show, Switch } from 'solid-js';
import { match } from 'ts-pattern';
import {
  canTakeItems,
  type DestinationState,
  type FolderPicker,
  type FolderPickerView,
  type FolderSearchRow,
  type PickerFolder,
  ROOT_KEY,
} from '../folder-destinations';

/** A tree row's name; hovering it shows all of it when it's cut short. */
function FolderName(props: { id: string; name: string; dim: boolean }) {
  let name!: HTMLSpanElement;
  return (
    <Tooltip.Root measureTarget={() => name}>
      <Tooltip.Trigger
        as="span"
        ref={name}
        id={props.id}
        class={cn('min-w-0 flex-1 truncate', props.dim && 'text-ink-subtle')}
      >
        {props.name}
      </Tooltip.Trigger>
      <Tooltip.Portal>
        <Tooltip.Content>
          <span class="min-w-0 wrap-anywhere">{props.name}</span>
        </Tooltip.Content>
      </Tooltip.Portal>
    </Tooltip.Root>
  );
}

/**
 * A result's name and the folders above it. When either is cut short,
 * hovering shows the whole path, which tells same-named folders apart. The
 * chosen result wraps instead, so the keyboard and touch see it all too.
 */
function ResultName(props: {
  folder: PickerFolder;
  dim: boolean;
  active: boolean;
}) {
  let name!: HTMLSpanElement;
  let path: HTMLSpanElement | undefined;
  const truncated = () =>
    [name, path].find((part) => part && part.scrollWidth > part.clientWidth);
  return (
    <Tooltip.Root measureTarget={truncated}>
      <Tooltip.Trigger
        as="span"
        class="flex min-w-0 flex-1 items-center gap-2 mobile:flex-col mobile:items-start mobile:gap-0"
      >
        <span
          ref={name}
          class={cn(
            'min-w-0 max-w-full flex-1 mobile:flex-none',
            props.active ? 'wrap-anywhere' : 'truncate',
            props.dim && 'text-ink-subtle'
          )}
        >
          {props.folder.name}
        </span>
        <Show when={props.folder.path.length > 0}>
          <span
            ref={path}
            class={cn(
              'max-w-48 text-xs text-ink-subtle mobile:max-w-full',
              props.active ? 'wrap-anywhere' : 'truncate'
            )}
          >
            {props.folder.path.join(' / ')}
          </span>
        </Show>
      </Tooltip.Trigger>
      <Tooltip.Portal>
        <Tooltip.Content>
          <span class="min-w-0 wrap-anywhere">
            {[...props.folder.path, props.folder.name].join(' / ')}
          </span>
        </Tooltip.Content>
      </Tooltip.Portal>
    </Tooltip.Root>
  );
}

/** The DOM id of a folder's tree row, for `aria-activedescendant`. */
export const folderRowId = (base: string, key: string) =>
  `${base}-folder-${key}`;

/** The DOM id of a search result, for `aria-activedescendant`. */
export const searchRowId = (base: string, index: number) =>
  `${base}-result-${index}`;

/**
 * A mouse press on a row leaves the keyboard in the search field, so arrow
 * keys keep working after a click. A touch press lets the field blur, which
 * closes the on-screen keyboard.
 */
function keepSearchFocus(enabled: () => boolean) {
  let pointerType = 'mouse';
  return {
    onPointerDown: (event: PointerEvent) => {
      pointerType = event.pointerType;
    },
    onMouseDown: (event: MouseEvent) => {
      if (!enabled() || pointerType === 'touch') return;
      if (event.target instanceof HTMLInputElement) return;
      event.preventDefault();
    },
  };
}

const stateLabel = (state: DestinationState) =>
  match(state)
    .with('current', () => t('entityActions.movePickerCurrent'))
    .with('moving', () => t('entityActions.movePickerBeingMoved'))
    .with('inside-moving', () => t('entityActions.movePickerInsideMoving'))
    .with('available', () => undefined)
    .exhaustive();

/**
 * Why a row can't take the items. A row inside a moved folder is only dimmed
 * on screen; a badge on each would repeat the one on the moved folder.
 */
function StateBadge(props: { id: string; state: DestinationState }) {
  return (
    <Show when={stateLabel(props.state)}>
      {(label) => (
        <Show
          when={props.state !== 'inside-moving'}
          fallback={
            <span id={props.id} class="sr-only">
              {label()}
            </span>
          }
        >
          <Badge id={props.id} variant="outline" size="xs">
            {label()}
          </Badge>
        </Show>
      )}
    </Show>
  );
}

function FolderGlyph(props: {
  folder: PickerFolder;
  open: boolean;
  dim: boolean;
}) {
  return (
    <ViewSidebar.Icon class={cn(props.dim && 'opacity-50')}>
      <Switch fallback={<FolderIcon />}>
        <Match when={props.folder.key === ROOT_KEY}>
          <HardDrivesIcon />
        </Match>
        <Match when={props.folder.section === 'shared'}>
          <FolderSimpleUserIcon />
        </Match>
        <Match when={props.open}>
          <FolderOpenIcon />
        </Match>
      </Switch>
    </ViewSidebar.Icon>
  );
}

type FolderPickerTreeProps = {
  /** Prefix for row ids; the tree is `${id}-tree`. */
  id: string;
  picker: FolderPicker;
  view: FolderPickerView;
  loading: boolean;
  /** The row a new folder's name field opens under, while it is open. */
  createIn: string | undefined;
  onChoose: (key: string) => void;
  onToggle: (key: string) => void;
  onMove: (key: string) => void;
  onCommitCreate: (name: string) => Promise<void>;
  onCancelCreate: () => void;
};

function TreeRow(props: {
  folder: PickerFolder;
  level: number;
  tree: FolderPickerTreeProps;
}) {
  const id = () => folderRowId(props.tree.id, props.folder.key);
  const creatingHere = () => props.tree.createIn === props.folder.key;
  const childCount = () => props.folder.children.length;
  const expandable = () => childCount() > 0 || creatingHere();
  const open = () =>
    expandable() &&
    (creatingHere() || props.tree.view.expanded.includes(props.folder.key));
  const active = () => props.tree.view.active === props.folder.key;
  const available = () => props.folder.state === 'available';
  const dim = () =>
    props.folder.state === 'moving' || props.folder.state === 'inside-moving';

  return (
    <div
      role="treeitem"
      id={id()}
      aria-level={props.level}
      // A row that can't take the items can be reached, not selected.
      aria-selected={available() ? active() : undefined}
      aria-expanded={expandable() ? open() : undefined}
      // No aria-disabled: it would carry to every row nested inside, and
      // those may take the items. The description says why a row can't.
      aria-labelledby={`${id()}-name`}
      aria-describedby={
        stateLabel(props.folder.state) ? `${id()}-state` : undefined
      }
      data-state={props.folder.state}
      class="flex min-w-0 flex-col gap-(--sidebar-row-gap)"
    >
      <ViewSidebar.Item
        as="div"
        active={active() && available()}
        aria-current={false}
        data-folder-row=""
        class={cn('pr-1', active() && !available() && 'bg-hover text-ink')}
        onClick={() => props.tree.onChoose(props.folder.key)}
        onDblClick={() => props.tree.onMove(props.folder.key)}
      >
        <FolderGlyph folder={props.folder} open={open()} dim={dim()} />
        <FolderName id={`${id()}-name`} name={props.folder.name} dim={dim()} />
        <StateBadge id={`${id()}-state`} state={props.folder.state} />
        <Show when={childCount() > 0 && !open()}>
          <span
            aria-hidden="true"
            class="shrink-0 text-[11px] tabular-nums text-ink-subtle"
          >
            {childCount()}
          </span>
        </Show>
        {/* The row's disclosure for pointers; keyboards use → and ←. */}
        <Show
          when={expandable()}
          fallback={<span aria-hidden="true" class="size-6 shrink-0" />}
        >
          <ViewSidebar.Control
            tabIndex={-1}
            aria-hidden="true"
            onClick={(event) => {
              event.stopPropagation();
              props.tree.onToggle(props.folder.key);
            }}
            onDblClick={(event) => event.stopPropagation()}
          >
            <CaretDownIcon
              class={cn(
                'size-3 touch:size-4 transition-transform -rotate-90',
                open() && 'rotate-0'
              )}
            />
          </ViewSidebar.Control>
        </Show>
      </ViewSidebar.Item>
      <ViewSidebar.Branch
        open={open()}
        role="group"
        class="flex flex-col gap-(--sidebar-row-gap)"
      >
        <Show when={creatingHere()}>
          <div
            role="none"
            class="flex h-(--sidebar-row-height) min-w-0 items-center gap-(--sidebar-label-gap) px-(--sidebar-item-inset) touch:h-11"
          >
            <ViewSidebar.Icon class="text-accent">
              <FolderPlusIcon />
            </ViewSidebar.Icon>
            <InlineNameInput
              initialValue=""
              isFolder
              placeholder={t('drive.folderNamePlaceholder')}
              ariaLabel={t('drive.newFolderInputLabel')}
              // Tab then Cancel must not create it on the way out; a named
              // field waits for Enter or Escape.
              commitOnBlur={false}
              onCommit={props.tree.onCommitCreate}
              onCancel={props.tree.onCancelCreate}
            />
          </div>
        </Show>
        <Key each={props.folder.children} by="key">
          {(child) => (
            <TreeRow
              folder={child()}
              level={props.level + 1}
              tree={props.tree}
            />
          )}
        </Key>
      </ViewSidebar.Branch>
    </div>
  );
}

/**
 * Drive's folders as the sidebar shows them: My Drive with the folders the
 * user owns, then the folders shared with them. Rows are chosen through the
 * search field's `aria-activedescendant`; the keyboard stays there.
 */
export function FolderPickerTree(props: FolderPickerTreeProps) {
  const focus = keepSearchFocus(() => props.createIn === undefined);
  return (
    <div
      id={`${props.id}-tree`}
      role="tree"
      aria-label={t('entityActions.movePickerFolders')}
      class="flex max-h-80 min-w-0 flex-col gap-(--sidebar-row-gap) overflow-y-auto overflow-x-hidden p-2"
      onPointerDown={focus.onPointerDown}
      onMouseDown={focus.onMouseDown}
    >
      <TreeRow folder={props.picker.root} level={1} tree={props} />
      <Show when={props.loading}>
        <ListSkeleton.Root
          label={t('entityActions.movePickerLoading')}
          class="pl-(--sidebar-icon-slot)"
        >
          <For each={[0, 1, 2]}>
            {() => (
              <ListSkeleton.Row>
                <ListSkeleton.Bar class="size-4 rounded-sm" />
                <ListSkeleton.Bar class="w-32" />
              </ListSkeleton.Row>
            )}
          </For>
        </ListSkeleton.Root>
      </Show>
      <Show when={props.picker.shared.length > 0}>
        <div
          role="none"
          id={`${props.id}-shared`}
          class="flex h-(--sidebar-row-height) shrink-0 items-end px-(--sidebar-item-inset) pb-1 text-xs leading-5 font-medium text-ink-muted"
        >
          {t('drive.sharedFolders')}
        </div>
        <div
          role="group"
          aria-labelledby={`${props.id}-shared`}
          class="flex min-w-0 flex-col gap-(--sidebar-row-gap)"
        >
          <Key each={props.picker.shared} by="key">
            {(folder) => <TreeRow folder={folder()} level={1} tree={props} />}
          </Key>
        </div>
      </Show>
    </div>
  );
}

/**
 * The flat list typing switches to: matching folders with the path that
 * tells same-named ones apart, then a row that creates the typed name.
 */
export function FolderPickerResults(props: {
  /** Prefix for row ids; the list is `${id}-results`. */
  id: string;
  rows: readonly FolderSearchRow[];
  active: number;
  onChoose: (row: FolderSearchRow) => void;
  onMove: (row: FolderSearchRow) => void;
}) {
  const focus = keepSearchFocus(() => true);
  return (
    <div
      id={`${props.id}-results`}
      role="listbox"
      aria-label={t('entityActions.movePickerResults')}
      class="flex max-h-80 min-w-0 flex-col gap-(--sidebar-row-gap) overflow-y-auto overflow-x-hidden p-2"
      onPointerDown={focus.onPointerDown}
      onMouseDown={focus.onMouseDown}
    >
      <For each={props.rows}>
        {(row, index) => {
          const id = () => searchRowId(props.id, index());
          const active = () => props.active === index();
          const available = () => canTakeItems(row);
          return (
            <ViewSidebar.Item
              as="div"
              role="option"
              id={id()}
              aria-selected={available() ? active() : undefined}
              aria-disabled={!available() || undefined}
              active={active() && available()}
              aria-current={false}
              data-folder-row=""
              class={cn(
                'h-auto min-h-(--sidebar-row-height) py-1',
                active() && !available() && 'bg-hover text-ink'
              )}
              onClick={() => props.onChoose(row)}
              onDblClick={() => props.onMove(row)}
            >
              <Show
                when={row.kind === 'folder' ? row.folder : undefined}
                fallback={
                  <>
                    <ViewSidebar.Icon>
                      <FolderPlusIcon />
                    </ViewSidebar.Icon>
                    <span class="min-w-0 flex-1 truncate">
                      {t('entityActions.movePickerCreate', {
                        name: row.kind === 'create' ? row.name : '',
                      })}
                    </span>
                  </>
                }
              >
                {(folder) => {
                  const dim = () =>
                    folder().state === 'moving' ||
                    folder().state === 'inside-moving';
                  return (
                    <>
                      <FolderGlyph folder={folder()} open={false} dim={dim()} />
                      <ResultName
                        folder={folder()}
                        dim={dim()}
                        active={active()}
                      />
                      <StateBadge id={`${id()}-state`} state={folder().state} />
                    </>
                  );
                }}
              </Show>
            </ViewSidebar.Item>
          );
        }}
      </For>
    </div>
  );
}
