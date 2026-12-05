import { ItemPreview } from '@core/component/ItemPreview';
import { announcePresentationChanged } from '@core/pptx-engine/changes';
import { fireAndForget } from '@core/util/fireAndForget';
import PresentationIcon from '@icon/system/regular/presentation.svg';
import { usePresentationRenderQuery } from '@queries/presentation-renders/presentation-renders';
import { Button } from '@ui';
import {
  createMemo,
  createSignal,
  For,
  type JSX,
  onCleanup,
  Show,
  Suspense,
} from 'solid-js';
import { BaseTool } from './BaseTool';
import { type SlideImageRef, shownSlides } from './presentation-slides';
import { Tool } from './Tool';
import { createToolRenderer, type RenderContext } from './ToolRenderer';

/** Slide count from the first line of a ReadPresentation description. */
export function describedSlideCount(content: string): number | undefined {
  const match = /^Presentation: (\d+) slides?/.exec(content);
  return match ? Number(match[1]) : undefined;
}

function plural(count: number, noun: string) {
  return `${count} ${noun}${count === 1 ? '' : 's'}`;
}

/** One stored render, loaded with the viewer's access to the deck. */
function SlideImage(props: { documentId: string; image: SlideImageRef }) {
  const png = usePresentationRenderQuery(() => ({
    documentId: props.documentId,
    fileId: props.image.fileId,
  }));
  const src = createMemo(() => {
    // Reading data of a pending query would suspend the chat transcript.
    if (!png.isSuccess) return undefined;
    const bytes = png.data;
    if (!bytes) return undefined;
    // A copy backed by a plain ArrayBuffer, which Blob accepts.
    const url = URL.createObjectURL(
      new Blob([new Uint8Array(bytes)], { type: 'image/png' })
    );
    onCleanup(() => URL.revokeObjectURL(url));
    return url;
  });
  return (
    <Show
      when={src()}
      fallback={
        <Show when={png.isError}>
          <div class="flex items-center gap-2 text-ink-muted text-xs">
            <span>Couldn't load {shownSlides([props.image])}.</span>
            <Button
              type="button"
              variant="ghost"
              size="sm"
              class="px-1"
              onClick={() =>
                fireAndForget(png.refetch(), 'presentation-render')
              }
            >
              Retry
            </Button>
          </div>
        </Show>
      }
    >
      {(url) => (
        <img
          src={url()}
          width={props.image.width}
          height={props.image.height}
          alt={shownSlides([props.image])}
          class="h-auto max-h-96 w-auto max-w-full object-contain"
        />
      )}
    </Show>
  );
}

function SlideImages(props: {
  documentId: string;
  images: readonly SlideImageRef[];
}) {
  return (
    <div class="flex flex-col gap-2 pb-1">
      <For each={props.images}>
        {(image) => <SlideImage documentId={props.documentId} image={image} />}
      </For>
    </div>
  );
}

function PresentationToolRow(props: {
  verb: string;
  documentId: string;
  summary?: string;
  details?: string;
  images?: readonly SlideImageRef[];
  renderContext: RenderContext['renderContext'];
}): JSX.Element {
  const [expanded, setExpanded] = createSignal(false);
  const expandable = () => !!props.details || !!props.images?.length;
  return (
    <BaseTool
      icon={PresentationIcon}
      type="call"
      renderContext={props.renderContext}
      response={
        <>
          <Show
            when={expanded() && props.images?.length ? props.images : undefined}
          >
            {(images) => (
              <SlideImages documentId={props.documentId} images={images()} />
            )}
          </Show>
          <Show when={expanded() && props.details}>
            {(details) => (
              <pre class="max-h-80 overflow-auto whitespace-pre-wrap pb-1 font-mono text-ink text-xs">
                {details()}
              </pre>
            )}
          </Show>
        </>
      }
    >
      <div class="flex items-center gap-2">
        <div class="min-w-0 flex-1">
          {props.verb} <span class="text-ink">presentation</span>{' '}
          <span class="text-ink-placeholder">·</span>{' '}
          <Suspense>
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
            showToggle={expandable()}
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
      if (text === undefined) return undefined;
      const count = describedSlideCount(text);
      return count === undefined ? 'Read' : plural(count, 'slide');
    };
    return (
      <PresentationToolRow
        verb="Read"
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
    const summary = () => {
      if (!ctx.response) return undefined;
      if (copy() && changes() === 0) return 'Copied';
      return `${plural(changes(), 'change')} saved`;
    };
    return (
      <PresentationToolRow
        verb={copy() ? (ctx.response ? 'Created' : 'Create') : 'Edit'}
        documentId={ctx.response?.data.documentId ?? ctx.tool.data.documentId}
        summary={summary()}
        details={ctx.response?.data.changedSlides || undefined}
        images={ctx.response?.data.preview?.images}
        renderContext={ctx.renderContext}
      />
    );
  },
});

export const renderPresentationHandler = createToolRenderer({
  name: 'RenderPresentation',
  render: (ctx) => (
    <PresentationToolRow
      verb={ctx.response ? 'Looked at' : 'Look at'}
      documentId={ctx.tool.data.documentId}
      summary={ctx.response ? shownSlides(ctx.response.data.images) : undefined}
      images={ctx.response?.data.images}
      renderContext={ctx.renderContext}
    />
  ),
});

/** A lookup of operation schemas; the edit that follows is the visible row. */
export const describeEditOperationsHandler = createToolRenderer({
  name: 'DescribeEditOperations',
  render: () => null,
});
