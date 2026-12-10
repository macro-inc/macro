import { t } from '@app/lib/i18n';
import { ContextMenuContent, SubTrigger } from '@core/component/ContextMenu';
import { fireAndForget } from '@core/util/fireAndForget';
import type { EntityData } from '@entity/types/entity';
import TagIcon from '@icon/system/regular/tag-simple.svg';
import { ContextMenu } from '@kobalte/core/context-menu';
import { useCurrentTeamQuery } from '@queries/team/teams';
import {
  type ManagedDialogProps,
  openDialog,
} from '@ui/components/ImperativeDialog';
import { Skeleton } from '@ui/components/Skeleton';
import { createSignal, onCleanup, onMount, Show, Suspense } from 'solid-js';
import { tagEntityType } from './entityTagging';
import { TagEditorDialog, type TagEditorDialogMode } from './TagEditorDialog';
import { TagPickerList } from './TagPicker';
import { createTagPickerSession, type DocTags } from './tag-picker-session';
import { useDocTags } from './useDocTags';

/** Desktop tag picker embedded in an entity context menu. */
export function EntityTagSubmenu(props: {
  entity: EntityData;
  onActionComplete?: () => void;
}) {
  const [open, setOpen] = createSignal(false);
  const [saving, setSaving] = createSignal(false);
  let saveAndClose: (() => Promise<void>) | undefined;
  let trigger: HTMLDivElement | undefined;

  const handleOpenChange = (next: boolean) => {
    if (next) {
      setOpen(true);
    } else if (open() && saveAndClose) {
      fireAndForget(saveAndClose(), 'tag-picker');
    } else {
      setOpen(false);
    }
  };

  return (
    <ContextMenu.Sub open={open()} onOpenChange={handleOpenChange}>
      <SubTrigger
        text={t('entityActions.addTag')}
        icon={TagIcon}
        // Keep the open trigger focusable until the picker returns focus.
        disabled={(!open() && saving()) || !tagEntityType(props.entity)}
        ref={(element) => (trigger = element)}
      />
      <Show when={open() || saving()}>
        <ContextMenuContent
          submenu
          class="w-96 max-w-[min(24rem,calc(100vw-1.5rem))]"
          flush
        >
          {/* The picker's first reads (the item's tags, the current team)
              suspend. Caught here, they load inside the submenu; caught by
              the view the menu opened from, that view shows its skeleton
              and the menu loses its anchor. */}
          <Suspense
            fallback={
              <Skeleton.List
                label={t('documentLoading.tags')}
                count={3}
                class="p-1"
              />
            }
          >
            <EntityTagSubmenuOwner
              entity={props.entity}
              open={open}
              setSaving={setSaving}
              registerSave={(handler) => (saveAndClose = handler)}
              onClose={() => setOpen(false)}
              focusTrigger={() => trigger?.focus()}
              onActionComplete={props.onActionComplete}
            />
          </Suspense>
        </ContextMenuContent>
      </Show>
    </ContextMenu.Sub>
  );
}

function EntityTagSubmenuOwner(props: {
  entity: EntityData;
  open: () => boolean;
  setSaving: (saving: boolean) => void;
  registerSave: (handler: (() => Promise<void>) | undefined) => void;
  onClose: () => void;
  focusTrigger: () => void;
  onActionComplete?: () => void;
}) {
  const entityType = tagEntityType(props.entity);
  if (!entityType) return null;

  const docTags = useDocTags(props.entity.id, entityType);
  let content: HTMLDivElement | undefined;

  // A picker closes synchronously after starting its save, and the closed
  // submenu unmounts it while the write it started settles. Until then,
  // `saving` keeps Add tag from opening another picker over that write.
  const trackedDocTags: DocTags = {
    ...docTags,
    setTagSelection: async (selection) => {
      props.setSaving(true);
      try {
        await docTags.setTagSelection(selection);
      } finally {
        props.setSaving(false);
      }
    },
  };

  const session = createTagPickerSession({
    docTags: trackedDocTags,
    onClose: () => {
      const restoreFocus = content?.contains(document.activeElement);
      if (restoreFocus) props.focusTrigger();
      props.onClose();
    },
    onNavigate: props.onActionComplete,
    onOpenEditEditor: (mode) => {
      props.onClose();
      // Only a separate editor dialog needs the parent menu dismissed.
      props.onActionComplete?.();
      openDialog(ManagedTagEditorDialog, { mode });
    },
    confirmsWithDone: false,
    keyboardTarget: 'local',
  });
  onMount(() => props.registerSave(session.saveAndClose));
  onCleanup(() => {
    // The parent menu can disappear without closing its open submenu first.
    if (props.open()) fireAndForget(session.saveAndClose(), 'tag-picker');
    props.registerSave(undefined);
  });

  return (
    <Show when={props.open()}>
      <div
        ref={content}
        class="w-full"
        // Intercept Escape before Kobalte's document listener closes the root menu.
        on:keydown={(event) => {
          if (event.key !== 'Escape') return;
          session.handleKeyDown(event);
          event.stopPropagation();
        }}
        onKeyDown={(event) => {
          session.handleKeyDown(event);
          event.stopPropagation();
        }}
      >
        <TagPickerList session={session} />
      </div>
    </Show>
  );
}

function ManagedTagEditorDialog(
  props: ManagedDialogProps & {
    mode: TagEditorDialogMode;
  }
) {
  const currentTeamQuery = useCurrentTeamQuery();
  return (
    <TagEditorDialog
      open={props.open}
      mode={props.mode}
      teamAvailable={Boolean(currentTeamQuery.data?.team)}
      onClose={() => {
        props.onOpenChange(false);
      }}
    />
  );
}
