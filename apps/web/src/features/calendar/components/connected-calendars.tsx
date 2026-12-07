import {
  SettingsButton as Button,
  SettingsCard,
  SettingsRow,
  SettingsSection,
} from '@app/features/settings/primitives';
import { t } from '@app/lib/i18n';
import PlusIcon from '@icon/system/regular/plus.svg';
import { Checkbox, Skeleton, ToggleSwitch } from '@ui';
import { Index, Show } from 'solid-js';
import type { CalendarSource } from '../types';
import { CalendarColorPicker } from './calendar-color-picker';
import { SubscriptionMark } from './SourceControls';

export interface ConnectedCalendarAccount {
  id: string;
  email: string;
  calendars: CalendarSource[];
  needsPermission: boolean;
  canManage: boolean;
  defaultColor?: string;
}

export function ConnectedCalendars(props: {
  accounts: ConnectedCalendarAccount[];
  loading: boolean;
  error: boolean;
  connecting: boolean;
  canConnect: boolean;
  onRetry: () => void;
  onConnect: () => void;
  onEnable: (account: ConnectedCalendarAccount) => void;
  onDisconnect: (account: ConnectedCalendarAccount) => void;
  isVisible: (id: string) => boolean;
  onVisibilityChange: (ids: string[], visible: boolean) => void;
  accountColor: (id: string) => string | undefined;
  onAccountColor: (id: string, color: string | undefined) => void;
  onSourceColor: (id: string, color: string | undefined) => void;
  /** Whether a calendar counts toward availability, unknown until loaded. */
  countsAsBusy: (id: string) => boolean | undefined;
  onCountsAsBusyChange: (id: string, counts: boolean) => void;
  busyError: boolean;
  onBusyRetry: () => void;
}) {
  const accountNeedingPermission = () =>
    props.accounts.length === 1 && props.accounts[0].needsPermission
      ? props.accounts[0]
      : undefined;
  const accountList = () => (accountNeedingPermission() ? [] : props.accounts);
  return (
    <SettingsSection
      title={t('calendar.connectedCalendars')}
      target="Connected calendars"
      description={t('calendar.connectedCalendarsDescription')}
    >
      <SettingsCard>
        <SettingsRow
          label={t('calendar.calendarAccounts')}
          target="Calendar accounts"
          description={
            <Show
              when={accountNeedingPermission()}
              fallback={t('calendar.calendarAccountsDescription')}
            >
              {(account) =>
                t('calendar.calendarAccountsGrantAccess', {
                  email: account().email,
                })
              }
            </Show>
          }
        >
          <Show
            when={accountNeedingPermission()}
            fallback={
              <Show when={props.canConnect}>
                <Button
                  size="sm"
                  variant="secondary"
                  disabled={props.connecting}
                  onClick={props.onConnect}
                >
                  <PlusIcon class="size-4" />
                  {props.connecting
                    ? t('calendar.connectingAccount')
                    : t('calendar.connectAccountButton')}
                </Button>
              </Show>
            }
          >
            {(account) => (
              <Button
                size="sm"
                variant="primary"
                disabled={props.connecting}
                onClick={() => props.onEnable(account())}
              >
                {props.connecting
                  ? t('calendar.connectingAccount')
                  : t('calendar.connectAccountAction')}
              </Button>
            )}
          </Show>
        </SettingsRow>
        <Show when={props.loading}>
          <Skeleton.List
            label={t('calendar.loadingCalendars')}
            variant="entity"
            count={3}
            class="px-3 py-2"
          />
        </Show>
        <Show when={props.error}>
          <div
            role="alert"
            class="flex items-center justify-between gap-3 px-6 py-4 text-sm text-ink-muted"
          >
            {t('calendar.calendarsLoadFailed')}
            <Button size="sm" variant="secondary" onClick={props.onRetry}>
              {t('calendar.retry')}
            </Button>
          </div>
        </Show>
        <Index each={accountList()}>
          {(account) => {
            const visibleCount = () =>
              account().calendars.filter((c) => props.isVisible(c.id)).length;
            const primary = () =>
              account().calendars.find((c) => c.isPrimary) ??
              account().calendars[0];
            return (
              <div class="px-6 py-4">
                <div class="flex flex-wrap items-center gap-3">
                  <Checkbox
                    class="flex min-w-0 flex-1 items-center gap-3"
                    checked={
                      account().calendars.length > 0 &&
                      visibleCount() === account().calendars.length
                    }
                    indeterminate={
                      visibleCount() > 0 &&
                      visibleCount() < account().calendars.length
                    }
                    disabled={!account().calendars.length}
                    onChange={(visible) =>
                      props.onVisibilityChange(
                        account().calendars.map((c) => c.id),
                        visible
                      )
                    }
                  >
                    <Checkbox.Control />
                    <Checkbox.Label class="min-w-0 break-all text-sm font-medium">
                      {account().email}
                    </Checkbox.Label>
                  </Checkbox>
                  <Show when={account().calendars.length}>
                    <CalendarColorPicker
                      label={t('calendar.accountDefaultColor', {
                        email: account().email,
                      })}
                      color={
                        props.accountColor(account().id) ??
                        account().defaultColor ??
                        primary()?.color ??
                        'var(--color-accent)'
                      }
                      overridden={!!props.accountColor(account().id)}
                      onChange={(color) =>
                        props.onAccountColor(account().id, color)
                      }
                    />
                  </Show>
                  <Show when={account().canManage}>
                    <Button
                      size="sm"
                      variant="ghost"
                      disabled={props.connecting}
                      onClick={() =>
                        account().needsPermission
                          ? props.onEnable(account())
                          : props.onDisconnect(account())
                      }
                    >
                      {account().needsPermission
                        ? t('calendar.connectAccountCalendar')
                        : t('calendar.disconnectAccount')}
                    </Button>
                  </Show>
                </div>
                <Show when={!account().calendars.length}>
                  <p class="mt-2 pl-7 text-xs text-ink-muted">
                    {account().needsPermission
                      ? t('calendar.accountNeedsAccess')
                      : t('calendar.accountCalendarsAfterSync')}
                  </p>
                </Show>
                <div class="mt-2 flex flex-col gap-1 pl-7">
                  <Index each={account().calendars}>
                    {(calendar) => (
                      <div class="flex items-center gap-3 py-2">
                        <Checkbox
                          class="flex min-w-0 flex-1 items-center gap-3"
                          checked={props.isVisible(calendar().id)}
                          onChange={(visible) =>
                            props.onVisibilityChange([calendar().id], visible)
                          }
                        >
                          <Checkbox.Control />
                          <Checkbox.Label class="min-w-0 text-sm text-ink-muted">
                            <span class="break-words">{calendar().name}</span>
                            <Show when={calendar().isSubscription}>
                              <SubscriptionMark
                                label={t('calendar.subscriptionCalendar')}
                                class="ml-1.5 inline-flex align-middle"
                              />
                            </Show>
                            <Show when={calendar().isPrimary}>
                              {' '}
                              <span class="ml-1 text-xs text-ink-extra-muted">
                                {t('calendar.primaryCalendar')}
                              </span>
                            </Show>
                            <Show when={calendar().syncError}>
                              {(error) => (
                                <span class="block text-xs text-failure">
                                  {t('calendar.syncFailed', { error: error() })}
                                </span>
                              )}
                            </Show>
                          </Checkbox.Label>
                        </Checkbox>
                        <CalendarColorPicker
                          label={t('calendar.calendarColorFor', {
                            calendar: calendar().name,
                            email: account().email,
                          })}
                          color={calendar().color}
                          overridden={calendar().hasCustomColor === true}
                          onChange={(color) =>
                            props.onSourceColor(calendar().id, color)
                          }
                        />
                        <Show
                          when={props.countsAsBusy(calendar().id) !== undefined}
                        >
                          <ToggleSwitch
                            size="md"
                            class="shrink-0 flex-row-reverse touch:min-h-11"
                            labelClass="text-xs text-ink-muted"
                            label={
                              <>
                                <span aria-hidden="true">
                                  {t('calendar.countsAsBusy')}
                                </span>
                                <span class="sr-only">
                                  {t('calendar.calendarCountsAsBusy', {
                                    calendar: calendar().name,
                                  })}
                                </span>
                              </>
                            }
                            checked={props.countsAsBusy(calendar().id) ?? true}
                            onChange={(counts) =>
                              props.onCountsAsBusyChange(calendar().id, counts)
                            }
                          />
                        </Show>
                      </div>
                    )}
                  </Index>
                </div>
              </div>
            );
          }}
        </Index>
      </SettingsCard>
      <Show when={props.accounts.some((account) => account.calendars.length)}>
        <p class="px-6 text-xs text-ink-extra-muted">
          {t('calendar.connectedCalendarsNote')}
        </p>
        <Show when={props.busyError}>
          <p role="alert" class="px-6 text-xs text-ink-muted">
            {t('calendar.busyCalendarsLoadFailed')}{' '}
            <button type="button" class="underline" onClick={props.onBusyRetry}>
              {t('calendar.retry')}
            </button>
          </p>
        </Show>
      </Show>
    </SettingsSection>
  );
}
