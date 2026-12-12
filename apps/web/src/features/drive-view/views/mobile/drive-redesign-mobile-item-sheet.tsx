import { t } from '@app/lib/i18n';
import {
  MobileDrawer,
  scrollToFocusedInput,
} from '@components/app/mobile/MobileDrawer';
import { triggerFocusNewElement } from '@core/directive/focusInput';
import { fireAndForget } from '@core/util/fireAndForget';
import {
  type EntityData,
  EntityRowIcon,
  formatRelativeTimestamp,
} from '@entity';
import ShareIcon from '@icon/share.svg';
import StarFillIcon from '@icon/system/fill/star-fill.svg';
import ArrowUpRightIcon from '@icon/system/regular/arrow-up-right.svg';
import CopyIcon from '@icon/system/regular/copy.svg';
import FolderIcon from '@icon/system/regular/folder.svg';
import LinkIcon from '@icon/system/regular/link.svg';
import PencilIcon from '@icon/system/regular/pencil-line.svg';
import StarIcon from '@icon/system/regular/star.svg';
import TrashIcon from '@icon/system/regular/trash-simple.svg';
import { createSolidMachine } from '@macro-inc/machine/solid';
import { Button } from '@ui';
import { createMemo, createSignal, Show, untrack } from 'solid-js';
import { match } from 'ts-pattern';
import { driveKindLabel } from '../../components/redesign/kind-label';
import { useDriveView } from '../../context/drive-context';
import { useDriveRedesign } from '../../context/drive-redesign-context';
import {
  currentSheetMode,
  type DriveItemSheetCommand,
  type DriveItemSheetEvent,
  type DriveItemSheetState,
  driveItemSheetDef,
  ITEM_SHEET_ACTIONS,
} from '../../core/drive-item-sheet';
import { driveItemKind, renameSelectionRange } from '../../core/drive-items';

type SheetState = DriveItemSheetState<EntityData>;
type SheetEvent = DriveItemSheetEvent<EntityData>;

const ITEM_SHEET_DEF = driveItemSheetDef<EntityData>();

/**
 * Bottom touch action sheet for a Drive file or folder: shows metadata,
 * supports extension-preserving inline rename inside the sheet, and exposes
 * Open, Move, Star, Share, Duplicate, Copy Link, and undoable Move to Trash.
 * Its modes live in `core/drive-item-sheet.ts`.
 */
