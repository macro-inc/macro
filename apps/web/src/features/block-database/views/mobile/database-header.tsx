import { ChatWithAgentIcon } from '@app/features/chat/ChatWithAgentButton';
import { openBulkEditModal } from '@app/features/entity/bulk-edit/BulkEditEntityModal';
import { t } from '@app/lib/i18n';
import type { BlockTool } from '@components/app/block-tool';
import { MobileBlockHeader } from '@components/app/mobile-header/mobile-block-header';
import { MobileHeader } from '@components/app/mobile-header/mobile-header';
import type { FileOperation } from '@components/app/split-layout/components/SplitFileMenu';
import { AccessBadge } from '@components/app/split-layout/components/SplitLabel';
import { getPermissions } from '@core/component/SharePermissions';
import { toast } from '@core/component/Toast/Toast';
import { getShareDrawerRecipientInput } from '@core/component/TopBar/ShareButton';
import IconShared from '@icon/share.svg';
import DuplicateIcon from '@icon/system/regular/copy.svg';
import DownloadIcon from '@icon/system/regular/download-simple.svg';
import FileCsvIcon from '@icon/system/regular/file-csv.svg';
import PencilIcon from '@icon/system/regular/pencil-line.svg';
import TableIcon from '@icon/system/regular/table.svg';
import TrashIcon from '@icon/system/regular/trash-simple.svg';
import UploadIcon from '@icon/system/regular/upload-simple.svg';
import WebhookIcon from '@phosphor/webhooks-logo.svg';
import type { DatabaseDetail } from '@service-storage/generated/schemas/databaseDetail';
import { Show } from 'solid-js';
import {
  type DatabaseHeaderProps,
  databaseEntity,
  useDatabaseHeaderTools,
} from '../shared/database-header-parts';
import { createDatabasePageActions } from '../shared/database-page-actions-parts';

/**
 * The database block's header on touch: the title with its menu, the access
 * badge, and Info. The title menu picks the table, as a channel's picks its
 * view, and holds everything the desktop header offers: Ask Macro, Share,
 * and the "…" menu's actions.
 */
export function MobileDatabaseHeader(props: DatabaseHeaderProps) {
  return (
    <Show
      when={props.detail}
      fallback={
        <MobileHeader trailing={<MobileHeader.Info />}>
          <MobileHeader.Title
            class="ph-no-capture"
            iconType="database"
            colorIcon
            label={t('entityActions.database')}
          />
        </MobileHeader>
      }
    >
      {(detail) => <LoadedHeader header={props} detail={detail()} />}
    </Show>
  );
}

function LoadedHeader(props: {
  header: DatabaseHeaderProps;
  detail: DatabaseDetail;
}) {
  const tools = useDatabaseHeaderTools(props.header);
  const actions = createDatabasePageActions({
    get detail() {
      return props.detail;
    },
    get table() {
      return props.header.activeTable;
    },
    onImported: (tableId) => props.header.onSelectTable(tableId),
    onDelete: () => props.header.onDelete(),
    returnFocus: () => undefined,
  });

  const askMacro: BlockTool = {
    label: () => t('entityActions.askMacro'),
    icon: ChatWithAgentIcon,
    action: () => props.header.onOpenChat(),
  };
  const share: BlockTool = {
    group: 'sharing',
    label: () => t('entityActions.share'),
    icon: IconShared,
    action: tools.openShare,
    focusTarget: getShareDrawerRecipientInput,
  };

  const ops = (): FileOperation[] => [
    ...(actions.editable()
      ? [
          {
            group: 'file' as const,
            label: t('entityActions.rename'),
            icon: PencilIcon,
            action: () =>
              openBulkEditModal({
                view: 'rename',
                entities: [databaseEntity(props.detail)],
                onFinish: () => toast.success(t('entityActions.toastRenamed')),
                onError: () =>
                  toast.failure(t('entityActions.toastRenameFailed')),
              }),
          },
        ]
      : []),
    {
      group: 'file',
      label: t('entityActions.duplicate'),
      icon: DuplicateIcon,
      action: () => tools.duplicate(props.detail),
    },
    { op: 'moveToProject' },
    ...(actions.editable()
      ? [
          {
            group: 'file' as const,
            label: t('entityActions.importCsv'),
            icon: UploadIcon,
            action: actions.chooseCsv,
          },
          ...(props.header.activeTable
            ? [
                {
                  group: 'file' as const,
                  label: t('entityActions.webhooks'),
                  icon: WebhookIcon,
                  action: actions.openWebhooks,
                },
              ]
            : []),
        ]
      : []),
    ...(props.header.activeTable
      ? [
          {
            group: 'file' as const,
            label: t('entityActions.download'),
            icon: DownloadIcon,
            children: [
              {
                label: t('entityActions.downloadCurrentTableAsCsv'),
                icon: FileCsvIcon,
                action: actions.exportCsv,
              },
            ],
          },
        ]
      : []),
    ...(actions.owner()
      ? [
          {
            group: 'delete' as const,
            label: t('entityActions.delete'),
            icon: TrashIcon,
            action: actions.requestDelete,
          },
        ]
      : []),
  ];

  return (
    <>
      <actions.FileInput />
      <MobileBlockHeader
        entityKind="database"
        itemType="database"
        permissions={getPermissions(props.detail.grant)}
        badge={
          <AccessBadge
            canEdit={actions.editable()}
            canComment={props.detail.grant === 'comment'}
            canView
          />
        }
        id={props.header.databaseId}
        name={tools.name()}
        iconType="database"
        entity={databaseEntity(props.detail)}
        menuTools={[askMacro, share]}
        ops={ops()}
        views={{
          title: t('entityActions.table'),
          options: props.detail.tables.map((table) => ({
            value: table.table.id,
            label: table.table.name,
            icon: TableIcon,
          })),
          value: props.header.activeTable?.table.id ?? '',
          onSelect: (tableId) => props.header.onSelectTable(tableId),
        }}
      />
      <actions.Dialogs />
    </>
  );
}
