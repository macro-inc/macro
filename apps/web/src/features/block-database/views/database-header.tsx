import { EntityAppearanceTrigger } from '@app/features/entity-appearance/entity-appearance';
import { HeaderActionGroup } from '@components/app/HeaderActionGroup';
import {
  SplitHeaderLeft,
  SplitHeaderRight,
} from '@components/app/split-layout/components/SplitHeader';
import {
  BlockItemSplitLabel,
  SplitPermissionsBadge,
} from '@components/app/split-layout/components/SplitLabel';
import { BlockLiveIndicators } from '@core/component/LiveIndicators';
import { ShareTrigger } from '@core/component/TopBar/ShareButton';
import { lazy } from '@core/util/lazy';
import SparkleIcon from '@icon/system/regular/sparkle.svg';
import { ButtonGroup } from '@ui';
import { Show, Suspense } from 'solid-js';
import { DatabaseTitle } from '../../database/components/database-title';
import { TableTabs } from '../component/TableTabs';
import { DatabasePageActions } from './database-page-actions';
import {
  type DatabaseHeaderProps,
  databaseEntity,
  useDatabaseHeaderTools,
} from './shared/database-header-parts';

// Forms load only when the flag is on, and only through this boundary.
const DatabaseFormsEntry = lazy(async () => ({
  default: (await import('@app/features/block-form/database-forms-entry'))
    .DatabaseFormsEntry,
}));

/**
 * The database block's header on desktop: the title with its "…" menu and
 * the table tabs, then who else is viewing, Share, the access badge and AI.
 */
export function DatabaseHeader(props: DatabaseHeaderProps) {
  const databaseId = props.databaseId;
  let editTitle: (() => void) | undefined;
  const { name, openShare, entityActions, rename } =
    useDatabaseHeaderTools(props);

  return (
    <>
      <SplitHeaderLeft>
        <BlockItemSplitLabel
          name={name}
          icon={
            <Show when={props.detail}>
              {(detail) => (
                <EntityAppearanceTrigger
                  entity={databaseEntity(detail())}
                  editable={props.canEdit}
                />
              )}
            </Show>
          }
          title={
            <Show when={props.detail}>
              <DatabaseTitle
                name={name()}
                canEdit={props.canEdit}
                onEditReady={(edit) => (editTitle = edit)}
                onRename={rename}
              />
            </Show>
          }
        />
        <Show when={props.detail}>
          {(detail) => (
            <>
              <DatabasePageActions
                detail={detail()}
                table={props.activeTable}
                entityActions={entityActions(detail())}
                onRename={() => editTitle?.()}
                onDelete={props.onDelete}
                onImported={props.onSelectTable}
              />
              <div class="ml-2 min-w-0 max-w-xl shrink">
                <TableTabs
                  databaseId={databaseId}
                  tables={detail().tables}
                  activeTableId={props.activeTable?.table.id}
                  canEdit={props.canEdit}
                  onSelect={props.onSelectTable}
                  menuItems={
                    props.activeTable
                      ? () => (
                          <Suspense>
                            <DatabaseFormsEntry
                              databaseId={databaseId}
                              tableId={props.activeTable?.table.id}
                              tableName={props.activeTable?.table.name}
                              canCreate={props.detail?.grant === 'owner'}
                              enabled
                            />
                          </Suspense>
                        )
                      : undefined
                  }
                />
              </div>
            </>
          )}
        </Show>
      </SplitHeaderLeft>
      <SplitHeaderRight>
        <BlockLiveIndicators />
        <div class="order-[1000] flex items-center gap-2">
          <ShareTrigger onClick={openShare} />
        </div>
      </SplitHeaderRight>
      <SplitHeaderRight>
        <SplitPermissionsBadge />
      </SplitHeaderRight>
      <Show when={props.detail}>
        <SplitHeaderRight>
          <HeaderActionGroup label="Database actions">
            <ButtonGroup.Button
              variant="ghost"
              size="sm"
              class="gap-1.5 touch:px-2 touch:text-xs"
              disabled={props.openingChat}
              aria-label="Database AI"
              aria-busy={props.openingChat}
              onClick={props.onOpenChat}
            >
              <SparkleIcon class="size-4" />
              <span>AI</span>
            </ButtonGroup.Button>
          </HeaderActionGroup>
        </SplitHeaderRight>
      </Show>
    </>
  );
}
