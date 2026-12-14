import { createCloseOnNavigation } from '@components/app/mobile/close-on-navigation';
import { MobileDrawer } from '@components/app/mobile/MobileDrawer';
import { registerOpenDialog } from '@core/component/HoverCard';
import { isMobile } from '@core/mobile/isMobile';
import { isTouchDevice } from '@core/mobile/isTouchDevice';
import { virtualKeyboardVisible } from '@core/mobile/virtualKeyboard';
import { Dialog as KobalteDialog } from '@kobalte/core/dialog';
import { mergeRefs } from '@solid-primitives/refs';
import type {
  Accessor,
  ComponentProps,
  JSX,
  Ref,
  Setter,
  ValidComponent,
} from 'solid-js';
import {
  children,
  createContext,
  createEffect,
  createSignal,
  onCleanup,
  Show,
  splitProps,
  useContext,
} from 'solid-js';
import { cn } from '../utils/classname';
import { Panel } from './Panel';

const DIALOG_HANDOFF_WINDOW_MS = 180;
const noop = () => {};

let openDialogCount = 0;
let lastAllDialogsClosedAt = Number.NEGATIVE_INFINITY;

const DialogDrawerContext = createContext<{
  setTitleId: Setter<Accessor<string | undefined> | undefined>;
  setDescriptionId: Setter<Accessor<string | undefined> | undefined>;
  setFooter: Setter<Accessor<JSX.Element> | undefined>;
}>();

export type DialogProps = {
  onEscapeKeyDown?: (event: KeyboardEvent) => void;
  onCloseAutoFocus?: (event: Event) => void;
  onOpenAutoFocus?: (event: Event) => void;
  onOpenChange?: (open: boolean) => void;
  contentRef?: Ref<HTMLDivElement> /* content element ref  */;
  position?: 'top' | 'center' /* Vertical position    */;
  /** Edge-to-edge takeover: fills the viewport with no gutter or centering. */
  fullscreen?: boolean /* Fill the viewport */;
  children: JSX.Element /* Content children */;
  class?: string /* classes for content */;
  /** Bound child flex regions and let the child, rather than the drawer body, own scrolling. */
  layout?: 'flex';
  /** The dialog's accessible name, when it has no `Dialog.Title`. */
  'aria-label'?: string;
  open: boolean /* if dialog is open */;
  visibleScrim?: boolean /* if the scrim is visible */;
  /** Desktop opening animation; mobile drawers own their transitions. */
  animate?: boolean;
  /**
   * A portaled child surface (such as a stacked `PickerSheet` on touch
   * tablets) that belongs to this dialog. While mounted, interactions inside it
   * do not dismiss the dialog and the dialog pauses its modal focus/aria lock.
   */
  additionalContentRef?: () => HTMLElement | undefined;
  /**
   * Phone sheet only: called with each press outside the sheet; prevent its
   * default to keep the sheet open, as while a menu opened from it is open.
   */
  onOutsidePointer?: (event: PointerEvent) => void;
  /**
   * Stay open when the app navigates (touch closes dialogs on navigation).
   * Only for a dialog whose dismissal records a choice the user didn't make.
   */
  keepOpenOnNavigation?: boolean;
};

/**
 * Responsive dialog with shared focus, labels and dismissal behavior.
 * @do Use Dialog.Title and Dialog.Description to name the surface.
 * @do Put fixed form actions in one Dialog.Footer inside the owning dialog.
 * @dont Make actions sticky inside the scrolling body or force phones fullscreen.
 */
export function Dialog(props: DialogProps) {
  return (
    <Show
      when={isMobile() && !props.fullscreen}
      fallback={
        <DialogDrawerContext.Provider value={undefined}>
          <DesktopDialog {...props} />
        </DialogDrawerContext.Provider>
      }
    >
      <DialogDrawer {...props} />
    </Show>
  );
}

