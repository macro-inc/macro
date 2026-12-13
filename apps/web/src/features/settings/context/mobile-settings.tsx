import type { SettingsTab } from '@core/constant/SettingsState';
import { setSettingsTarget } from '@core/signal/settingsTab';
import { fireAndForget } from '@core/util/fireAndForget';
import {
  batch,
  createContext,
  createSignal,
  type ParentProps,
  useContext,
} from 'solid-js';

export function createMobileSettingsState() {
  const [open, setOpen] = createSignal(false);
  const [page, setPage] = createSignal<SettingsTab>();

  const [teamId, setTeamId] = createSignal<string>();

  // A page with unsaved changes asks before the sheet leaves it.
  let leaveGuard: (() => boolean | Promise<boolean>) | undefined;
  // Without a guard the change applies at once, as callers expect.
  const leave = (then: () => void) => {
    const guard = leaveGuard;
    if (!guard) {
      then();
      return;
    }
    fireAndForget(
      (async () => {
        if (await guard()) then();
      })(),
      'settings-sheet-leave'
    );
  };

  return {
    open,
    page,
    teamId,
    registerLeaveGuard: (guard: () => boolean | Promise<boolean>) => {
      leaveGuard = guard;
      return () => {
        if (leaveGuard === guard) leaveGuard = undefined;
      };
    },
    openSettings: (tab?: SettingsTab, targetTeamId?: string) =>
      leave(() =>
        batch(() => {
          setTeamId(tab === 'Team Members' ? targetTeamId : undefined);
          setPage(tab);
          setOpen(true);
        })
      ),
    selectPage: (tab?: SettingsTab) =>
      leave(() =>
        batch(() => {
          setSettingsTarget(undefined);
          setTeamId(undefined);
          setPage(tab);
        })
      ),
    close: () =>
      leave(() => {
        setSettingsTarget(undefined);
        setOpen(false);
      }),
  };
}

const MobileSettingsContext =
  createContext<ReturnType<typeof createMobileSettingsState>>();

export function MobileSettingsProvider(props: ParentProps) {
  return (
    <MobileSettingsContext.Provider value={createMobileSettingsState()}>
      {props.children}
    </MobileSettingsContext.Provider>
  );
}

export function useMobileSettings() {
  const settings = useContext(MobileSettingsContext);
  if (!settings) {
    throw new Error('useMobileSettings requires MobileSettingsProvider');
  }
  return settings;
}

/** Register the open page's leave check with the phone settings sheet. */
export function useMobileSettingsLeaveGuard() {
  return useMobileSettings().registerLeaveGuard;
}
