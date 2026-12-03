import { ListSkeleton } from '@app/components/view-shell/ListSkeleton';
import { Button } from '@ui';
import { type JSX, onMount, Show } from 'solid-js';
import { EmailDateSelector } from './email-date-selector';
import { MobileReplyToolbar } from './mobile-reply-toolbar';

/** A saved draft that could not be read, in the look of the composer's draft sync banner. */
export function DraftLoadError(props: {
  onRetry: () => void;
  onMountRetry?: (retry: HTMLElement) => void;
}) {
  let retry!: HTMLButtonElement;
  onMount(() => props.onMountRetry?.(retry));
  return (
    <div role="alert" class="flex flex-wrap items-center gap-2 py-3 text-sm">
      <p class="min-w-0 flex-1">Unable to load this draft</p>
      <Button ref={retry} size="sm" variant="secondary" onClick={props.onRetry}>
        Retry
      </Button>
    </div>
  );
}

/** The loading skeleton, which can hold the keyboard while a retried draft loads. */
export function ReloadingDraft(props: {
  onMount?: (placeholder: HTMLElement) => void;
  children: JSX.Element;
}) {
  let placeholder!: HTMLDivElement;
  onMount(() => props.onMount?.(placeholder));
  return (
    <div ref={placeholder} class="outline-none">
      {props.children}
    </div>
  );
}

/** The header's schedule control, unavailable until the draft loads. */
export function PendingScheduleControl(props: { enabled: boolean }) {
  return (
    <Show when={props.enabled}>
      <EmailDateSelector
        mobile
        compact
        disabled
        state={{ type: 'editing', intent: { type: 'immediate' } }}
      />
    </Show>
  );
}

/**
 * A reply before its saved draft is ready. The full-screen phone composer
 * keeps its toolbar, so Back still leaves while the draft loads or fails to.
 */
export function PendingReply(props: {
  mobileCompose?: { onClose: () => void };
  scheduleEnabled: boolean;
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
            scheduleControl={
              <PendingScheduleControl enabled={props.scheduleEnabled} />
            }
          />
          <div class="px-4">{props.children}</div>
        </div>
      )}
    </Show>
  );
}

/**
 * Shimmer where a reply's recipients and text appear once its draft loads, at
 * the height the loaded reply takes, including the free plan's "Sent with
 * Macro" line under the text (`watermark`).
 */
export function ReplyDraftSkeleton(props: {
  mobile: boolean;
  watermark: boolean;
}) {
  return (
    <ListSkeleton.Root label="Loading draft">
      <Show
        when={props.mobile}
        fallback={
          <div class="flex flex-col gap-4 pb-[67px]">
            <div class="flex h-11 items-center">
              <ListSkeleton.Bar class="w-40" />
            </div>
            <div class="flex flex-col">
              <div class="flex h-10 items-center">
                <ListSkeleton.Bar class="w-2/3" />
              </div>
              <Show when={props.watermark}>
                <div class="h-11" />
              </Show>
            </div>
          </div>
        }
      >
        <div class="flex flex-col gap-6">
          <div class="flex flex-col px-1 pt-1">
            <div class="flex min-h-16 items-center border-b border-edge-muted/70">
              <ListSkeleton.Bar class="w-40" />
            </div>
            <div class="flex min-h-14 items-center border-b border-edge-muted/70">
              <ListSkeleton.Bar class="w-48" />
            </div>
            <div class="flex min-h-14 items-center border-b border-edge-muted/70">
              <ListSkeleton.Bar class="w-56" />
            </div>
          </div>
          <div class="flex h-6 items-center">
            <ListSkeleton.Bar class="w-2/3" />
          </div>
        </div>
      </Show>
    </ListSkeleton.Root>
  );
}
