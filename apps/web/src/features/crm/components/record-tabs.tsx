import { t } from '@app/lib/i18n';
import { MobileDrawer } from '@components/app/mobile/MobileDrawer';
import { HeaderIsland } from '@components/app/split-layout/components/HeaderIsland';
import { getIconConfig } from '@core/component/EntityIcon';
import { isTouchDevice } from '@core/mobile/isTouchDevice';
import CaretDownIcon from '@icon/system/regular/caret-down.svg';
import CheckIcon from '@icon/system/regular/check.svg';
import SquaresFourIcon from '@icon/system/regular/squares-four.svg';
import UsersIcon from '@icon/system/regular/users.svg';
import { Button, Tabs } from '@ui';
import { type Component, createSignal, For, type JSX, Show } from 'solid-js';
import { Dynamic } from 'solid-js/web';
import type { CrmRecordSection } from '../core/record';

const SECTION_ICONS: Record<
  CrmRecordSection,
  Component<JSX.SvgSVGAttributes<SVGSVGElement>>
> = {
  overview: SquaresFourIcon,
  team: UsersIcon,
  emails: getIconConfig('email').icon,
  files: getIconConfig('files').icon,
  tasks: getIconConfig('task').icon,
  projects: getIconConfig('initiative').icon,
  calls: getIconConfig('call').icon,
};

const STEPS: Record<string, (index: number, count: number) => number> = {
  ArrowDown: (index, count) => (index + 1) % count,
  ArrowRight: (index, count) => (index + 1) % count,
  ArrowUp: (index, count) => (index - 1 + count) % count,
  ArrowLeft: (index, count) => (index - 1 + count) % count,
  Home: () => 0,
  End: (_index, count) => count - 1,
};

/**
 * Arrow keys move focus between the picker's sections, as in a radio group.
 * Choosing switches the section and closes the drawer, so moving doesn't
 * choose; Enter or Space does. The group is the drawer's only Tab stop, so
 * Tab stays on the focused section: the drawer's focus trap only catches Tab
 * on the chosen one, and Tab from a section the arrows reached would leave.
 */
function moveBetweenSections(
  event: KeyboardEvent & { currentTarget: HTMLElement }
) {
  if (event.key === 'Tab') {
    event.preventDefault();
    return;
  }
  const step = STEPS[event.key];
  if (!step || event.altKey || event.ctrlKey || event.metaKey) return;
  const radios = [
    ...event.currentTarget.querySelectorAll<HTMLElement>('[role="radio"]'),
  ];
  const index = radios.findIndex((radio) => radio === document.activeElement);
  if (index < 0) return;
  event.preventDefault();
  radios[step(index, radios.length)]?.focus();
}

/** Desktop section tabs and a touch header island with a section drawer. */
export function RecordTabs<S extends CrmRecordSection>(props: {
  sections: readonly S[];
  value: S;
  onChange: (section: S) => void;
  compact?: boolean;
  tabsRef?: (element: HTMLElement) => void;
}) {
  const [open, setOpen] = createSignal(false);
  const [trigger, setTrigger] = createSignal<HTMLButtonElement>();
  const label = (section: CrmRecordSection) => t(`tabs.record-${section}`);
  const icon = (section: CrmRecordSection) => SECTION_ICONS[section];

  // An archive or restore returns focus here when its opposite control is gone.
  return (
    <div class="contents" data-crm-record-sections="">
      <Show
        when={isTouchDevice()}
        fallback={
          <Tabs
            ref={props.tabsRef}
            aria-label={t('tabs.recordSections')}
            size="sm"
            class="shrink-0"
            options={props.sections.map((section) => ({
              value: section,
              label: label(section),
              icon: props.compact ? SECTION_ICONS[section] : undefined,
            }))}
            iconOnly={props.compact}
            value={props.value}
            onChange={props.onChange}
          />
        }
      >
        <HeaderIsland class="shrink px-1">
          <MobileDrawer
            side="bottom"
            open={open()}
            onOpenChange={setOpen}
            restoreFocus
            finalFocusEl={trigger()}
          >
            <MobileDrawer.Trigger
              as={Button}
              ref={setTrigger}
              variant="ghost"
              size="sm"
              class="min-w-0"
              aria-label={t('tabs.recordSection', {
                section: label(props.value),
              })}
            >
              <Dynamic component={icon(props.value)} class="size-5 shrink-0" />
              <Show when={!props.compact}>
                <span class="truncate">{label(props.value)}</span>
              </Show>
              <CaretDownIcon
                class="size-4 shrink-0 transition-transform"
                classList={{ 'rotate-180': open() }}
              />
            </MobileDrawer.Trigger>
            <MobileDrawer.Portal>
              <MobileDrawer.Overlay />
              <MobileDrawer.Content>
                <MobileDrawer.Handle />
                <MobileDrawer.Title class="px-6 pb-3 text-base font-semibold">
                  {t('tabs.recordSections')}
                </MobileDrawer.Title>
                <MobileDrawer.ScrollBody>
                  <MobileDrawer.Section
                    role="radiogroup"
                    aria-label={t('tabs.recordSections')}
                    class="flex flex-col"
                    onKeyDown={moveBetweenSections}
                  >
                    <For each={props.sections}>
                      {(section) => (
                        <MobileDrawer.Close
                          as={MobileDrawer.Item}
                          role="radio"
                          tabIndex={props.value === section ? 0 : -1}
                          aria-label={label(section)}
                          class={
                            props.value === section
                              ? 'text-ink'
                              : 'text-ink-extra-muted'
                          }
                          aria-checked={props.value === section}
                          onClick={() => props.onChange(section)}
                        >
                          <Dynamic
                            component={icon(section)}
                            class="size-5 shrink-0"
                          />
                          <span class="min-w-0 flex-1 break-words">
                            {label(section)}
                          </span>
                          <Show when={props.value === section}>
                            <CheckIcon class="size-4 shrink-0 text-ink" />
                          </Show>
                        </MobileDrawer.Close>
                      )}
                    </For>
                  </MobileDrawer.Section>
                </MobileDrawer.ScrollBody>
              </MobileDrawer.Content>
            </MobileDrawer.Portal>
          </MobileDrawer>
        </HeaderIsland>
      </Show>
    </div>
  );
}
