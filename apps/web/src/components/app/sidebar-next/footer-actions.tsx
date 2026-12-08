import { useAnalytics } from '@app/lib/analytics/analytics-context';
import { t } from '@app/lib/i18n';
import { globalSplitManager } from '@app/signal/splitLayout';
import { SidebarOpenInSplitMenu } from '@components/app/app-sidebar/sidebar';
import { UserIcon } from '@core/component/UserIcon';
import { useSettingsState } from '@core/constant/SettingsState';
import { useSettingsTabAvailable } from '@core/constant/settingsTabsConfig';
import { useEmail, useUserId } from '@core/context/user';
import { TOKENS } from '@core/hotkey/tokens';
import { isTouchDevice } from '@core/mobile/isTouchDevice';
import { isDesktopPlatform } from '@core/util/platform';
import GearFillIcon from '@icon/system/fill/gear-fill.svg';
import DownloadIcon from '@icon/system/regular/download-simple.svg';
import GearIcon from '@icon/system/regular/gear.svg';
import { isRealNamePart, useOwnUserName } from '@queries/auth/user-name-self';
import { Button, cn, pressHandlers } from '@ui';
import { createMemo, Show } from 'solid-js';
import { useAppUpdate } from './app-update';
import { HelpMenu } from './help-menu';
import { NavGlyph } from './nav-glyph';
import { RailItemFace } from './rail-item-face';
import { UpdateButton } from './update-button';
import { useSidebarPrefs } from './use-sidebar-prefs';

/**
 * Sizes the gear and punches a gap around the avatar badge (16px, centred at
 * 22px,22px of the 24px glyph), so the badge reads on any button background.
 */
const AVATAR_CUTOUT =
  'size-6 [mask-image:radial-gradient(circle_at_22px_22px,transparent_10px,black_10.5px)]';

const SETTINGS_CONTENT = { type: 'component', id: 'settings' } as const;

const isSettingsActive = () => {
  const content = globalSplitManager()?.activeSplit()?.content();
  return (
    content?.type === SETTINGS_CONTENT.type &&
    content.id === SETTINGS_CONTENT.id
  );
};

/**
 * Opens the Downloads settings page (desktop installers and the phone app's
 * QR codes). Drawn like Help and Settings beside it, and hidden wherever the
 * page is unavailable. The desktop app is already installed, so it keeps the
 * page in Settings but not on the rail.
 */
export const DownloadsButton = () => {
  const analytics = useAnalytics();
  const { openSettings, openSettingsInSplit, activeTabId } = useSettingsState();
  const isTabAvailable = useSettingsTabAvailable();
  const { railExpanded } = useSidebarPrefs();

  const isActive = () => isSettingsActive() && activeTabId() === 'Downloads';

  const open = (event: MouseEvent) => {
    event.preventDefault();
    analytics.track('sidebar_click', { view: 'downloads' });
    if (event.shiftKey) openSettingsInSplit('Downloads');
    else openSettings('Downloads');
  };

  return (
    <Show when={!isDesktopPlatform() && isTabAvailable('Downloads')}>
      <Button
        aria-label={t('nav.downloads')}
        variant="ghost"
        size="icon-md"
        class={cn(
          'cursor-default rounded-xl',
          railExpanded()
            ? 'aspect-auto h-10 w-full justify-start gap-0'
            : 'size-10',
          isActive() && 'bg-hover text-ink'
        )}
        tooltip={{
          content: t('nav.downloads'),
          placement: 'right',
          disabled: railExpanded(),
        }}
        draggable={false}
        aria-current={isActive() ? 'page' : undefined}
        data-active={isActive() ? '' : undefined}
        data-sidebar-next-item="downloads"
        {...pressHandlers(open)}
      >
        <RailItemFace label={t('nav.downloads')}>
          <NavGlyph icon={DownloadIcon} class="size-6" />
        </RailItemFace>
      </Button>
    </Show>
  );
};