function DialogDrawer(props: DialogProps) {
  let contentEl: HTMLDivElement | undefined;
  const [footer, setFooter] = createSignal<Accessor<JSX.Element>>();
  const footerContent = () => footer()?.();
  const [titleId, setTitleId] = createSignal<Accessor<string | undefined>>();
  const [descriptionId, setDescriptionId] =
    createSignal<Accessor<string | undefined>>();

  createEffect(() => {
    if (!props.open) return;
    onCleanup(registerOpenDialog({ getContent: () => contentEl }));
  });

  return (
    <DialogDrawerContext.Provider
      value={{ setTitleId, setDescriptionId, setFooter }}
    >
      <MobileDrawer
        labelId={titleId()?.()}
        descriptionId={descriptionId()?.()}
        side="bottom"
        open={props.open}
        onOpenChange={props.onOpenChange}
        onEscapeKeyDown={props.onEscapeKeyDown}
        onInitialFocus={props.onOpenAutoFocus}
        onFinalFocus={props.onCloseAutoFocus}
        onOutsidePointer={props.onOutsidePointer}
        restoreFocus
        noOutsidePointerEvents
        keepOpenOnNavigation={props.keepOpenOnNavigation}
      >
        <MobileDrawer.Portal>
          <MobileDrawer.Overlay
            // A sheet that keeps open for a menu leaves the tap to the menu,
            // which closes at the tap's click; Safari on iOS sends that click
            // only to an element that listens for clicks itself. The tap
            // highlight that listener brings would flash the whole screen.
            on:click={props.onOutsidePointer && noop}
            class={cn(
              props.onOutsidePointer &&
                '[-webkit-tap-highlight-color:transparent]',
              props.visibleScrim && 'bg-modal-overlay'
            )}
          />
          <MobileDrawer.Content
            ref={mergeRefs((el: HTMLDivElement) => {
              contentEl = el;
            }, props.contentRef)}
            aria-label={props['aria-label']}
            maxHeight={100}
            class={cn('mx-auto max-w-[calc(100vw-16px)]', props.class)}
          >
            <MobileDrawer.Handle aria-hidden="true" />
            <MobileDrawer.ScrollBody
              class={cn(
                props.layout === 'flex' && 'overflow-hidden',
                footerContent() && 'pb-0 rounded-b-none'
              )}
            >
              {/* Intrinsic surfaces keep natural height; flex surfaces bound their own scroll regions. */}
              <div
                class={cn(
                  '[&>[data-layer]>[data-surface]]:border-0! [&>[data-layer]>[data-surface]]:rounded-none [&>[data-layer]>[data-surface]]:bg-transparent',
                  props.layout === 'flex'
                    ? 'flex min-h-0 flex-auto flex-col overflow-hidden'
                    : 'shrink-0'
                )}
              >
                {props.children}
              </div>
            </MobileDrawer.ScrollBody>
            <Show when={footerContent()}>
              <MobileDrawer.KeyboardFooter
                class={
                  virtualKeyboardVisible()
                    ? 'pb-4'
                    : 'pb-[max(16px,var(--mobile-sheet-safe-padding))]'
                }
              >
                {footerContent()}
              </MobileDrawer.KeyboardFooter>
            </Show>
          </MobileDrawer.Content>
        </MobileDrawer.Portal>
      </MobileDrawer>
    </DialogDrawerContext.Provider>
  );
}

