import { t } from '@app/lib/i18n';
import { ItemPreview } from '@core/component/ItemPreview';
import { announcePresentationChanged } from '@core/pptx-engine/changes';
import PresentationIcon from '@icon/system/regular/presentation.svg';
import { Skeleton } from '@ui/components/Skeleton';
import { createSignal, type JSX, Show, Suspense } from 'solid-js';
import { BaseTool } from './BaseTool';
import {
  editPresentationSummary,
  readPresentationSummary,
} from './document-tool-summaries';
import { Tool } from './Tool';
import { createToolRenderer, type RenderContext } from './ToolRenderer';

function PresentationToolRow(props: {
  /** What the agent did, translated ("Read presentation"). */
  action: string;
  documentId: string;
  summary?: string;
  details?: string;
  renderContext: RenderContext['renderContext'];
}): JSX.Element {
  const [expanded, setExpanded] = createSignal(false);
  return (
    <BaseTool
      icon={PresentationIcon}
      type="call"
      renderContext={props.renderContext}
      response={
        <Show when={expanded() && props.details}>
          {(details) => (
            <pre class="max-h-80 overflow-auto whitespace-pre-wrap pb-1 font-mono text-ink text-xs">
              {details()}
            </pre>
          )}
        </Show>
      }
    >
      <div class="flex items-center gap-2">
        <div class="min-w-0 flex-1">
          {props.action} <span class="text-ink-placeholder">·</span>{' '}
          <Suspense
            fallback={<Skeleton.Chip label={t('documentLoading.preview')} />}
          >
            <ItemPreview
              class="inline-flex align-middle ring-0"
              id={props.documentId}
              type="document"
            />
          </Suspense>
        </div>
        <Show when={props.summary}>
          <Tool.ResultToggle
            expanded={expanded()}
            showToggle={!!props.details}
            onToggle={() => setExpanded((value) => !value)}
            status={<span>{props.summary}</span>}
          />
        </Show>
      </div>
    </BaseTool>
  );
}

export const readPresentationHandler = createToolRenderer({
  name: 'ReadPresentation',
  render: (ctx) => {
    const content = () => ctx.response?.data.content;
    const summary = () => {
      const text = content();
      return text === undefined ? undefined : readPresentationSummary(text);
    };
    return (
      <PresentationToolRow
        action={t('aiToolRows.readPresentation')}
        documentId={ctx.tool.data.documentId}
        summary={summary()}
        details={content()}
        renderContext={ctx.renderContext}
      />
    );
  },
});

export const editPresentationHandler = createToolRenderer({
  name: 'EditPresentation',
  // Open editors of the deck load the version the tool just saved.
  handleResponse: (ctx) => {
    announcePresentationChanged(ctx.tool.data.documentId);
  },
  render: (ctx) => {
    const copy = () => !!ctx.tool.data.saveAs;
    const changes = () => ctx.tool.data.operations?.length ?? 0;
    const summary = () =>
      ctx.response ? editPresentationSummary(copy(), changes()) : undefined;
    const action = () => {
      if (!copy()) return t('aiToolRows.editPresentation');
      return ctx.response
        ? t('aiToolRows.createdPresentation')
        : t('aiToolRows.createPresentation');
    };
    return (
      <PresentationToolRow
        action={action()}
        documentId={ctx.response?.data.documentId ?? ctx.tool.data.documentId}
        summary={summary()}
        details={ctx.response?.data.changedSlides || undefined}
        renderContext={ctx.renderContext}
      />
    );
  },
});
