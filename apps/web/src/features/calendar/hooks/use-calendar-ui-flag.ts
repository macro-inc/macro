import { useFeatureFlag } from '@app/lib/analytics/posthog';
import {
  enableCalendarAddSharedEvent,
  enableCalendarGuestInvites,
  enableCalendarInvitationForward,
  enableCalendarSearchUi,
  enableCalendarTasks,
  enableCalendarTeamOoo,
  enableCalendarTeamSharing,
  enableCalendarTimeZoneSetting,
  enableTaskStartDate,
  enableTimeTracking,
} from '@core/constant/featureFlags';
import type { Accessor } from 'solid-js';

/**
 * Whether the calendar search UI (Search-view calendar type/rows and the
 * in-calendar keyword search) is enabled.
 */
export function useCalendarSearchUiFlag(): Accessor<boolean> {
  const searchFlag = useFeatureFlag(enableCalendarSearchUi);
  return () => searchFlag().enabled;
}

/**
 * Whether the team out-of-office surfaces (the side panel section and the
 * teammate absence overlay on the grid) are enabled.
 */
export function useCalendarTeamOooFlag(): Accessor<boolean> {
  const flag = useFeatureFlag(enableCalendarTeamOoo);
  return () => flag().enabled;
}

/**
 * Whether the calendar shows tasks: the side panel's Tasks section and each
 * task's due flag on its day. It needs task start dates, which it ships with.
 */
export function useCalendarTasksFlag(): Accessor<boolean> {
  const tasks = useFeatureFlag(enableCalendarTasks);
  const startDates = useFeatureFlag(enableTaskStartDate);
  return () => tasks().enabled && startDates().enabled;
}

/**
 * Whether the calendar shows a task's planned and logged time and plans a
 * task dropped on a slot: the calendar's tasks with time tracking, whose
 * timer and entries the blocks show.
 */
export function useCalendarSessionsFlag(): Accessor<boolean> {
  const tasks = useCalendarTasksFlag();
  const timeTracking = useFeatureFlag(enableTimeTracking);
  return () => tasks() && timeTracking().enabled;
}

/** Whether a guest the organizer allows to invite may add guests. */
export function useCalendarGuestInvitesFlag(): Accessor<boolean> {
  const flag = useFeatureFlag(enableCalendarGuestInvites);
  return () => flag().enabled;
}

/** Whether a guest who cannot add guests may forward the invitation instead. */
export function useCalendarInvitationForwardFlag(): Accessor<boolean> {
  const flag = useFeatureFlag(enableCalendarInvitationForward);
  return () => flag().enabled;
}

/** Whether a channel member may add a shared event to their own calendar. */
export function useCalendarAddSharedEventFlag(): Accessor<boolean> {
  const flag = useFeatureFlag(enableCalendarAddSharedEvent);
  return () => flag().enabled;
}

export function useCalendarTeamSharingFlag(): Accessor<boolean> {
  const flag = useFeatureFlag(enableCalendarTeamSharing);
  return () => flag().enabled;
}

/** Whether a person keeps a default time zone in Settings › Calendar. */
export function useCalendarTimeZoneSettingFlag(): Accessor<boolean> {
  const flag = useFeatureFlag(enableCalendarTimeZoneSetting);
  return () => flag().enabled;
}

/** The time zone setting's flag, `loading` until it is known to be on or off. */
export function useCalendarTimeZoneSettingFlagState() {
  return useFeatureFlag(enableCalendarTimeZoneSetting);
}
