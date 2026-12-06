// Tool rows for the Photoshop and Illustrator document readers.
import { t } from '@app/lib/i18n';
import { ItemPreview } from '@core/component/ItemPreview';
import PenNibIcon from '@icon/system/regular/pen-nib.svg';
import StackIcon from '@icon/system/regular/stack.svg';
import { Skeleton } from '@ui/components/Skeleton';
import {
  type Component,
  createSignal,
  type JSX,
  Show,
  Suspense,
} from 'solid-js';
import { BaseTool } from './BaseTool';
import {
  illustratorSummary,
  photoshopSummary,
} from './document-tool-summaries';
import { Tool } from './Tool';
import { createToolRenderer, type RenderContext } from './ToolRenderer';

function DesignDocumentToolRow(props: {
  icon: Component<JSX.SvgSVGAttributes<SVGSVGElement>>;
  /** What the agent did, translated ("Read Photoshop document"). */
  action: string;
  documentId: string;
  summary?: string;
  details?: string;
  renderContext: RenderContext['renderContext'];
}): JSX.Element {
  const [expanded, setExpanded] = createSignal(false);
  return (
    <BaseTool
      icon={props.icon}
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

export const readPhotoshopDocumentHandler = createToolRenderer({
  name: 'ReadPhotoshopDocument',
  render: (ctx) => {
    const content = () => ctx.response?.data.content;
    const summary = () => {
      const text = content();
      return text === undefined ? undefined : photoshopSummary(text);
    };
    return (
      <DesignDocumentToolRow
        icon={StackIcon}
        action={t('aiToolRows.readPhotoshopDocument')}
        documentId={ctx.tool.data.documentId}
        summary={summary()}
        details={content()}
        renderContext={ctx.renderContext}
      />
    );
  },
});

export const readIllustratorDocumentHandler = createToolRenderer({
  name: 'ReadIllustratorDocument',
  render: (ctx) => {
    const content = () => ctx.response?.data.content;
    const summary = () => {
      const text = content();
      return text === undefined ? undefined : illustratorSummary(text);
    };
    return (
      <DesignDocumentToolRow
        icon={PenNibIcon}
        action={t('aiToolRows.readIllustratorDocument')}
        documentId={ctx.tool.data.documentId}
        summary={summary()}
        details={content()}
        renderContext={ctx.renderContext}
      />
    );
  },
});
