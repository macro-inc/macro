import { EntityAppearanceMenu } from '@app/features/entity-appearance/appearance-menu';
import { readEntityAppearance } from '@app/features/entity-appearance/core/appearance';
import { useFeatureFlag } from '@app/lib/analytics/posthog';
import { t } from '@app/lib/i18n';
import { enableEntityAppearance } from '@core/constant/featureFlags';
import CaretRightIcon from '@icon/system/regular/caret-right.svg';
import DuplicateIcon from '@icon/system/regular/copy.svg';
import DotsThreeIcon from '@icon/system/regular/dots-three.svg';
import DownloadIcon from '@icon/system/regular/download-simple.svg';
import FolderIcon from '@icon/system/regular/folder.svg';
import LinkIcon from '@icon/system/regular/link.svg';
import PencilIcon from '@icon/system/regular/pencil-line.svg';
import StarIcon from '@icon/system/regular/star.svg';
import TrashIcon from '@icon/system/regular/trash-simple.svg';
import UploadIcon from '@icon/system/regular/upload-simple.svg';
import WebhookIcon from '@phosphor/webhooks-logo.svg';
import type { DatabaseDetail } from '@service-storage/generated/schemas/databaseDetail';
import type { TableDetail } from '@service-storage/generated/schemas/tableDetail';
import { Dropdown } from '@ui/components/Dropdown';
import type { ResultAsync } from 'neverthrow';
import { Show } from 'solid-js';
import type { DatabaseEntityFailure } from '../../database/core/write-failure';
import {
  createDatabasePageActions,
  type DatabaseEntityActions,
} from './shared/database-page-actions-parts';

/** The database's "…" menu in its desktop header. */
export function DatabasePageActions(props: {
  detail: DatabaseDetail;
  table?: TableDetail;
  entityActions?: DatabaseEntityActions;
  onImported: (tableId: string) => void;
  onRename: () => void;
  onDelete: () => ResultAsync<void, DatabaseEntityFailure>;
}) {
  const appearanceFlag = useFeatureFlag(enableEntityAppearance);
  let menuButton: HTMLButtonElement | undefined;
  let focusTitleAfterClose = false;
  const actions = createDatabasePageActions({
    get detail() {
      return props.detail;
    },
    get table() {
      return props.table;
    },
    onImported: (tableId) => props.onImported(tableId),
    onDelete: () => props.onDelete(),
    returnFocus: () => menuButton,
  });
  const editable = actions.editable;
  return (
    <>
      <actions.FileInput />
      <Dropdown>
        <Dropdown.Trigger
          aria-label="Database actions"
          tooltip="Database actions"
          ref={menuButton}
          variant="ghost"
          size="icon-sm"
        >
          <DotsThreeIcon class="size-5" />
        </Dropdown.Trigger>
        <Dropdown.Content
          class="w-56"
          onCloseAutoFocus={(event) => {
            if (focusTitleAfterClose) {
              event.preventDefault();
              focusTitleAfterClose = false;
              queueMicrotask(props.onRename);
            } else if (actions.confirmingDelete()) event.preventDefault();
          }}
        >
          <Show when={props.entityActions}>
            {(entityActions) => (
              <>
                <Dropdown.Group>
                  <Show when={editable() && appearanceFlag().enabled}>
                    <EntityAppearanceMenu
                      entity={{
                        type: 'database',
                        id: props.detail.database.id,
                        name: props.detail.database.name,
                        ownerId: props.detail.database.owner_id,
                        grant: props.detail.grant,
                        appearance: readEntityAppearance(
                          props.detail.database.appearance
                        ),
                        projectId:
                          props.detail.database.project_id ?? undefined,
                      }}
                    />
                  </Show>
                  <Dropdown.CopyItem
                    icon={<LinkIcon class="size-4" />}
                    onCopy={entityActions().onCopyLink}
                  >
                    Copy Link
                  </Dropdown.CopyItem>
                  <Dropdown.CopyItem onCopy={entityActions().onCopyId}>
                    Copy ID
                  </Dropdown.CopyItem>
                </Dropdown.Group>
                <Dropdown.Group>
                  <Dropdown.Item onSelect={entityActions().onToggleFavorite}>
                    <StarIcon class="size-4 shrink-0" />
                    {entityActions().favorited ? 'Unfavorite' : 'Favorite'}
                  </Dropdown.Item>
                  <Show when={entityActions().onMoveToFolder}>
                    {(moveToFolder) => (
                      <Dropdown.Item onSelect={moveToFolder()}>
                        <FolderIcon class="size-4 shrink-0" />
                        {t('entityActions.moveToFolder')}
                      </Dropdown.Item>
                    )}
                  </Show>
                </Dropdown.Group>
              </>
            )}
          </Show>
          <Show when={editable() || props.entityActions}>
            <Dropdown.Group>
              <Show when={editable()}>
                <Dropdown.Item onSelect={() => (focusTitleAfterClose = true)}>
                  <PencilIcon class="size-4 shrink-0" />
                  Rename
                </Dropdown.Item>
              </Show>
              <Show when={props.entityActions}>
                {(entityActions) => (
                  <Dropdown.Item
                    disabled={entityActions().duplicating}
                    onSelect={entityActions().onDuplicate}
                  >
                    <DuplicateIcon class="size-4 shrink-0" />
                    {t('entityActions.duplicate')}
                  </Dropdown.Item>
                )}
              </Show>
            </Dropdown.Group>
          </Show>
          <Dropdown.Group>
            <Show when={editable()}>
              <Dropdown.Item
                disabled={actions.reading()}
                onSelect={actions.chooseCsv}
              >
                <UploadIcon class="size-4 shrink-0" />
                Import CSV
              </Dropdown.Item>
              <Dropdown.Item
                disabled={!props.table}
                onSelect={actions.openWebhooks}
              >
                <WebhookIcon class="size-4 shrink-0" />
                Webhooks
              </Dropdown.Item>
            </Show>
            <Dropdown.Sub>
              <Dropdown.SubTrigger disabled={actions.exporting()}>
                <DownloadIcon class="size-4 shrink-0" />
                <span class="flex-1">Download</span>
                <CaretRightIcon class="size-3.5 shrink-0" />
              </Dropdown.SubTrigger>
              <Dropdown.SubContent class="w-56">
                <Dropdown.Item
                  disabled={!props.table || actions.exporting()}
                  onSelect={actions.exportCsv}
                >
                  <DownloadIcon class="size-4 shrink-0" />
                  Current table as CSV
                </Dropdown.Item>
              </Dropdown.SubContent>
            </Dropdown.Sub>
          </Dropdown.Group>
          <Show when={actions.owner()}>
            <Dropdown.Group>
              <Dropdown.Item
                class="text-failure-ink"
                onSelect={actions.requestDelete}
              >
                <TrashIcon class="size-4 shrink-0" />
                Delete
              </Dropdown.Item>
            </Dropdown.Group>
          </Show>
        </Dropdown.Content>
      </Dropdown>
      <actions.Dialogs />
    </>
  );
}
