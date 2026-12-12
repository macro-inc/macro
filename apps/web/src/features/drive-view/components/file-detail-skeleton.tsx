import { t } from '@app/lib/i18n';
import { isMarkdownWide } from '@block-md/wide-mode';
import type { BlockName } from '@core/block';
import {
  type FileDisplayKind,
  fileLoadingLabel,
} from '@core/component/file-display-copy';
import { Skeleton } from '@ui/components/Skeleton';
import { For, type JSX } from 'solid-js';
import { match } from 'ts-pattern';

const CODE_LINE_WIDTHS = [
  220, 140, 320, 280, 96, 360, 240, 180, 300, 120, 260, 200, 340, 160,
] as const;

function CodeLines() {
  return (
    <span class="flex size-full flex-col overflow-hidden py-3 font-mono">
      <For each={CODE_LINE_WIDTHS}>
        {(width) => (
          <span class="flex items-center gap-4 px-3">
            <Skeleton.Line size="xs" width={16} />
            <Skeleton.Line size="sm" width={width} />
          </span>
        )}
      </For>
    </span>
  );
}

function CenteredMedia(props: { aspect: '4/3' | '16/9' }) {
  return (
    <span class="flex size-full items-center justify-center p-6">
      <Skeleton.Box
        aspect={props.aspect}
        radius="md"
        class="w-full max-w-3xl"
      />
    </span>
  );
}

function CanvasSurface() {
  return (
    <span class="relative flex size-full justify-center p-4">
      <Skeleton.Box radius="full" class="h-10 w-72" />
    </span>
  );
}

function FileSummary() {
  return (
    <span class="flex size-full flex-col items-center justify-center gap-3 p-6">
      <Skeleton.Box radius="lg" class="size-12" />
      <Skeleton.Line size="sm" width={200} />
      <span class="flex gap-2">
        <Skeleton.Box radius="full" class="h-8 w-20" />
        <Skeleton.Box radius="full" class="h-8 w-24" />
      </span>
    </span>
  );
}

/** A file detail's body while its document loads, in the shape of its viewer. */
export function FileDetailSkeleton(props: {
  entityType: BlockName;
  kind: FileDisplayKind;
}): JSX.Element {
  const label = () => fileLoadingLabel(props.kind);
  return match(props.entityType)
    .with('md', () => (
      <Skeleton.DocPage label={label()} wide={isMarkdownWide()} />
    ))
    .with('pdf', () => <Skeleton.DocPage label={label()} variant="pdf" />)
    .otherwise((entityType) => (
      <Skeleton.Root label={label()} class="size-full overflow-hidden">
        {match(entityType)
          .with('code', () => <CodeLines />)
          .with('image', () => <CenteredMedia aspect="4/3" />)
          .with('video', () => <CenteredMedia aspect="16/9" />)
          .with('canvas', () => <CanvasSurface />)
          .otherwise(() => (
            <FileSummary />
          ))}
      </Skeleton.Root>
    ));
}

/** A Drive detail pane while its route's code loads, before its type is known. */
export function DriveDetailSkeleton(props: { class?: string }) {
  return (
    <Skeleton.DocPage label={t('drive.loadingFile')} class={props.class} />
  );
}
