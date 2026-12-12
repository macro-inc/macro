import { CalendarComposerEditor } from '@app/features/calendar/CalendarComposerEditor';
import { ComposerDropTarget } from '@app/features/calendar/components/composer/parts/ComposerDropTarget';
import { useCalendarComposerHost } from '@app/features/calendar/context/calendar-composer-host-context';
import { useCalendarSessionsFlag } from '@app/features/calendar/hooks/use-calendar-ui-flag';
import type { CalendarComposerSession } from '@app/features/calendar/primitives/create-calendar-composer-session';
import { createCalendarPanelPlacement } from '@app/features/calendar/primitives/create-calendar-panel-placement';
import {
  leaveSurfaceByTab,
  resolveComposerReturnFocus,
} from '@app/features/calendar/utils/composer-focus';
import {
  classifyOpenEventOutsidePress,
  handleOpenEventOutsidePress,
} from '@app/features/calendar/utils/open-event-outside-press';
import { usePlanSpan } from '@app/features/time-tracking/plan-time';
import { t } from '@app/lib/i18n';
import { startUiOperation } from '@app/observability/ui-operation';
import { ScopedPortal } from '@core/component/ScopedPortal';
import { fireAndForget } from '@core/util/fireAndForget';
import { onElementConnect } from '@core/util/onElementConnect';
import { Popover } from '@kobalte/core/popover';
import { Layer } from '@ui';
import {
  createEffect,
  createSignal,
  on,
  onCleanup,
  onMount,
  Show,
} from 'solid-js';
import './calendar-composer-surface.css';
import {
  CALENDAR_COMPOSER_DOCK_WIDTH,
  CALENDAR_COMPOSER_WIDTH,
} from '@app/features/calendar/primitives/create-calendar-composer-pinning';

type ComposerSession = NonNullable<CalendarComposerSession['state']['session']>;

