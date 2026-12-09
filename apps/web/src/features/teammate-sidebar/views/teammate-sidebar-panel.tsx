import { ViewSidebar } from '@app/components/view-shell';
import { t } from '@app/lib/i18n';
import { usePreference } from '@app/lib/preferences/use-preference';
import { Resize } from '@core/component/Resize';
import SidebarIcon from '@icon/system/regular/sidebar-simple.svg';
import { CollapseTransition } from '@ui/components/CollapseTransition';
import { Show, Suspense } from 'solid-js';
import {
  type TeammateSubject,
  useTeammateSidebarOrThrow,
} from '../context/teammate-sidebar';
import { TEAMMATE_SIDEBAR_LAYOUT, teammateSidebarWidth } from '../core/layout';
import { PaneLoading } from './panes/pane-states';
import {
  subjectName,
  TeammateSidebarBody,
} from './shared/teammate-sidebar-body';

/**
 * The sidebar on desktop, built like the left sidebar: docked as a
 * resizable panel at the right of a wide pane, at the width last dragged
 * to, or, asked for in a narrow one, over the conversation without a
 * scrim.
 */
export function DesktopTeammateSidebar(props: {
  subject: TeammateSubject;
  /** The frame's `Resize.Zone` id, which the docked panel's id extends. */
  zoneId: string;
  docked: boolean;
  /** The frame's width, which caps the sidebar over a narrow pane. */
  paneWidth: number;
}) {
  const sidebar = useTeammateSidebarOrThrow();
  const [chosenWidth, setChosenWidth] = usePreference<number | undefined>(
    'macro:pref:teammate-sidebar:width',
    { default: undefined }
  );
  const width = () => teammateSidebarWidth(chosenWidth());
  const overlayWidth = () => Math.min(width(), props.paneWidth);
  let overlay: HTMLDivElement | undefined;

  return (
    <Show
      when={props.docked}
      fallback={
        <CollapseTransition
          open={sidebar.isOpen()}
          axis="width"
          container={() => overlay}
        >
          <div
            class="absolute inset-0 z-split-panel-chrome flex justify-end"
            onKeyDown={(event) => {
              if (event.key !== 'Escape' || event.defaultPrevented) return;
              event.preventDefault();
              event.stopPropagation();
              sidebar.setOpen(false);
            }}
          >
            {/* No scrim: the conversation stays as it is beside it. */}
            <button
              type="button"
              aria-label={t('teammateSidebar.hide')}
              class="absolute inset-0 cursor-default"
              onClick={() => sidebar.setOpen(false)}
            />
            <div
              ref={overlay}
              class="relative h-full max-w-full bg-panel shadow-menu"
              style={{ width: `${overlayWidth()}px` }}
            >
              {/* Keep text at its resting width while the frame reveals it. */}
              <div class="h-full" style={{ width: `${overlayWidth()}px` }}>
                <TeammateSidebarAside subject={props.subject} docked={false} />
              </div>
            </div>
          </div>
        </CollapseTransition>
      }
    >
      <Resize.Panel
        id={`${props.zoneId}-teammate`}
        index={1}
        minSize={TEAMMATE_SIDEBAR_LAYOUT.min}
        maxSize={TEAMMATE_SIDEBAR_LAYOUT.max}
        target={{ kind: 'px', px: width() }}
        collapsed={() => !sidebar.isOpen()}
        onSizeChangeEnd={setChosenWidth}
      >
        <TeammateSidebarAside subject={props.subject} docked />
      </Resize.Panel>
    </Show>
  );
}

function TeammateSidebarAside(props: {
  subject: TeammateSubject;
  docked: boolean;
}) {
  const sidebar = useTeammateSidebarOrThrow();

  return (
    <ViewSidebar.Root
      aria-label={t('teammateSidebar.label', {
        name: subjectName(props.subject),
      })}
      data-teammate-sidebar
      data-docked={props.docked ? '' : undefined}
      inert={!sidebar.isOpen()}
    >
      <ViewSidebar.Header
        collapseControl={
          <ViewSidebar.Control
            aria-label={t('teammateSidebar.hide')}
            tooltip={t('teammateSidebar.hide')}
            onClick={() => sidebar.setOpen(false)}
          >
            <SidebarIcon class="size-4 rotate-180" />
          </ViewSidebar.Control>
        }
      >
        <ViewSidebar.Title caret={false}>
          {t('teammateSidebar.panes')}
        </ViewSidebar.Title>
      </ViewSidebar.Header>
      <div class="flex min-h-0 flex-1 flex-col overflow-y-auto">
        <Suspense fallback={<PaneLoading />}>
          <TeammateSidebarBody subject={props.subject} />
        </Suspense>
      </div>
    </ViewSidebar.Root>
  );
}
