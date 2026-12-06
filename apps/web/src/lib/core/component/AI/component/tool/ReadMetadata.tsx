import { t } from '@app/lib/i18n';
import { ItemPreview } from '@core/component/ItemPreview';
import Newspaper from '@icon/system/regular/newspaper.svg';
import { Skeleton } from '@ui/components/Skeleton';
import { Suspense } from 'solid-js';
import { BaseTool } from './BaseTool';
import { createToolRenderer } from './ToolRenderer';

const handler = createToolRenderer({
  name: 'ReadMetadata',
  render: (ctx) => (
    <BaseTool icon={Newspaper} renderContext={ctx.renderContext} type="call">
      <div class="min-w-0 flex-1">
        Read <span class="text-ink">metadata</span>{' '}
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
    </BaseTool>
  ),
});

export const readMetadataHandler = handler;
