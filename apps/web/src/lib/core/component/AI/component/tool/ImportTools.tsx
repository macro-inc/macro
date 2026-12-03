import TrayArrowDown from '@icon/system/regular/tray-arrow-down.svg';
import { queryReadyGate } from '@queries/gate';
import { useWorkspaceImportReportQuery } from '@queries/import';
import { createSignal, Show } from 'solid-js';
import { match } from 'ts-pattern';
import { BaseTool } from './BaseTool';
import { Tool } from './Tool';
import {
  createToolRenderer,
  type RenderContext,
  type ToolRenderContext,
  useToolError,
} from './ToolRenderer';

/*
 * Renderers for the import-ledger tools the chat agent can call
 * (CreateImportEntity / ImportNotionPage / ImportFromNotion /
 * DeleteImportEntity / ListImportEntities).
 */

/** Human label for the item a call is about, from its source metadata. */
function itemLabel(metadata: { [k: string]: unknown }): string | undefined {
  for (const key of ['title', 'name', 'identifier']) {
    const value = metadata[key];
    if (typeof value === 'string' && value.length > 0) return value;
  }
  return undefined;
}

export const createImportEntityHandler = createToolRenderer({
  name: 'CreateImportEntity',
  render: (ctx) => (
    <BaseTool
      icon={TrayArrowDown}
      renderContext={ctx.renderContext}
      type="call"
    >
      <div class="min-w-0 flex-1 truncate">
        {ctx.tool.data.status === 'imported' ? 'Record import of' : 'Stage'}{' '}
        <span class="text-ink">
          {itemLabel(ctx.tool.data.metadata) ?? ctx.tool.data.foreignId}
        </span>
      </div>
    </BaseTool>
  ),
});

export const importNotionPageHandler = createToolRenderer({
  name: 'ImportNotionPage',
  render: (ctx) => {
    const [isExpanded, setIsExpanded] = createSignal(false);
    const hasResponse = () => ctx.response !== undefined;
    const status = () =>
      match(ctx.response?.data.outcome)
        .with('imported', () => 'Imported')
        .with(
          'already_imported',
          'already_imported_by_teammate',
          () => 'Already imported'
        )
        .with('previously_declined', () => 'Previously declined')
        .with('import_in_progress', () => 'Importing')
        .otherwise(() => undefined);

    return (
      <BaseTool
        icon={TrayArrowDown}
        renderContext={ctx.renderContext}
        type="call"
        response={
          hasResponse() && isExpanded() ? (
            <div class="rounded-md bg-panel px-3 py-2 text-xs text-ink-muted">
              {ctx.response?.data.message}
            </div>
          ) : undefined
        }
      >
        <div class="flex min-w-0 flex-1 items-center justify-between gap-3 overflow-hidden">
          <div class="min-w-0 flex-1 truncate">
            Import Notion page{' '}
            <span class="text-ink">{ctx.tool.data.pageUrl}</span>
          </div>
          <Tool.ResultToggle
            expanded={isExpanded()}
            onToggle={() => setIsExpanded((expanded) => !expanded)}
            showToggle={hasResponse()}
            status={status()}
          />
        </div>
      </BaseTool>
    );
  },
});

/** Progress while the short plan call waits; the persisted review takes over. */
function WorkspaceScanProgress(props: {
  source:
    | 'notion'
    | 'linear'
    | 'jira'
    | 'hubspot'
    | 'attio'
    | 'asana'
    | 'clickup'
    | 'fusion';
}) {
  const report = useWorkspaceImportReportQuery(() => props.source);
  return (
    <Show when={queryReadyGate(report) ? report.data.scanned : undefined}>
      {(scanned) => (
        <span class="shrink-0 text-ink-muted">
          {scanned().pages}{' '}
          {match(props.source)
            .with('notion', () => 'pages')
            .with('linear', 'jira', 'clickup', () => 'issues')
            .with('asana', () => 'tasks')
            .with('fusion', () => 'files')
            .with('hubspot', 'attio', () => 'records')
            .exhaustive()}
          <Show when={props.source !== 'hubspot' && props.source !== 'attio'}>
            , {scanned().dataSources}{' '}
            {match(props.source)
              .with('notion', () => 'databases')
              .with('fusion', () => 'folders')
              .with(
                'linear',
                'jira',
                'asana',
                'clickup',
                'hubspot',
                'attio',
                () => 'projects'
              )
              .exhaustive()}
          </Show>{' '}
          found
        </span>
      )}
    </Show>
  );
}

