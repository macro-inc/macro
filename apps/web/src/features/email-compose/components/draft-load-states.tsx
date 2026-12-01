import { ListSkeleton } from '@app/components/view-shell/ListSkeleton';
import { Button } from '@ui';
import { type JSX, Show } from 'solid-js';
import { MobileReplyToolbar } from './mobile-reply-toolbar';

/** A saved draft that could not be read, in the look of the composer's draft sync banner. */
export function DraftLoadError(props: { onRetry: () => void }) {
  return (
    <div role="alert" class="flex flex-wrap items-center gap-2 p-3 text-sm">
      <p class="min-w-0 flex-1">Unable to load this draft</p>
      <Button size="sm" variant="secondary" onClick={props.onRetry}>
        Retry
      </Button>
    </div>
  );
}

/**
 * A reply before its saved draft is ready. The full-screen phone composer
 * keeps its toolbar, so Back still leaves while the draft loads or fails to.
 */
export function PendingReply(props: {
  mobileCompose?: { onClose: () => void };
  children: JSX.Element;
}) {
  return (
    <Show when={props.mobileCompose} fallback={props.children}>
      {(mobileCompose) => (
        <div class="flex h-full flex-col">
          <MobileReplyToolbar
            onBack={mobileCompose().onClose}
            attachRef={() => {}}
            onSend={() => {}}
            sendLabel="Send"
            sendDisabled
            sending={false}
            editingDisabled
          />
          {props.children}
        </div>
      )}
    </Show>
  );
}

/** Shimmer where a reply's recipients and text appear once its draft loads. */
export function ReplyDraftSkeleton(props: { mobile: boolean }) {
  return (
    <ListSkeleton.Root label="Loading draft">
      <Show
        when={props.mobile}
        fallback={
          <div class="flex flex-col gap-4 pb-[62px]">
            <div class="flex h-11 items-center">
              <ListSkeleton.Bar class="w-40" />
            </div>
            <div class="flex h-8 items-center">
              <ListSkeleton.Bar class="w-2/3" />
            </div>
          </div>
        }
      >
        <div class="flex flex-col gap-6">
          <div class="flex flex-col px-5 pt-1">
            <div class="flex min-h-16 items-center border-b border-edge-muted/70">
              <ListSkeleton.Bar class="w-40" />
            </div>
            <div class="flex min-h-14 items-center border-b border-edge-muted/70">
              <ListSkeleton.Bar class="w-48" />
            </div>
          </div>
          <div class="px-4">
            <ListSkeleton.Bar class="w-2/3" />
          </div>
        </div>
      </Show>
    </ListSkeleton.Root>
  );
}
