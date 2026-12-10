import { BackgroundWorkIndicator } from '@core/component/BackgroundWork/BackgroundWorkIndicator';
import { UploadProgressIndicator } from '@core/component/UploadProgress/UploadProgressIndicator';
import { isMobile } from '@core/mobile/isMobile';
import { debouncedDependent } from '@core/util/debounce';
import { lazyNamed } from '@core/util/lazyNamed';
import { Toast } from '@kobalte/core/toast';
import { createElementSize } from '@solid-primitives/resize-observer';
import { cn } from '@ui/utils/classname';
import {
  createEffect,
  createSignal,
  ErrorBoundary,
  type JSX,
  onCleanup,
  Show,
  Suspense,
} from 'solid-js';
import { Portal } from 'solid-js/web';
import { createMobileToastSwipe } from './create-mobile-toast-swipe';
import {
  EMPTY_DESKTOP_PROMPT_REACH,
  setDesktopPromptReach,
} from './desktop-prompt-reach';
import { setMobilePromptReach } from './mobile-prompt-reach';
import { forgetClosedToasts } from './Toast';

const ImportJobsTray = lazyNamed(
  () => import('@app/features/import-jobs/import-jobs'),
  'ImportJobsTray'
);

/**
 * A column centered above the mobile dock, `lift` higher than its usual spot,
 * within the horizontal safe area so it stays clear of system control columns.
 */
function MobileToastStack(props: {
  ref?: (element: HTMLDivElement) => void;
  class: string;
  lift?: string;
  children: JSX.Element;
}) {
  return (
    <div
      ref={props.ref}
      class={cn(
        'fixed left-(--safe-left) right-(--safe-right) mx-auto max-w-lg px-(--mobile-chrome-gutter) pointer-events-none flex flex-col gap-5',
        props.class
      )}
      style={{
        bottom: `calc(var(--mobile-content-inset-bottom, 0px) + 12px + ${props.lift ?? '0px'})`,
      }}
    >
      {props.children}
    </div>
  );
}

