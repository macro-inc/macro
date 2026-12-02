import {
  BulkShare,
  type BulkShareHandle,
} from '@app/features/sharing/share-delivery/bulk-share';
import { ShareDialog } from '@core/component/TopBar/ShareDialog';
import { triggerFocusNewElement } from '@core/directive/focusInput';
import { isMobile } from '@core/mobile/isMobile';
import { isTouchDevice } from '@core/mobile/isTouchDevice';
import { createControlledOpenSignal } from '@core/util/createControlledOpenSignal';
import type { EntityData } from '@entity';
import { RENAME_FIELD_SELECTOR } from '@entity/utils/rename-field-focus';
import {
  ActionDialogShell,
  Dialog,
  type ManagedDialogProps,
  openDialog,
} from '@ui';
import { type Accessor, createSignal, type Owner, Show } from 'solid-js';
import { match } from 'ts-pattern';
import { BulkDeleteView, type PartialDeleteHandler } from './BulkDeleteView';
import {
  BulkMoveToProjectView,
  type MovedFolder,
} from './BulkMoveToProjectView';
import { BulkRenameEntitiesView } from './BulkRenameEntitiesView';

export type BulkEditView = 'rename' | 'moveToProject' | 'delete' | 'share';

const BulkEditEntityModalContent = (props: {
  isOpen: Accessor<boolean>;
  view: BulkEditView;
  entities: EntityData[];
  onFinish: () => void;
  onMoved?: (folder: MovedFolder) => void;
  onCancel: () => void;
  onError?: (error: unknown) => void;
  onPartialDelete?: PartialDeleteHandler;
  /** What else the deletion removes, under its description. */
  note?: string;
}) => {
  const handleMoved = (folder: MovedFolder) => {
    const { onMoved } = props;
    props.onFinish();
    onMoved?.(folder);
  };
  let share: BulkShareHandle | undefined;
  const onOpenChange = (open: boolean) => {
    if (!open) (share?.dismiss ?? props.onCancel)();
  };

  // The item chips come before the footer, and a chip's preview card opens on
  // focus, so Kobalte's default autofocus would open a preview and Enter would
  // open that item. Focus the dialog itself, then the Delete button so Enter
  // confirms; Escape still cancels. Phone sheets stay on the dialog, so a
  // screen reader starts there. Focus Delete after the opening keystroke
  // finishes, as Kobalte does: a menu item chosen with Enter opens this dialog
  // mid-keydown, and focusing Delete then would let that same keypress click it.
  let content: HTMLDivElement | undefined;
  let deleteButton: HTMLButtonElement | undefined;
  const focusDialogOnDelete = (event: Event) => {
    event.preventDefault();
    content?.focus();
    if (!isMobile()) setTimeout(() => deleteButton?.focus(), 0);
  };
  // Rename opens on its name field, as Rename does elsewhere, once the opening
  // keystroke finishes: a menu item chosen with Enter opens this dialog
  // mid-keydown, and a field focused then would take that Enter and save the
  // name unchanged. On touch the opening tap already hands the field the
  // keyboard (`triggerFocusNewElement`).
  const focusNameFieldOnRename = (event: Event) => {
    if (isTouchDevice()) return;
    event.preventDefault();
    content?.focus();
    setTimeout(
      () => content?.querySelector<HTMLElement>(RENAME_FIELD_SELECTOR)?.focus(),
      0
    );
  };
  const focusOnOpen = (event: Event) =>
    match(props.view)
      .with('delete', () => focusDialogOnDelete(event))
      .with('rename', () => focusNameFieldOnRename(event))
      .with('moveToProject', 'share', () => undefined)
      .exhaustive();

  return (
    <Show
      when={props.view === 'share'}
      fallback={
        <Dialog
          contentRef={(element) => (content = element)}
          onOpenAutoFocus={focusOnOpen}
          open={props.isOpen()}
          position={props.view === 'moveToProject' ? 'top' : 'center'}
          class={props.view === 'moveToProject' ? 'w-140' : 'w-110'}
          onOpenChange={onOpenChange}
        >
          <Show
            when={props.view === 'moveToProject'}
            fallback={
              <ActionDialogShell>
                <Show when={props.view === 'rename'}>
                  <BulkRenameEntitiesView
                    entities={props.entities}
                    onFinish={props.onFinish}
                    onCancel={props.onCancel}
                    onError={props.onError}
                  />
                </Show>
                <Show when={props.view === 'delete'}>
                  <BulkDeleteView
                    deleteButtonRef={(el) => {
                      deleteButton = el;
                    }}
                    note={props.note}
                    onPartialDelete={props.onPartialDelete}
                    entities={props.entities}
                    onFinish={props.onFinish}
                    onCancel={props.onCancel}
                    onError={props.onError}
                  />
                </Show>
              </ActionDialogShell>
            }
          >
            <BulkMoveToProjectView
              entities={props.entities}
              onMoved={handleMoved}
              onCancel={props.onCancel}
              onError={props.onError}
            />
          </Show>
        </Dialog>
      }
    >
      <ShareDialog open={props.isOpen()} onOpenChange={onOpenChange}>
        <BulkShare
          entities={props.entities}
          onFinish={props.onFinish}
          onCancel={props.onCancel}
          ref={(handle) => {
            share = handle;
          }}
        />
      </ShareDialog>
    </Show>
  );
};