function DesktopDialog(props: DialogProps) {
  let contentEl: HTMLDivElement | undefined;
  const [animateOnOpen, setAnimateOnOpen] = createSignal(false);
  let countedOpen = false;

  createEffect(() => {
    if (!props.open) return;
    onCleanup(
      registerOpenDialog({
        getContent: () => contentEl,
        getAdditionalContent: props.additionalContentRef,
      })
    );
  });

  // Touch closes dialogs on navigation as it does sheets (phones' fullscreen
  // dialogs, tablets' cards); desktop keeps its dialogs.
  createCloseOnNavigation({
    open: () => isTouchDevice() && !props.keepOpenOnNavigation && props.open,
    close: () => props.onOpenChange?.(false),
  });

  createEffect(() => {
    if (props.open) {
      if (!countedOpen) {
        const isDialogHandoff =
          openDialogCount > 0 ||
          performance.now() - lastAllDialogsClosedAt < DIALOG_HANDOFF_WINDOW_MS;

        setAnimateOnOpen(!isDialogHandoff && Boolean(props.animate));
        openDialogCount += 1;
        countedOpen = true;
      }
      return;
    }

    if (countedOpen) {
      openDialogCount = Math.max(0, openDialogCount - 1);
      countedOpen = false;
      setAnimateOnOpen(false);

      if (openDialogCount === 0) {
        lastAllDialogsClosedAt = performance.now();
      }
    }
  });

  onCleanup(() => {
    if (!countedOpen) return;

    openDialogCount = Math.max(0, openDialogCount - 1);

    if (openDialogCount === 0) {
      lastAllDialogsClosedAt = performance.now();
    }
  });

  const hasNestedSurface = () => Boolean(props.additionalContentRef?.());
  const handleInteractOutside = (
    event: CustomEvent<{ originalEvent: Event }>
  ) => {
    const target = event.detail.originalEvent.target;
    if (
      target instanceof Node &&
      props.additionalContentRef?.()?.contains(target)
    ) {
      event.preventDefault();
    }
  };

  return (
    <KobalteDialog
      onOpenChange={props.onOpenChange}
      open={props.open}
      modal={!hasNestedSurface()}
    >
      <KobalteDialog.Portal>
        <KobalteDialog.Overlay
          class={cn(
            // Every floating dialog dims the page behind it with the shared
            // scrim; `visibleScrim` layers the heavier legacy coat on top for
            // destructive flows (its background-color wins over the scrim's).
            'fixed inset-0 z-modal scrim-glass',
            animateOnOpen() && 'dialog-overlay-open-animation',
            Boolean(props.visibleScrim) && 'bg-modal-overlay'
          )}
        />
        <div
          class={cn(
            'fixed top-0 bottom-(--virtual-keyboard-height,0) inset-x-0 z-modal flex',
            !props.fullscreen &&
              cn(
                'justify-center px-2',
                props.position === 'center'
                  ? 'items-center'
                  : 'items-start pt-[10vh]'
              )
          )}
        >
          <KobalteDialog.Content
            ref={mergeRefs((el: HTMLDivElement) => {
              contentEl = el;
            }, props.contentRef)}
            aria-label={props['aria-label']}
            class={cn(
              'portal-scope isolate',
              // A fullscreen dialog paints the whole screen but keeps its
              // content between the horizontal safe areas, like the app frame
              // (the iPhone Duo's clock and camera column is a right safe area).
              props.fullscreen
                ? 'size-full bg-page pl-(--safe-left) pr-(--safe-right)'
                : 'w-200 max-w-[calc(100vw-16px)] elevated-surface [&>[data-layer]>[data-surface]]:border-0! [&>[data-layer]>[data-surface]]:bg-transparent [&>[data-layer]>[data-surface]]:rounded-[24px]',
              props.layout === 'flex' &&
                'flex min-h-0 flex-col overflow-hidden',
              animateOnOpen() &&
                (props.fullscreen
                  ? 'dialog-fullscreen-open-animation'
                  : 'dialog-content-open-animation'),
              props.class
            )}
            onCloseAutoFocus={props.onCloseAutoFocus}
            onEscapeKeyDown={props.onEscapeKeyDown}
            onInteractOutside={handleInteractOutside}
            onOpenAutoFocus={props.onOpenAutoFocus}
          >
            {props.children}
          </KobalteDialog.Content>
        </div>
      </KobalteDialog.Portal>
    </KobalteDialog>
  );
}

export type DialogFooterProps = ComponentProps<typeof Panel.Footer>;

/**
 * Fixed desktop panel actions, moved outside the phone drawer's scroll body.
 * Solid ownership stays with the dialog; phone DOM paints on the drawer glass.
 * @do Use exactly one footer per dialog, inside the desktop Panel grid.
 * @do Give a submit button form={id} when its form is in the body.
 * @do On phones unset desktop dialog width and Panel max-height; let the drawer scroll with Panel.Body scroll={!isMobile()}.
 * @dont Depend on a Panel ancestor's CSS depth for phone footer materials.
 * @dont Move the footer outside its dialog's ownership tree.
 */
function DialogFooter(props: DialogFooterProps) {
  const drawer = useContext(DialogDrawerContext);
  const content = children(() => <Panel.Footer {...props} />);
  if (drawer) {
    const footer = () => content();
    drawer.setFooter(() => footer);
    onCleanup(() =>
      drawer.setFooter((current) => (current === footer ? undefined : current))
    );
    return null;
  }
  return content();
}

const DialogCloseButton: typeof KobalteDialog.CloseButton = (props) => {
  if (useContext(DialogDrawerContext)) return null;
  return <KobalteDialog.CloseButton {...props} />;
};

const DialogDescription: typeof KobalteDialog.Description = (props) => {
  const drawer = useContext(DialogDrawerContext);
  if (!drawer) return <KobalteDialog.Description {...props} />;
  const [, rest] = splitProps(props, ['id']);
  // Corvu registers IDs on its root, while Kobalte accepts them on each slot.
  drawer.setDescriptionId(() => () => props.id);
  onCleanup(() => drawer.setDescriptionId(undefined));
  return <MobileDrawer.Description<ValidComponent> {...rest} />;
};

const DialogTitle: typeof KobalteDialog.Title = (props) => {
  const drawer = useContext(DialogDrawerContext);
  if (!drawer) return <KobalteDialog.Title {...props} />;
  const [, rest] = splitProps(props, ['id']);
  drawer.setTitleId(() => () => props.id);
  onCleanup(() => drawer.setTitleId(undefined));
  return <MobileDrawer.Title<ValidComponent> {...rest} />;
};

Dialog.CloseButton = DialogCloseButton;
Dialog.Footer = DialogFooter;
Dialog.Description = DialogDescription;
Dialog.Title = DialogTitle;