export function ToastRegion() {
  onCleanup(forgetClosedToasts);
  const mobileSwipe = createMobileToastSwipe();
  const [mobileTransientStack, setMobileTransientStack] =
    createSignal<HTMLDivElement>();
  const mobileTransientSize = createElementSize(mobileTransientStack);
  const [mobilePromptStack, setMobilePromptStack] =
    createSignal<HTMLDivElement>();
  const mobilePromptSize = createElementSize(mobilePromptStack);
  const [desktopStack, setDesktopStack] = createSignal<HTMLDivElement>();
  const desktopStackSize = createElementSize(desktopStack);
  const [desktopReminderRegion, setDesktopReminderRegion] =
    createSignal<HTMLElement>();
  const desktopReminderSize = createElementSize(desktopReminderRegion);
  const [desktopPromptRegion, setDesktopPromptRegion] =
    createSignal<HTMLElement>();
  const desktopPromptSize = createElementSize(desktopPromptRegion);
  // The stacks resize on every frame of a card's entrance and exit, so the
  // reach is taken once they have stopped. It is the prompt stack's top above
  // the dock: 12px, lifted over the transient stack and 1.25rem (`lift`).
  const settledMobileStacks = debouncedDependent(
    () => ({
      prompt: mobilePromptSize.height ?? 0,
      transient: mobileTransientSize.height ?? 0,
    }),
    150
  );
  createEffect(() => {
    const { prompt, transient } = settledMobileStacks();
    if (prompt === 0) {
      setMobilePromptReach(0);
      return;
    }
    const rem = Number.parseFloat(
      getComputedStyle(document.documentElement).fontSize
    );
    setMobilePromptReach(12 + transient + 1.25 * rem + prompt);
  });
  onCleanup(() => setMobilePromptReach(0));

  // Mirror the mobile reach rule on desktop and tablets: publish the prompt
  // stack's settled viewport-edge footprint once animations finish, never per
  // frame, and keep it zero while only transient toasts or trays show.
  const settledDesktopStacks = debouncedDependent(
    () => ({
      prompt: desktopPromptSize.height ?? 0,
      promptWidth: desktopPromptSize.width ?? 0,
      reminder: desktopReminderSize.height ?? 0,
      reminderWidth: desktopReminderSize.width ?? 0,
      stackHeight: desktopStackSize.height ?? 0,
      stackWidth: desktopStackSize.width ?? 0,
    }),
    150
  );
  createEffect(() => {
    if (isMobile()) {
      setDesktopPromptReach(EMPTY_DESKTOP_PROMPT_REACH);
      return;
    }
    const {
      prompt,
      promptWidth,
      reminder,
      reminderWidth,
      stackHeight,
      stackWidth,
    } = settledDesktopStacks();
    if (prompt === 0 && reminder === 0) {
      setDesktopPromptReach(EMPTY_DESKTOP_PROMPT_REACH);
      return;
    }
    const stack = desktopStack();
    const rem =
      Number.parseFloat(getComputedStyle(document.documentElement).fontSize) ||
      16;
    const style = stack ? getComputedStyle(stack) : undefined;
    const bottomOffset = style ? Number.parseFloat(style.bottom) : Number.NaN;
    const rightOffset = style ? Number.parseFloat(style.right) : Number.NaN;
    const resolvedBottom = Number.isFinite(bottomOffset)
      ? bottomOffset
      : 1.25 * rem;
    const resolvedRight = Number.isFinite(rightOffset)
      ? rightOffset
      : 1.25 * rem;
    const effectiveHeight = Math.max(stackHeight, prompt + reminder);
    const effectiveWidth =
      stackWidth > 0 ? stackWidth : Math.max(promptWidth, reminderWidth);
    setDesktopPromptReach({
      bottom: Math.ceil(resolvedBottom + effectiveHeight),
      right: Math.ceil(resolvedRight + effectiveWidth),
    });
  });
  onCleanup(() => setDesktopPromptReach(EMPTY_DESKTOP_PROMPT_REACH));

  return (
    <Portal>
      {/*
        Desktop stack, bottom-right. Persistent prompts get their own region
        capped at one visible card. Ordinary notices form an expandable three-card stack. Background imports, upload progress, then background work, sit nearest the corner.
        Tablets get this stack too; it stays above their floating bottom
        chrome (a thread's reply and navigation bar), as the phone stack does.
      */}
      <div
        ref={setDesktopStack}
        class="fixed bottom-5 touch:bottom-[max(1.25rem,calc(var(--mobile-content-inset-bottom,0px)+12px))] right-5 m-0 w-[380px] max-w-[calc(100vw-32px)] list-none outline-none pointer-events-none z-toast-region flex flex-col items-stretch gap-4"
      >
        <Toast.Region
          ref={setDesktopReminderRegion}
          class="macro-toast-region"
          regionId="reminder-region"
          duration={Infinity}
          limit={1}
          pauseOnInteraction={false}
          swipeDirection="right"
        >
          <Toast.List class="macro-toast-list" />
        </Toast.Region>
        <Toast.Region
          ref={setDesktopPromptRegion}
          class="macro-toast-region"
          regionId="prompt-region"
          duration={Infinity}
          limit={1}
          pauseOnInteraction={false}
          swipeDirection="right"
        >
          <Toast.List class="macro-toast-list" />
        </Toast.Region>
        <Toast.Region
          class="macro-toast-region"
          regionId="toast-region"
          limit={3}
          duration={4500}
          pauseOnInteraction
          swipeDirection="right"
        >
          <Toast.List class="macro-toast-list" data-stack />
        </Toast.Region>
        <Show when={!isMobile()}>
          {/* A tray that fails to load leaves toasts and uploads alone. */}
          <ErrorBoundary fallback={null}>
            <Suspense fallback={null}>
              <ImportJobsTray />
            </Suspense>
          </ErrorBoundary>
          <UploadProgressIndicator />
          <BackgroundWorkIndicator align="end" />
        </Show>
      </div>

      {/*
        Mobile-only stacks: centered above the mobile dock. At most one
        transient toast is visible — Toast.tsx dismisses the previous one as
        soon as a new one is shown. Persistent prompts live in their own
        region above that slot, capped at one visible card with the rest
        queued until it is answered.

        They need separate stacks, each `fixed` and so its own stacking
        context: prompts go under the modal stack so they never cover a sheet
        or the picker on it, while transient toasts stay above sheets. The
        prompt stack measures the transient one to stay above that slot.
      */}
      <div
        class="contents"
        on:pointerdown={{
          capture: true,
          handleEvent: mobileSwipe.onPointerDown,
        }}
        on:pointermove={{
          capture: true,
          handleEvent: mobileSwipe.onPointerMove,
        }}
        on:pointerup={{ capture: true, handleEvent: mobileSwipe.clearSwipe }}
        on:pointercancel={{
          capture: true,
          handleEvent: mobileSwipe.clearSwipe,
        }}
      >
        <MobileToastStack
          ref={setMobilePromptStack}
          class="z-mobile-prompt-region"
          lift={`${mobileTransientSize.height ?? 0}px + 1.25rem`}
        >
          <Toast.Region
            class="macro-toast-region"
            regionId="mobile-reminder-region"
            duration={Infinity}
            limit={1}
            pauseOnInteraction={false}
            swipeDirection={mobileSwipe.direction()}
          >
            <Toast.List class="macro-toast-list" />
          </Toast.Region>
          <Toast.Region
            class="macro-toast-region"
            regionId="mobile-prompt-region"
            duration={Infinity}
            limit={1}
            pauseOnInteraction={false}
            swipeDirection={mobileSwipe.direction()}
          >
            <Toast.List class="macro-toast-list" />
          </Toast.Region>
        </MobileToastStack>
        <MobileToastStack ref={setMobileTransientStack} class="z-toast-region">
          <Toast.Region
            class="macro-toast-region"
            regionId="mobile-toast-region"
            limit={1}
            duration={4500}
            pauseOnInteraction
            swipeDirection={mobileSwipe.direction()}
          >
            <Toast.List class="macro-toast-list" />
          </Toast.Region>
          <Show when={isMobile()}>
            <div class="flex justify-center">
              <UploadProgressIndicator />
            </div>
            <BackgroundWorkIndicator align="center" />
          </Show>
        </MobileToastStack>
      </div>
    </Portal>
  );
}
