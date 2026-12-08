import { CollapsibleSection, ViewSidebar } from '@app/components/view-shell';
import { t } from '@app/lib/i18n';
import PlusIcon from '@icon/system/regular/plus.svg';
import TableIcon from '@icon/system/regular/table.svg';
import { createSignal, For, Show } from 'solid-js';
import type { Pipeline } from '../core/pipeline';
import { CrmListSkeleton } from './list-state';

export function PipelineSidebar(props: {
  pipelines: Pipeline[];
  activeId?: string;
  loading: boolean;
  error: boolean;
  canCreate: boolean;
  onCreate(): void;
  onSelect(id: string): void;
  onRetry(): void;
}) {
  const [open, setOpen] = createSignal(true);
  return (
    <CollapsibleSection.Root
      sectionId="pipelines"
      sectionLabel={t('crm.pipelines')}
      open={open()}
      onOpenChange={setOpen}
    >
      <CollapsibleSection.Header>
        <CollapsibleSection.Trigger>
          <span>{t('crm.pipelines')}</span>
          <CollapsibleSection.Indicator />
        </CollapsibleSection.Trigger>
      </CollapsibleSection.Header>
      <CollapsibleSection.Content>
        <ViewSidebar.Nav aria-label={t('crm.pipelinesNavigation')}>
          <For each={props.pipelines}>
            {(pipeline) => (
              <ViewSidebar.Item
                active={props.activeId === pipeline.id}
                title={pipeline.name}
                onClick={() => props.onSelect(pipeline.id)}
              >
                <ViewSidebar.Icon>
                  <TableIcon class="size-4" />
                </ViewSidebar.Icon>
                <span class="min-w-0 flex-1 truncate">{pipeline.name}</span>
                <span class="text-xs text-ink-extra-muted">
                  {pipeline.sharing === 'team'
                    ? t('crm.pipelineTeam')
                    : t('crm.pipelinePrivate')}
                </span>
              </ViewSidebar.Item>
            )}
          </For>
          <Show when={props.loading}>
            <CrmListSkeleton
              label={t('crm.loadingPipelines')}
              count={2}
              panel
            />
          </Show>
          <Show when={props.error}>
            <ViewSidebar.Item onClick={props.onRetry}>
              {t('crm.pipelinesLoadFailed')}
            </ViewSidebar.Item>
          </Show>
          <ViewSidebar.Item
            disabled={!props.canCreate}
            onClick={props.onCreate}
          >
            <ViewSidebar.Icon>
              <PlusIcon class="size-4" />
            </ViewSidebar.Icon>
            <span>{t('crm.newPipeline')}</span>
          </ViewSidebar.Item>
        </ViewSidebar.Nav>
      </CollapsibleSection.Content>
    </CollapsibleSection.Root>
  );
}