function WorkspaceImportTool(
  ctx: ToolRenderContext<
    | 'ImportFromNotion'
    | 'ImportFromLinear'
    | 'ImportFromJira'
    | 'ImportFromAsana'
    | 'ImportFromHubspot'
    | 'ImportFromAttio'
    | 'ImportFromClickup'
    | 'ImportFromFusion'
  > &
    RenderContext & {
      source:
        | 'notion'
        | 'linear'
        | 'jira'
        | 'hubspot'
        | 'attio'
        | 'asana'
        | 'clickup'
        | 'fusion';
    }
) {
  const [isExpanded, setIsExpanded] = createSignal(false);
  const hasResponse = () => ctx.response !== undefined;
  const error = () => useToolError();
  const source = () =>
    match(ctx.source)
      .with('notion', () => 'Notion')
      .with('linear', () => 'Linear')
      .with('jira', () => 'Jira')
      .with('asana', () => 'Asana')
      .with('hubspot', () => 'HubSpot')
      .with('attio', () => 'Attio')
      .with('clickup', () => 'ClickUp')
      .with('fusion', () => 'Autodesk Fusion')
      .exhaustive();
  const label = () =>
    match(ctx.tool.data.action)
      .with('plan', () => `Plan a ${source()} import`)
      .with('status', () => `Check the ${source()} import`)
      .with('cancel', () => `Stop the ${source()} import`)
      .exhaustive();
  return (
    <BaseTool
      icon={TrayArrowDown}
      renderContext={ctx.renderContext}
      type="call"
      response={
        hasResponse() && isExpanded() ? (
          <div class="rounded-md bg-panel px-3 py-2 text-xs text-ink-muted">
            {ctx.response?.data.message}
          </div>
        ) : undefined
      }
    >
      <div class="flex min-w-0 flex-1 items-center justify-between gap-3 overflow-hidden">
        <div class="min-w-0 flex-1 truncate">{label()}</div>
        <Show
          when={ctx.tool.data.action === 'plan' && !hasResponse() && !error()}
        >
          <WorkspaceScanProgress source={ctx.source} />
        </Show>
        <Tool.ResultToggle
          expanded={isExpanded()}
          onToggle={() => setIsExpanded((expanded) => !expanded)}
          showToggle={hasResponse()}
        />
      </div>
    </BaseTool>
  );
}

export const importFromNotionHandler = createToolRenderer({
  name: 'ImportFromNotion',
  render: (ctx) => <WorkspaceImportTool {...ctx} source="notion" />,
});
export const importFromLinearHandler = createToolRenderer({
  name: 'ImportFromLinear',
  render: (ctx) => <WorkspaceImportTool {...ctx} source="linear" />,
});
export const importFromJiraHandler = createToolRenderer({
  name: 'ImportFromJira',
  render: (ctx) => <WorkspaceImportTool {...ctx} source="jira" />,
});
export const importFromAsanaHandler = createToolRenderer({
  name: 'ImportFromAsana',
  render: (ctx) => <WorkspaceImportTool {...ctx} source="asana" />,
});
export const importFromClickupHandler = createToolRenderer({
  name: 'ImportFromClickup',
  render: (ctx) => <WorkspaceImportTool {...ctx} source="clickup" />,
});
export const importFromFusionHandler = createToolRenderer({
  name: 'ImportFromFusion',
  render: (ctx) => <WorkspaceImportTool {...ctx} source="fusion" />,
});
export const importFromHubspotHandler = createToolRenderer({
  name: 'ImportFromHubspot',
  render: (ctx) => <WorkspaceImportTool {...ctx} source="hubspot" />,
});
export const importFromAttioHandler = createToolRenderer({
  name: 'ImportFromAttio',
  render: (ctx) => <WorkspaceImportTool {...ctx} source="attio" />,
});

export const deleteImportEntityHandler = createToolRenderer({
  name: 'DeleteImportEntity',
  render: (ctx) => (
    <BaseTool
      icon={TrayArrowDown}
      renderContext={ctx.renderContext}
      type="call"
    >
      Decline an import candidate
    </BaseTool>
  ),
});

export const listImportEntitiesHandler = createToolRenderer({
  name: 'ListImportEntities',
  render: (ctx) => (
    <BaseTool
      icon={TrayArrowDown}
      renderContext={ctx.renderContext}
      type="call"
    >
      List import candidates
    </BaseTool>
  ),
});
