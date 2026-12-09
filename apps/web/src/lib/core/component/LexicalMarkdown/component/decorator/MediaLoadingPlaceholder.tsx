/**
 * Reserved card while a markdown image or video is still fetching.
 *
 * Artifact markdown (cloud-agent screenshots and recordings) arrives without
 * width/height, so the media node itself has no box. Without this placeholder
 * a run of files would collapse to nothing.
 */

import VideoIcon from '@icon/system/regular/file-video.svg';
import ImageIcon from '@icon/system/regular/image.svg';
import { Skeleton } from '@ui';
import { Show } from 'solid-js';

export function MediaLoadingPlaceholder(props: {
  kind: 'image' | 'video';
  /** File name from the image alt text, or the last path segment of a video. */
  label?: string;
}) {
  const caption = () => {
    const label = props.label?.trim();
    if (label) return label;
    return props.kind === 'video' ? 'Video' : 'Image';
  };

  return (
    <div
      data-media-loading={props.kind}
      class="relative aspect-video w-full max-w-[640px] overflow-hidden rounded-xl border border-edge"
    >
      <Skeleton.Root label={`Loading ${caption()}`} class="size-full">
        <Skeleton.Box radius="sm" class="size-full rounded-none" />
      </Skeleton.Root>
      <div class="absolute inset-x-0 bottom-0 flex items-center gap-1.5 bg-surface/80 px-3 py-2 text-xs text-ink-muted">
        <Show
          when={props.kind === 'video'}
          fallback={<ImageIcon class="size-3.5 shrink-0" />}
        >
          <VideoIcon class="size-3.5 shrink-0" />
        </Show>
        <span class="truncate">{caption()}</span>
      </div>
    </div>
  );
}

/** Last path segment when it looks like a file name, otherwise undefined. */
export function mediaFileNameFromUrl(url: string): string | undefined {
  try {
    const last = new URL(url, 'https://macro.invalid').pathname
      .split('/')
      .filter(Boolean)
      .at(-1);
    if (!last) return undefined;
    const decoded = decodeURIComponent(last);
    return decoded.includes('.') ? decoded : undefined;
  } catch {
    return undefined;
  }
}