/**
 * The rail's bottom actions: a ready app update, Downloads (in a browser),
 * help, then Settings, opened like any other rail view. The gear carries the
 * account photo as a badge, so people with several accounts can tell which one
 * they are in.
 */
export const FooterActions = (props: {
  onMenuOpenChange?: (open: boolean) => void;
}) => {
  const analytics = useAnalytics();
  const update = useAppUpdate();
  const { openSettings, openSettingsInSplit, settingsOpen, activeTabId } =
    useSettingsState();
  const userId = useUserId();
  const email = useEmail();
  const userName = useOwnUserName();
  const { railExpanded } = useSidebarPrefs();

  // Prefer the user's real name (first/last); fall back to their email.
  const accountName = createMemo(() => {
    const name = userName();
    const parts = [name?.first_name, name?.last_name]
      .map((part) => part?.trim())
      .filter((part): part is string => isRealNamePart(part));
    return parts.length > 0 ? parts.join(' ') : email();
  });

  // An open settings split keeps its section; a fresh open lands on Account.
  const currentTab = () => (settingsOpen() ? activeTabId() : undefined);

  const open = (event: MouseEvent) => {
    event.preventDefault();
    analytics.track('sidebar_click', { view: 'settings' });
    if (event.shiftKey) openSettingsInSplit(currentTab());
    else openSettings(currentTab());
  };

  return (
    <div class="flex w-full shrink-0 flex-col items-start gap-1">
      {/* Keyed by id: a new update remounts the button, so its popover opens again. */}
      <Show when={!isTouchDevice() && update()?.id} keyed>
        {(_id) => (
          <Show when={update()}>
            {(current) => <UpdateButton update={current} />}
          </Show>
        )}
      </Show>
      <DownloadsButton />
      <HelpMenu />
      <SidebarOpenInSplitMenu
        content={() => SETTINGS_CONTENT}
        // Route through settings state so the menu reuses an open settings
        // split (there is only ever one) and keeps its section.
        onOpenCurrentSplit={() => openSettings(currentTab())}
        onOpenNewSplit={() => openSettingsInSplit(currentTab())}
        onOpenChange={props.onMenuOpenChange}
        triggerClass={railExpanded() ? 'h-10 w-full' : 'size-10'}
      >
        <Button
          aria-label={t('nav.settings')}
          variant="ghost"
          size="icon-md"
          class={cn(
            'cursor-default rounded-xl',
            railExpanded()
              ? 'aspect-auto h-10 w-full justify-start gap-0'
              : 'size-10',
            isSettingsActive() && 'bg-hover text-ink'
          )}
          aria-description={
            accountName()
              ? t('nav.signedInAs', { name: accountName() ?? '' })
              : undefined
          }
          tooltip={{
            content: t('nav.settings'),
            placement: 'right',
            disabled: railExpanded(),
            hotkey: TOKENS.global.toggleSettings,
          }}
          draggable={false}
          aria-current={isSettingsActive() ? 'page' : undefined}
          data-active={isSettingsActive() ? '' : undefined}
          data-sidebar-next-item="settings"
          {...pressHandlers(open)}
        >
          <RailItemFace label={t('nav.settings')}>
            <div class="pointer-events-none relative size-6">
              <NavGlyph
                icon={GearIcon}
                iconActive={GearFillIcon}
                filled={isSettingsActive()}
                class={AVATAR_CUTOUT}
              />
              <div class="absolute -right-1.5 -bottom-1.5 size-4 rounded-full">
                <Show
                  when={userId()}
                  fallback={<div class="size-full rounded-full bg-ink/10" />}
                >
                  {(id) => (
                    <UserIcon
                      id={id()}
                      size="fill"
                      suppressClick
                      showTooltip={false}
                    />
                  )}
                </Show>
              </div>
            </div>
          </RailItemFace>
        </Button>
      </SidebarOpenInSplitMenu>
    </div>
  );
};
