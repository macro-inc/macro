import { t } from '@app/lib/i18n';
import { ItemPreview } from '@core/component/ItemPreview';
import PenNibIcon from '@icon/system/regular/pen-nib.svg';
import { createSignal, Show, Suspense } from 'solid-js';
import { BaseTool } from './BaseTool';
import { Tool } from './Tool';
import { createToolRenderer } from './ToolRenderer';

/** Page count from the first line of a ReadDesign description. */
export function describedPageCount(content: string): number | undefined {
  const firstLine = content.split('\n', 1)[0] ?? '';
  const match = /^Design: .* \((\d+) pages?\)$/.exec(firstLine);
  return match ? Number(match[1]) : undefined;
}

/** ReadDesign's result: the page count, else that it read it. */
export function readDesignSummary(content: string): string {
  const count = describedPageCount(content);
  return count === undefined
    ? t('aiToolRows.read')
    : t('aiToolRows.pages', { count });
}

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
            <span class="text-ink">{t('aiToolRows.readDesign')}</span>{' '}
            <span class="text-ink-placeholder">·</span>{' '}
            <Suspense>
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
