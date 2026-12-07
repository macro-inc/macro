import '@app/index.css';
import { useViewTabHotkeys } from '@app/components/view-shell/use-view-tab-hotkeys';
import { AnalyticsContextProvider } from '@app/lib/analytics/analytics-context';
import { PosthogProvider } from '@app/lib/analytics/posthog';
import { isLanguage, setInterfaceLanguage } from '@app/lib/i18n';
import { ToastRegion } from '@core/component/Toast/ToastRegion';
import { UserContextProvider } from '@core/context/user';
import {
  attachGlobalDOMScope,
  registerHotkey,
  useHotKeyRoot,
  useHotkeyDOMScope,
} from '@core/hotkey/hotkeys';
import { DocumentMentionNode } from '@macro-inc/lexical-core';
import { setDecorator } from '@macro-inc/lexical-core/decoratorRegistry';
import { authKeys } from '@queries/auth/keys';
import type { UserInfoData } from '@queries/auth/user-info';
import { calendarKeys } from '@queries/calendar/keys';
import { queryClient } from '@queries/client';
import { previewKeys } from '@queries/preview/keys';
import type { PreviewItem } from '@queries/preview/types';
import { MemoryRouter, Route } from '@solidjs/router';
import { QueryClientProvider } from '@tanstack/solid-query';
import { Button, Tabs } from '@ui';
import { createSignal, For } from 'solid-js';
import { render } from 'solid-js/web';
import { channelTheme } from '../../../theme';
import { StaticMarkdownContext } from '../../core/StaticMarkdown';
import { DocumentMention } from '../DocumentMention';
import { MENTIONED_EVENTS, UNREADABLE_EVENTS } from './event-mention-events';

setDecorator(DocumentMentionNode, DocumentMention);

const VIEWER = 'macro|viewer@example.com';

// `?language=de` shows the chips and cards in German under a browser in
// another language.
const language = new URLSearchParams(location.search).get('language');
if (isLanguage(language)) setInterfaceLanguage(language);

for (const { id, event } of MENTIONED_EVENTS) {
  queryClient.setQueryData(previewKeys.item(id).queryKey, {
    id,
    type: 'calendar_event',
    access: 'access',
    loading: false,
    rawName: event.title,
    name: event.title,
    updatedAt: event.updatedAt,
    event,
  } satisfies PreviewItem);
}
for (const { id, access } of UNREADABLE_EVENTS) {
  queryClient.setQueryData(previewKeys.item(id).queryKey, {
    id,
    type: 'calendar_event',
    access,
    loading: false,
  } satisfies PreviewItem);
}
queryClient.setQueryData(authKeys.userInfo.queryKey, {
  authenticated: true,
  id: VIEWER,
  email: 'viewer@example.com',
} as UserInfoData);
// One Google calendar the viewer can write to: Add to calendar is one button.
queryClient.setQueryData(calendarKeys.visibleCalendars(VIEWER).queryKey, [
  {
    id: 'calendar-1',
    provider: 'google',
    name: 'Viewer',
    color: '#609fe2',
    emailAddress: 'viewer@example.com',
    emailLinkId: 'link-1',
    isPrimary: true,
    isSubscription: false,
    isWritable: true,
    contributesToAvailability: true,
    defaultReminders: [],
    capabilities: {
      autoDecline: true,
      emailReminders: true,
      customRecurrence: true,
      removeConference: true,
      resetRsvp: true,
      guestPolicy: true,
      conferenceProvider: 'google_meet',
    },
  },
]);

const CHANNEL_TABS = [
  { value: 'messages', label: 'Messages' },
  { value: 'attachments', label: 'Attachments' },
  { value: 'participants', label: 'Participants' },
] as const;
type ChannelTab = (typeof CHANNEL_TABS)[number]['value'];

/**
 * The mentions in a stand-in channel, over the app's hotkey engine: its
 * header's tabs take Tab and the number keys on the channel itself
 * (`useViewTabHotkeys`), beside a Call button, and Escape in the message
 * list returns the keyboard to the list, as a channel's does.
 */
function Fixture() {
  useHotKeyRoot();
  attachGlobalDOMScope(document.body);
  const [attachSplit, splitScope] = useHotkeyDOMScope('channel-split');
  const [attachList, listScope] = useHotkeyDOMScope('messages');
  const [tabs, setTabs] = createSignal<HTMLElement>();
  const [tab, setTab] = createSignal<ChannelTab>('messages');
  useViewTabHotkeys<ChannelTab>({
    scopeId: splitScope,
    tabs,
    ids: () => CHANNEL_TABS.map((option) => option.value),
    activeId: tab,
    setActiveId: setTab,
    label: (id) =>
      CHANNEL_TABS.find((option) => option.value === id)?.label ?? id,
  });
  let list: HTMLElement | undefined;
  registerHotkey({
    hotkey: 'escape',
    scopeId: listScope,
    description: 'Return to list',
    keyDownHandler: () => {
      list?.focus();
      return true;
    },
  });
  return (
    <div ref={attachSplit} tabIndex={-1} class="text-ink bg-page">
      <header class="flex items-center gap-2 p-2">
        <Tabs
          ref={setTabs}
          aria-label="Channel view"
          options={[...CHANNEL_TABS]}
          value={tab()}
          onChange={setTab}
        />
        <span data-testid="channel-tab" class="sr-only">
          {tab()}
        </span>
        <Button variant="ghost" size="sm">
          Call
        </Button>
      </header>
      <main
        ref={(element) => {
          list = element;
          attachList(element);
        }}
        aria-label="Messages"
        tabIndex={-1}
        class="p-4 space-y-2"
      >
        <For each={MENTIONED_EVENTS}>
          {({ label, id, event }) => (
            <p>
              {label}:{' '}
              <DocumentMention
                key={id}
                theme={channelTheme}
                documentId={id}
                documentName={event.title}
                blockName="calendar"
                createdAt={Date.now() - 10 * 60 * 1000}
              />
            </p>
          )}
        </For>
        <For each={UNREADABLE_EVENTS}>
          {({ label, id, name }) => (
            <p>
              {label}:{' '}
              <DocumentMention
                key={id}
                theme={channelTheme}
                documentId={id}
                documentName={name}
                blockName="calendar"
                createdAt={Date.now() - 10 * 60 * 1000}
              />
            </p>
          )}
        </For>
        <ToastRegion />
      </main>
    </div>
  );
}

render(
  () => (
    <AnalyticsContextProvider>
      <PosthogProvider>
        <QueryClientProvider client={queryClient}>
          <UserContextProvider>
            <StaticMarkdownContext theme={channelTheme}>
              <MemoryRouter>
                <Route path="*" component={Fixture} />
              </MemoryRouter>
            </StaticMarkdownContext>
          </UserContextProvider>
        </QueryClientProvider>
      </PosthogProvider>
    </AnalyticsContextProvider>
  ),
  document.getElementById('root')!
);