/** One mounted editor switches virtual anchors when pinned; it never moves between parents. */
export function CalendarComposerSurface(props: { session: ComposerSession }) {
  const host = useCalendarComposerHost();
  if (!host)
    throw new Error('CalendarComposerSurface requires CalendarComposerHost');
  const session = props.session;
  const previewOwner = Symbol('composer-preview');
  const pinned = host.composerPinned;
  const [content, setContent] = createSignal<HTMLDivElement>();
  let lastPreviewAnchor: DOMRectReadOnly | undefined;
  const [positioner, setPositioner] = createSignal<HTMLElement>();
  const [readyToMove, setReadyToMove] = createSignal(false);
  const [anchorRevision, setAnchorRevision] = createSignal(0);
  createEffect(
    on(host.boundary, (boundary) => {
      if (!boundary) return;
      const observer = new MutationObserver(() =>
        setAnchorRevision((value) => value + 1)
      );
      observer.observe(boundary, {
        childList: true,
        subtree: true,
        attributes: true,
        attributeFilter: ['inert'],
      });
      onCleanup(() => observer.disconnect());
    })
  );
  const previewRange = () => {
    const preview = host.preview();
    return preview
      ? `${preview.start}/${preview.end}/${preview.allDay}`
      : undefined;
  };
  const { drag, docked, dockRect, anchorRect, maxWidth, maxHeight } =
    createCalendarPanelPlacement({
      kind: 'composer',
      boundary: host.boundary,
      dock: host.dock,
      surface: content,
      anchorVersion: () => [previewRange(), anchorRevision()],
      anchor: () => {
        if (!host.preview()) return session.request.anchorRect?.();
        const element = [
          ...(host
            .boundary()
            ?.querySelectorAll<HTMLElement>('.calendar-composer-preview') ??
            []),
        ].find((element) => !element.closest('[inert]'));
        if (element) lastPreviewAnchor = element.getBoundingClientRect();
        // Agenda has no grid chip: use pane placement, not a detached grid anchor.
        if (!host.boundary()?.querySelector('.fc')) {
          lastPreviewAnchor = undefined;
          return undefined;
        }
        return lastPreviewAnchor ?? session.request.anchorRect?.();
      },
      disabled: () => host.sessions.state.transitioning,
      pinned,
      canPin: host.canPinComposer,
      onPin: () => {
        if (host.canPinComposer()) host.sessions.setPinned(session.key, true);
      },
      onUnpin: () => host.sessions.setPinned(session.key, false),
      onStart: () => {
        host.setDrag(drag);
      },
      onFinish: () => {
        host.setDrag(undefined);
      },
    });
  createEffect(() => {
    const wrapper = positioner();
    if (wrapper)
      wrapper.dataset.composerMotion = String(
        readyToMove() && !docked() && !drag.state.active
      );
  });
  createEffect(
    on(
      previewRange,
      (range, previous) => {
        if (!range || !previous || range === previous) return;
        const operation = startUiOperation('calendar.composer.move', {
          attributes: {
            'calendar.composer.mode': session.request.event ? 'edit' : 'create',
            'calendar.event_id': session.request.event?.eventId ?? 'draft',
            'calendar.composer.all_day': host.preview()?.allDay ?? false,
          },
        });
        operation.mark('preview');
        const frame = requestAnimationFrame(() => {
          operation.mark('anchor');
          operation.afterPaint();
        });
        onCleanup(() => {
          cancelAnimationFrame(frame);
          if (!operation.ended) operation.cancel();
        });
      },
      { defer: true }
    )
  );
  onMount(() => {
    let motionFrame: number | undefined;
    const settledFrame = requestAnimationFrame(() => {
      motionFrame = requestAnimationFrame(() => setReadyToMove(true));
    });
    onCleanup(() => {
      cancelAnimationFrame(settledFrame);
      if (motionFrame !== undefined) cancelAnimationFrame(motionFrame);
    });
    // Let the creation menu finish its focus handoff before focusing the editor.
    const openingFrame = requestAnimationFrame(() => {
      const surface = content();
      const target =
        surface?.querySelector<HTMLElement>('textarea:not(:disabled)') ??
        surface;
      target?.focus({ preventScroll: true });
    });
    onCleanup(() => cancelAnimationFrame(openingFrame));
  });
  const close = () =>
    fireAndForget(host.sessions.close(session.key), 'calendar-composer-close');
  const planningEnabled = useCalendarSessionsFlag();
  const planSpan = usePlanSpan('calendar.popover');

  return (
    <Popover
      open
      placement="right-start"
      boundary={() => host.boundary() ?? 'clippingAncestors'}
      overflowPadding={docked() ? 0 : 16}
      gutter={docked() ? 0 : 8}
      flip={!docked() && !drag.state.position && 'left-start'}
      slide={!docked() && !drag.state.active}
      overlap={!docked() && !drag.state.active}
      getAnchorRect={anchorRect}
    >
      <ScopedPortal scope="global">
        <Show when={drag.state.active && drag.target()}>
          {(bounds) => (
            <ComposerDropTarget
              bounds={bounds()}
              active={drag.state.overTarget}
            />
          )}
        </Show>
        <Layer depth={3}>
          {/* Local menus must escape the card; the editor body owns scrolling. */}
          <Popover.Content
            data-calendar-composer-surface
            ref={(element) => {
              setContent(element);
              onElementConnect(element, () => {
                const wrapper = element.parentElement;
                if (wrapper) {
                  wrapper.setAttribute('data-calendar-composer-positioner', '');
                  setPositioner(wrapper);
                }
              });
            }}
            class="portal-scope menu-surface z-modal flex min-h-0 flex-col overflow-visible outline-none keyboard:focus-visible:ring-2 keyboard:focus-visible:ring-edge-muted"
            classList={{
              'rounded-3xl': !docked(),
              'rounded-none border-r border-edge shadow-none': docked(),
            }}
            style={{
              width: docked()
                ? `${dockRect()?.width ?? CALENDAR_COMPOSER_DOCK_WIDTH}px`
                : `${CALENDAR_COMPOSER_WIDTH}px`,
              height: docked() ? `${dockRect()?.height ?? 0}px` : undefined,
              'max-width': docked() ? undefined : `${maxWidth()}px`,
              'max-height': `${maxHeight()}px`,
            }}
            onOpenAutoFocus={(event) => event.preventDefault()}
            onKeyDown={(event) => {
              const surface = content();
              if (!surface) return;
              leaveSurfaceByTab(event, surface, () =>
                resolveComposerReturnFocus(
                  session.request.returnFocus,
                  host.boundary()
                )
              );
            }}
            onEscapeKeyDown={(event) => {
              event.preventDefault();
              close();
            }}
            onCloseAutoFocus={(event) => {
              const shouldRestoreFocus = !event.defaultPrevented;
              event.preventDefault();
              if (!shouldRestoreFocus) return;
              const target = resolveComposerReturnFocus(
                session.request.returnFocus,
                host.boundary()
              );
              target?.focus({ preventScroll: true });
            }}
            onInteractOutside={(event) => {
              if (pinned()) {
                event.preventDefault();
                return;
              }
              // Focus handoffs do not discard drafts; pointer presses and Escape own dismissal.
              if (event.detail.originalEvent.type === 'focusin') {
                event.preventDefault();
                return;
              }
              if (
                classifyOpenEventOutsidePress(event.detail.originalEvent) ===
                'close-without-creating'
              )
                handleOpenEventOutsidePress(event);
              close();
            }}
          >
            <Popover.Title class="sr-only">
              {session.request.event?.title || t('calendar.newEvent')}
            </Popover.Title>
            <CalendarComposerEditor
              {...session.request}
              calendarBoundary={host.boundary}
              onPreviewReady={(read) =>
                host.bindPreview(previewOwner, read, session.request.event)
              }
              pinned={pinned()}
              onTogglePin={
                host.canPinComposer()
                  ? () => {
                      drag.reset();
                      host.sessions.setPinned(session.key, !pinned());
                    }
                  : undefined
              }
              onHeaderPointerDown={drag.start}
              onDirtyChange={(dirty) =>
                host.sessions.setDirty(session.key, dirty)
              }
              onSaved={() => host.sessions.markSaved(session.key)}
              onClose={close}
              planTask={planningEnabled() ? planSpan : undefined}
            />
          </Popover.Content>
        </Layer>
      </ScopedPortal>
    </Popover>
  );
}