export function DriveRedesignMobileItemSheet(props: {
  entity: EntityData | undefined;
  onClose: () => void;
}) {
  const { actions, sidebar } = useDriveView();
  const { host } = useDriveRedesign();

  // The draft changes on every key, so it stays out of the machine.
  const [draftName, setDraftName] = createSignal('');
  let renameInputRef: HTMLInputElement | undefined;

  // A new token each time the sheet opens or moves to another item, kept
  // while it shows that item (a refreshed copy of it included).
  const opening = createMemo<{ entityId: string } | undefined>((previous) => {
    const entityId = props.entity?.id;
    if (entityId === undefined) return undefined;
    return previous?.entityId === entityId ? previous : { entityId };
  });

  const machine = createSolidMachine<
    SheetState,
    SheetEvent,
    DriveItemSheetCommand
  >({
    initial: ITEM_SHEET_ACTIONS,
    def: ITEM_SHEET_DEF,
    scopes: {
      // Leaving `saving` drops the save's late answer; the save itself, and a
      // rejection's report, go on.
      saving: (state, dispatch) => {
        let dropped = false;
        const save = async () => {
          let saved = false;
          try {
            saved = await host.renameEntityInline(state.entity, state.name);
          } finally {
            if (!dropped)
              dispatch({
                t: 'save-settled',
                saved,
                opening: untrack(opening),
              });
          }
        };
        fireAndForget(save(), 'drive-mobile-rename');
        return () => {
          dropped = true;
        };
      },
    },
    execute: (command) => {
      match(command)
        .with({ t: 'close-sheet' }, () => props.onClose())
        .exhaustive();
    },
  });

  const mode = () => currentSheetMode(machine.state(), opening());
  const isSaving = () => mode().t === 'saving';

  const startRename = () => {
    const current = props.entity;
    const token = opening();
    if (!current || !token) return;
    // Register the focus watcher BEFORE mounting the rename input so Solid's
    // synchronous render effect doesn't beat the observer on iOS.
    triggerFocusNewElement('[data-drive-mobile-rename-input]', {
      touchOnly: false,
    });
    setDraftName(current.name);
    machine.dispatch({ t: 'start-rename', opening: token });
    requestAnimationFrame(() => {
      if (!renameInputRef) return;
      const range = renameSelectionRange(
        current.name,
        current.type === 'project'
      );
      try {
        renameInputRef.setSelectionRange(range.start, range.end);
      } catch {
        renameInputRef.select();
      }
    });
  };

  const cancelRename = () => machine.dispatch({ t: 'cancel' });

  const commitRename = () => {
    const current = props.entity;
    if (!current) return;
    machine.dispatch({
      t: 'submit',
      opening: opening(),
      entity: current,
      currentName: current.name,
      name: draftName().trim(),
    });
  };

  const parentFolderName = () => {
    const current = props.entity;
    if (!current || !('projectId' in current) || !current.projectId) {
      return t('drive.unfiledLocation');
    }
    return (
      sidebar.folders().find((f) => f.id === current.projectId)?.name ??
      t('drive.unfiledLocation')
    );
  };

  const updatedAt = () => {
    const current = props.entity;
    if (!current) return undefined;
    const raw =
      current.type === 'database' || current.type === 'form'
        ? current.createdAt
        : current.updatedAt;
    if (raw == null) return undefined;
    return typeof raw === 'number' ? new Date(raw) : raw;
  };

  return (
    <MobileDrawer
      side="bottom"
      open={Boolean(props.entity)}
      onOpenChange={(open) => {
        if (!open) props.onClose();
      }}
    >
      <MobileDrawer.Portal>
        <MobileDrawer.Overlay />
        <MobileDrawer.Content
          aria-label={props.entity?.name ?? t('drive.moreActions')}
          maxHeight={85}
        >
          <MobileDrawer.Handle />
          <Show when={props.entity}>
            {(entity) => {
              const kind = () => driveItemKind(entity());
              const starred = () => host.isStarred(entity());
              const canMutate = () => host.canMutateEntity(entity());
              const isFolder = () => entity().type === 'project';
              const initiativeId = () => {
                const current = entity();
                return current.type === 'project'
                  ? (current.initiativeId ?? undefined)
                  : undefined;
              };

              return (
                <>
                  {/* Sheet identity header */}
                  <div class="flex shrink-0 items-center gap-3 px-5 pb-3">
                    <span class="flex size-10 shrink-0 items-center justify-center rounded-xl bg-inset">
                      <EntityRowIcon entity={entity()} class="size-5" />
                    </span>
                    <div class="min-w-0 flex-1">
                      <div class="truncate text-base font-semibold text-ink">
                        {entity().name}
                      </div>
                      <div class="truncate text-xs text-ink-muted">
                        {driveKindLabel(kind())} · {parentFolderName()}
                        <Show when={updatedAt()}>
                          {(date) => ` · ${formatRelativeTimestamp(date())}`}
                        </Show>
                      </div>
                    </div>
                  </div>

                  <MobileDrawer.ScrollBody
                    class="gap-3 px-1"
                    onFocusIn={(event) => scrollToFocusedInput(event)}
                  >
                    <Show
                      when={mode().t !== 'actions'}
                      fallback={
                        <>
                          <MobileDrawer.Section>
                            <MobileDrawer.Item
                              onClick={(event) => {
                                const target = entity();
                                props.onClose();
                                actions.openEntity(target, event);
                              }}
                            >
                              <ArrowUpRightIcon
                                class="size-5 shrink-0 text-ink-muted"
                                aria-hidden="true"
                              />
                              <span>
                                {isFolder()
                                  ? t('drive.openFolder')
                                  : t('drive.openFullView')}
                              </span>
                            </MobileDrawer.Item>

                            <Show
                              when={
                                initiativeId() && host.openInProjects
                                  ? initiativeId()
                                  : undefined
                              }
                            >
                              {(initId) => (
                                <MobileDrawer.Item
                                  onClick={() => {
                                    props.onClose();
                                    host.openInProjects?.(initId());
                                  }}
                                >
                                  <ArrowUpRightIcon
                                    class="size-5 shrink-0 text-ink-muted"
                                    aria-hidden="true"
                                  />
                                  <span>{t('drive.openInProjects')}</span>
                                </MobileDrawer.Item>
                              )}
                            </Show>

                            <Show when={canMutate()}>
                              <MobileDrawer.Item onClick={startRename}>
                                <PencilIcon
                                  class="size-5 shrink-0 text-ink-muted"
                                  aria-hidden="true"
                                />
                                <span>{t('drive.rename')}</span>
                              </MobileDrawer.Item>
                              <MobileDrawer.Item
                                onClick={() => {
                                  const target = entity();
                                  props.onClose();
                                  host.openMoveDialog([target]);
                                }}
                              >
                                <FolderIcon
                                  class="size-5 shrink-0 text-ink-muted"
                                  aria-hidden="true"
                                />
                                <span>{t('drive.move')}</span>
                              </MobileDrawer.Item>
                            </Show>

                            <MobileDrawer.Item
                              onClick={() => {
                                const target = entity();
                                props.onClose();
                                fireAndForget(
                                  host.toggleStarEntities([target]),
                                  'drive-mobile-star'
                                );
                              }}
                            >
                              <Show
                                when={starred()}
                                fallback={
                                  <StarIcon
                                    class="size-5 shrink-0 text-ink-muted"
                                    aria-hidden="true"
                                  />
                                }
                              >
                                <StarFillIcon
                                  class="size-5 shrink-0 text-warning"
                                  aria-hidden="true"
                                />
                              </Show>
                              <span>
                                {starred()
                                  ? t('drive.unstar')
                                  : t('drive.star')}
                              </span>
                            </MobileDrawer.Item>

                            <MobileDrawer.Item
                              onClick={() => {
                                const target = entity();
                                props.onClose();
                                host.shareEntities([target]);
                              }}
                            >
                              <ShareIcon
                                class="size-5 shrink-0 text-ink-muted"
                                aria-hidden="true"
                              />
                              <span>{t('drive.share')}</span>
                            </MobileDrawer.Item>

                            <Show when={entity().type === 'document'}>
                              <MobileDrawer.Item
                                onClick={() => {
                                  const target = entity();
                                  props.onClose();
                                  fireAndForget(
                                    host.duplicateEntities([target]),
                                    'drive-mobile-duplicate'
                                  );
                                }}
                              >
                                <CopyIcon
                                  class="size-5 shrink-0 text-ink-muted"
                                  aria-hidden="true"
                                />
                                <span>{t('drive.duplicate')}</span>
                              </MobileDrawer.Item>
                            </Show>

                            <MobileDrawer.Item
                              onClick={() => {
                                const target = entity();
                                props.onClose();
                                fireAndForget(
                                  host.copyLink(target),
                                  'drive-mobile-copy-link'
                                );
                              }}
                            >
                              <LinkIcon
                                class="size-5 shrink-0 text-ink-muted"
                                aria-hidden="true"
                              />
                              <span>{t('drive.copyLink')}</span>
                            </MobileDrawer.Item>
                          </MobileDrawer.Section>

                          <Show when={canMutate()}>
                            <MobileDrawer.Section>
                              <MobileDrawer.Item
                                class="text-failure-ink"
                                onClick={() => {
                                  const target = entity();
                                  const initId = initiativeId();
                                  props.onClose();
                                  if (initId && host.deleteProject) {
                                    fireAndForget(
                                      host.deleteProject(initId, target.name),
                                      'drive-mobile-delete-project'
                                    );
                                    return;
                                  }
                                  fireAndForget(
                                    host.trashEntitiesWithUndo([target]),
                                    'drive-mobile-trash'
                                  );
                                }}
                              >
                                <TrashIcon
                                  class="size-5 shrink-0"
                                  aria-hidden="true"
                                />
                                <span>
                                  {initiativeId()
                                    ? t('drive.deleteProject')
                                    : t('drive.moveToTrash')}
                                </span>
                              </MobileDrawer.Item>
                            </MobileDrawer.Section>
                          </Show>
                        </>
                      }
                    >
                      <div class="flex flex-col gap-3 px-4 pb-2">
                        <label class="text-xs font-medium text-ink-muted">
                          {t('drive.rename')}
                        </label>
                        <input
                          ref={renameInputRef}
                          type="text"
                          data-rename-field
                          data-drive-mobile-rename-input
                          aria-label={t('drive.renameInputLabel', {
                            name: entity().name,
                          })}
                          value={draftName()}
                          disabled={isSaving()}
                          class="h-11 w-full rounded-xl border border-edge-focus bg-surface px-3 text-base text-ink outline-none ring-2 ring-accent/20"
                          onInput={(event) => {
                            if (!isSaving())
                              setDraftName(event.currentTarget.value);
                          }}
                          onKeyDown={(event) => {
                            if (event.key === 'Enter') {
                              event.preventDefault();
                              commitRename();
                            }
                          }}
                        />
                        <div class="flex items-center justify-end gap-2">
                          <Button
                            variant="ghost"
                            size="md"
                            disabled={isSaving()}
                            onClick={cancelRename}
                          >
                            {t('common.cancel')}
                          </Button>
                          <Button
                            variant="primary"
                            size="md"
                            disabled={isSaving() || !draftName().trim()}
                            onClick={commitRename}
                          >
                            {t('drive.save')}
                          </Button>
                        </div>
                      </div>
                    </Show>
                  </MobileDrawer.ScrollBody>
                </>
              );
            }}
          </Show>
        </MobileDrawer.Content>
      </MobileDrawer.Portal>
    </MobileDrawer>
  );
}
