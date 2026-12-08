import ClipboardIcon from '@icon/system/regular/clipboard.svg';
import DownloadIcon from '@icon/system/regular/download-simple.svg';
import { Button, CopyButton } from '@ui';
import { Spinner } from '@ui/components/Spinner';
import type { createImageActions } from './createImageActions';

type ImageActionButtonsProps = {
  actions: ReturnType<typeof createImageActions>;
};

/** Copy + download buttons for a single image, driven by `createImageActions`. */
export function ImageActionButtons(props: ImageActionButtonsProps) {
  const disabled = () =>
    props.actions.isBusy() || props.actions.isPrefetching();

  return (
    <>
      <CopyButton
        aria-label="Copy image"
        tooltip="Copy image"
        variant="ghost"
        size="icon-md"
        onClick={() => props.actions.copyToClipboard()}
        disabled={disabled()}
        icon={
          props.actions.isCopying() ? (
            <Spinner
              decorative
              class="size-4 touch:size-6 shrink-0 pointer-events-none"
            />
          ) : (
            <ClipboardIcon class="size-4 touch:size-6 shrink-0 pointer-events-none" />
          )
        }
      />
      <Button
        aria-label="Download image"
        tooltip="Download image"
        variant="ghost"
        size="icon-md"
        onClick={() => props.actions.downloadImage()}
        disabled={disabled()}
      >
        {props.actions.isDownloading() ? (
          <Spinner
            decorative
            class="size-4 touch:size-6 shrink-0 pointer-events-none"
          />
        ) : (
          <DownloadIcon class="size-4 touch:size-6 shrink-0 pointer-events-none" />
        )}
      </Button>
    </>
  );
}