type BulkEditSession = {
  view: BulkEditView;
  entities: EntityData[];
  onFinish?: () => void;
  onMoved?: (folder: MovedFolder) => void;
  onCancel?: () => void;
  onError?: (error: unknown) => void;
  onPartialDelete?: PartialDeleteHandler;
  /** What else the deletion removes, under its description. */
  note?: string;
};

const [globalSession, setGlobalSession] = createSignal<BulkEditSession>();
const [modalOpen, setModalOpen] = createControlledOpenSignal(false, {
  id: 'entity-edit',
});

export const openBulkEditModal = (session: BulkEditSession) => {
  if (session.view === 'rename')
    triggerFocusNewElement(RENAME_FIELD_SELECTOR, { touchOnly: true });
  setModalOpen(true);
  setGlobalSession(session);
};

export const GlobalBulkEditEntityModal = () => (
  <Show when={globalSession()} keyed>
    {(session) => {
      const close = (then?: () => void) => {
        if (globalSession() !== session) return;
        setModalOpen(false);
        setGlobalSession(undefined);
        then?.();
      };
      return (
        <BulkEditEntityModalContent
          isOpen={modalOpen}
          view={session.view}
          entities={session.entities}
          onFinish={() => close(session.onFinish)}
          onMoved={session.onMoved}
          onCancel={() => close(session.onCancel)}
          onError={session.onError}
          onPartialDelete={session.onPartialDelete}
          note={session.note}
        />
      );
    }}
  </Show>
);

type OwnedBulkEditProps = ManagedDialogProps & { session: BulkEditSession };

function OwnedBulkEditModal(props: OwnedBulkEditProps) {
  const close = (then?: () => void) => {
    props.onOpenChange(false);
    then?.();
  };
  return (
    <BulkEditEntityModalContent
      isOpen={() => props.open}
      view={props.session.view}
      entities={props.session.entities}
      onFinish={() => close(props.session.onFinish)}
      onMoved={props.session.onMoved}
      onCancel={() => close(props.session.onCancel)}
      onError={props.session.onError}
      onPartialDelete={props.session.onPartialDelete}
      note={props.session.note}
    />
  );
}

/**
 * The same dialog, opened under `owner`, for a caller that can sit in a
 * sheet: the global modal starts its own dismiss stack, so its Cancel,
 * Escape or Back would close the sheet beneath it too.
 */
export function openOwnedBulkEditModal(
  session: BulkEditSession,
  owner: Owner | null
) {
  if (session.view === 'rename')
    triggerFocusNewElement(RENAME_FIELD_SELECTOR, { touchOnly: true });
  return openDialog<OwnedBulkEditProps>(
    OwnedBulkEditModal,
    { session },
    { owner }
  );
}
