import { t } from '@app/lib/i18n';
import { ItemPreview } from '@core/component/ItemPreview';
import PenNibIcon from '@icon/system/regular/pen-nib.svg';
import { Skeleton } from '@ui/components/Skeleton';
import { createSignal, Show, Suspense } from 'solid-js';
import { BaseTool } from './BaseTool';
import { readDesignSummary } from './document-tool-summaries';
import { Tool } from './Tool';
import { createToolRenderer } from './ToolRenderer';

export const readDesignHandler = createToolRenderer({
  name: 'ReadDesign',
  render: (ctx) => {
    const [expanded, setExpanded] = createSignal(false);
    const content = () => ctx.response?.data.content;
    const summary = () => {
      const text = content();
      return text === undefined ? undefined : readDesignSummary(text);
    };
    return (
      <BaseTool
        icon={PenNibIcon}
        type="call"
        renderContext={ctx.renderContext}
        response={
          <Show when={expanded() && content()}>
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
            {t('aiToolRows.readDesign')}{' '}
            <span class="text-ink-placeholder">·</span>{' '}
            <Suspense
              fallback={<Skeleton.Chip label={t('documentLoading.preview')} />}
            >
              <ItemPreview
                class="inline-flex align-middle ring-0"
                id={ctx.tool.data.documentId}
                type="document"
              />
            </Suspense>
          </div>
          <Show when={summary()}>
            {(status) => (
              <Tool.ResultToggle
                expanded={expanded()}
                showToggle={!!content()}
                onToggle={() => setExpanded((value) => !value)}
                status={<span>{status()}</span>}
              />
            )}
          </Show>
        </div>
      </BaseTool>
    );
  },
});
