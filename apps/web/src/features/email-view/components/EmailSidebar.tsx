import { ViewSidebar } from '@app/components/view-shell';
import { SidebarCreateButton } from '@app/components/view-shell/SidebarCreateButton';
import { SidebarRoutineSuggestions } from '@app/features/routine-suggestions/routine-suggestions';
import { t } from '@app/lib/i18n';
import { useSplitLayout } from '@components/app/split-layout/layout';
import { isTouchDevice } from '@core/mobile/isTouchDevice';
import TrayIcon from '@icon/system/regular/tray.svg';
import { pressHandlers } from '@ui';
import { tourTarget } from '@ui/components/Tour';
import { For, Show } from 'solid-js';
import { Dynamic } from 'solid-js/web';
import { composeEmail } from '../compose-email';
import { EMAIL_TAB_LABELS, EMAIL_TABS, isEmailInboxTab } from '../constants';
import { useEmailView } from '../email-view-context';
import { EMAIL_TAB_ICONS } from '../tab-icons';
import { EMAIL_TOUR } from '../tour';
import type { EmailTab } from '../types';
import { useVisibleEmailTab } from '../use-visible-email-tab';
import { EmailLabelsSection } from '../views/email-labels-section';
import { EmailSavedViewsSection } from '../views/email-saved-views';
import { EmailInboxList } from './EmailInboxSelector';

const PRIMARY_TAB_IDS = [
  'favorites',
  'drafts',
  'sent',
  'scheduled',
  'reminders',
  'read-receipts',
] as const satisfies readonly EmailTab[];
const LIBRARY_TAB_IDS = [
  'all',
  'archived',
  'shared',
  'spam',
  'trash',
] as const satisfies readonly EmailTab[];

function Tab(props: { id: EmailTab; label?: string; onNavigate?: () => void }) {
  const { shownTab, setTab, savedViewActive } = useEmailView();

  return (
    <ViewSidebar.Item
      active={!savedViewActive() && shownTab() === props.id}
      {...pressHandlers(() => {
        setTab(props.id);
        props.onNavigate?.();
      })}
    >
      <ViewSidebar.Icon>
        <Dynamic component={EMAIL_TAB_ICONS[props.id]} class="size-4" />
      </ViewSidebar.Icon>
      <span class="truncate">{props.label ?? EMAIL_TAB_LABELS[props.id]}</span>
    </ViewSidebar.Item>
  );
}

export function EmailNavigation(props: { onNavigate?: () => void }) {
  const { shownTab, selectInbox, savedViewActive } = useEmailView();
  const inboxShown = () => {
    const tab = shownTab();
    return tab === 'inbox' || (tab !== 'search' && isEmailInboxTab(tab));
  };
  const isVisible = useVisibleEmailTab();
  return (
    <Show
      when={!isTouchDevice()}
      fallback={
        <ViewSidebar.Section
          id="mail-folders"
          label={t('viewMenus.mailFolders')}
          headerless
        >
          <ViewSidebar.Nav aria-label="Email tabs">
            <Show when={isVisible('focus')}>
              <Tab id="focus" onNavigate={props.onNavigate} />
            </Show>
            <div
              ref={tourTarget(EMAIL_TOUR.signalNoise)}
              class="flex flex-col gap-(--sidebar-row-gap)"
            >
              <For each={EMAIL_TABS.slice(0, 2)}>
                {(item) => <Tab id={item.id} onNavigate={props.onNavigate} />}
              </For>
            </div>
            <For
              each={EMAIL_TABS.slice(2).filter(
                (tab) =>
                  tab.id !== 'focus' &&
                  tab.id !== 'read-receipts' &&
                  isVisible(tab.id)
              )}
            >
              {(item) => (
                <>
                  <Tab id={item.id} onNavigate={props.onNavigate} />
                  <Show
                    when={item.id === 'reminders' && isVisible('read-receipts')}
                  >
                    <Tab id="read-receipts" onNavigate={props.onNavigate} />
                  </Show>
                </>
              )}
            </For>
          </ViewSidebar.Nav>
        </ViewSidebar.Section>
      }
    >
      <ViewSidebar.Section
        id="mail-folders"
        label={t('viewMenus.mailFolders')}
        headerless
      >
        <ViewSidebar.Nav aria-label="Email tabs">
          <ViewSidebar.Item
            ref={tourTarget(EMAIL_TOUR.inbox)}
            active={!savedViewActive() && inboxShown()}
            {...pressHandlers(() => {
              selectInbox();
              props.onNavigate?.();
            })}
          >
            <ViewSidebar.Icon>
              <TrayIcon class="size-4" />
            </ViewSidebar.Icon>
            <span class="truncate">{t('viewMenus.inbox')}</span>
          </ViewSidebar.Item>
          <For each={PRIMARY_TAB_IDS.filter(isVisible)}>
            {(id) => <Tab id={id} onNavigate={props.onNavigate} />}
          </For>
        </ViewSidebar.Nav>
      </ViewSidebar.Section>
      <ViewSidebar.Section
        id="library"
        label={t('viewMenus.library')}
        aria-label={t('viewMenus.library')}
      >
        <ViewSidebar.SectionHeader>
          <h2 class="flex h-(--sidebar-row-height) items-center px-(--sidebar-item-inset) text-xs font-medium text-ink-muted">
            {t('viewMenus.library')}
          </h2>
        </ViewSidebar.SectionHeader>
        <ViewSidebar.Nav
          aria-label="Email library"
          class="pt-(--sidebar-section-content-gap)"
        >
          <For each={LIBRARY_TAB_IDS}>
            {(id) => (
              <Tab
                id={id}
                label={id === 'all' ? 'All mail' : undefined}
                onNavigate={props.onNavigate}
              />
            )}
          </For>
        </ViewSidebar.Nav>
      </ViewSidebar.Section>
    </Show>
  );
}

export function EmailSidebar() {
  const { openWithSplit } = useSplitLayout();
  const { state } = useEmailView();

  return (
    <ViewSidebar.Root reorderId="email" aria-label="Email navigation">
      <ViewSidebar.Header>
        <div class="flex min-w-0 items-center gap-1">
          <ViewSidebar.CloseButton class="shrink-0" />
          <ViewSidebar.Title>Email</ViewSidebar.Title>
        </div>
      </ViewSidebar.Header>

      <Show when={!isTouchDevice()}>
        <ViewSidebar.Primary>
          <SidebarCreateButton
            label="New email"
            onCreate={() => composeEmail(openWithSplit, state.inboxIds)}
          />
        </ViewSidebar.Primary>
      </Show>

      <ViewSidebar.Content>
        <SidebarRoutineSuggestions surface="email" />
        <EmailInboxList />

        <Show when={isTouchDevice()}>
          <SidebarCreateButton
            label="New email"
            onCreate={() => composeEmail(openWithSplit, state.inboxIds)}
          />
        </Show>

        <EmailNavigation />

        {/* Under Library on desktop; at the end of the phone's sheet. */}
        <Show when={!isTouchDevice()}>
          <EmailLabelsSection />
        </Show>

        <EmailSavedViewsSection />

        <Show when={isTouchDevice()}>
          <EmailLabelsSection />
        </Show>
      </ViewSidebar.Content>
    </ViewSidebar.Root>
  );
}
