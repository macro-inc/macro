import '@fontsource-variable/inter';
import '../../../index.css';
import { ToastRegion } from '@core/component/Toast/ToastRegion';
import { isTouchDevice } from '@core/mobile/isTouchDevice';
import { ImperativeDialogHost } from '@ui';
import type { Client } from '@urql/core';
import { ok } from 'neverthrow';
import { createSignal } from 'solid-js';
import { render } from 'solid-js/web';
import { macroDarkTheme } from '../../theme/themes/macro-dark';
import { macroLightTheme } from '../../theme/themes/macro-light';
import type { EntryPerson } from '../components/entry-list';
import { TimeTrackingContextProvider } from '../context/time-tracking-context';
import type { RunningTimerState } from '../primitives/running-timer';
import type { RunningTimer } from '../queries/timer';
import { TaskTimeSheet } from '../views/mobile/task-time-sheet';

const params = new URLSearchParams(location.search);
const light = params.get('theme') !== 'dark';
const theme = light ? macroLightTheme : macroDarkTheme;
for (const [token, value] of Object.entries(theme.colorTokens)) {
  document.documentElement.style.setProperty(`--color-${token}`, value);
}
document.documentElement.dataset.themeLight = String(light);
document.documentElement.dataset.touchDevice = String(isTouchDevice());

const VIEWER = 'macro|viewer@example.com';

const PERSON: EntryPerson = {
  avatar: () => <span class="block size-4 rounded-full bg-ink-muted" />,
  name: (userId) => (userId === VIEWER ? 'Ada Example' : 'Ben Example'),
};

const committed = () =>
  Promise.resolve(ok({ kind: 'committed' as const, data: undefined }));

const STARTED_AT = new Date(Date.now() - 65_000).toISOString();

/** With `?running`, a minute-long timer on the task, which Stop logs. */
const [running, setRunning] = createSignal<RunningTimer | undefined>(
  params.has('running')
    ? {
        id: 'timer-1',
        taskId: 'task-1',
        startedAt: STARTED_AT,
        task: {
          __typename: 'GraphqlSoupDocument',
          id: 'task-1',
          name: 'Wireframes',
        },
      }
    : undefined
);

const stop = () => {
  setRunning(undefined);
  const now = new Date().toISOString();
  return Promise.resolve(
    ok({
      kind: 'committed' as const,
      data: {
        timeTracking: { id: VIEWER, serverNow: now, runningTimer: null },
        entry: {
          id: 'timer-1',
          taskId: 'task-1',
          userId: VIEWER,
          date: now.slice(0, 10),
          minutes: 1,
          note: null,
          startedAt: STARTED_AT,
          endedAt: now,
          source: 'TIMER' as const,
          createdAt: now,
          updatedAt: now,
          canEdit: true,
        },
        replacedSessionId: null,
        task: null,
      },
    })
  );
};

const TIMER: RunningTimerState = {
  timer: running,
  seconds: () => (running() ? 65 : 0),
  now: () => Date.now(),
  pending: () => false,
  busy: () => false,
  offline: () => false,
  start: committed,
  stop,
  discard: committed,
  exclusive: (run) => run({ start: committed, stop, discard: committed }),
};

const [open, setOpen] = createSignal(true);

const root = document.getElementById('root');
if (root) {
  render(
    () => (
      <TimeTrackingContextProvider
        value={{
          client: () => ({}) as Client,
          cacheHost: () => undefined,
          viewerId: () => VIEWER,
          runningTimer: TIMER,
        }}
      >
        <TaskTimeSheet
          taskId="task-1"
          minutes={70}
          canEdit
          person={PERSON}
          open={open()}
          onOpenChange={setOpen}
        />
        <ImperativeDialogHost />
        <ToastRegion />
      </TimeTrackingContextProvider>
    ),
    root
  );
}
