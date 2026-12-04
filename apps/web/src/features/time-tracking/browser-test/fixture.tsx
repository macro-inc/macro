import '@fontsource-variable/inter';
import '../../../index.css';
import { ToastRegion } from '@core/component/Toast/ToastRegion';
import { isTouchDevice } from '@core/mobile/isTouchDevice';
import { ImperativeDialogHost } from '@ui';
import type { Client } from '@urql/core';
import { err, ok } from 'neverthrow';
import { createSignal, type JSX, Match, Show, Switch } from 'solid-js';
import { render } from 'solid-js/web';
import { macroDarkTheme } from '../../theme/themes/macro-dark';
import { macroLightTheme } from '../../theme/themes/macro-light';
import { TimeTrackingContextProvider } from '../context/time-tracking-context';
import type { RunningTimerState } from '../primitives/running-timer';
import type { RunningTimer } from '../queries/timer';
import { TaskTimePill } from '../task-time-pill';
import { TaskTimeSheet } from '../views/mobile/task-time-sheet';
import { PlanTimeDialog } from '../views/plan-time-dialog';
import { TaskTimeDesktop } from '../views/task-time-desktop';
import { ENTRY_PERSON as PERSON, VIEWER } from './app-adapters';
import type { PlanningWrite } from './planning-adapter';

const params = new URLSearchParams(location.search);
const light = params.get('theme') !== 'dark';
/** `sheet` (the phone Time sheet), `desktop` (the pill and its panel), `pill` (the app's pill, planning as its flags decide) or `dialog` (B's typed line). */
const surface = params.get('surface') ?? 'sheet';
/** Whether planned sessions show and time can be planned, as the calendar sessions flag decides. */
const planning = params.get('planning') === '1';
const minutes = Number(params.get('minutes') ?? 70);
// `?refuse` answers every plan from B's line with a refusal, after a moment.
const refuse = params.has('refuse');
// `?viewer` shows the task to someone who can't edit it.
const canEdit = !params.has('viewer');
// `?row` puts the desktop pill after another property in a narrow wrapping
// row, as a task's property row does, so a change in its width rewraps it.
const row = params.has('row');
const theme = light ? macroLightTheme : macroDarkTheme;
for (const [token, value] of Object.entries(theme.colorTokens)) {
  document.documentElement.style.setProperty(`--color-${token}`, value);
}
document.documentElement.dataset.themeLight = String(light);
document.documentElement.dataset.touchDevice = String(isTouchDevice());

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

async function recordPlan(span: { start: Date; end: Date }) {
  if (refuse) {
    await new Promise((resolve) => setTimeout(resolve, 300));
    return err({
      kind: 'refused' as const,
      code: 'FORBIDDEN',
      message: 'Not allowed',
    });
  }
  const write: PlanningWrite = {
    kind: 'plan',
    startsAt: span.start.toISOString(),
    endsAt: span.end.toISOString(),
  };
  window.__planningWrites = [...(window.__planningWrites ?? []), write];
  return ok({ kind: 'queued' as const });
}

function Surface(): JSX.Element {
  return (
    <Switch
      fallback={
        <TaskTimeSheet
          taskId="task-1"
          minutes={minutes}
          canEdit={canEdit}
          person={PERSON}
          planning={planning}
          open={open()}
          onOpenChange={setOpen}
        />
      }
    >
      <Match when={surface === 'desktop'}>
        <div
          class="p-6"
          classList={{ 'flex w-64 flex-wrap items-center gap-2': row }}
        >
          <Show when={row}>
            <span class="w-28 text-sm">Not started</span>
          </Show>
          <TaskTimeDesktop
            taskId="task-1"
            minutes={minutes}
            canEdit={canEdit}
            person={PERSON}
            planning={planning}
          />
        </div>
      </Match>
      <Match when={surface === 'pill'}>
        <div class="p-6">
          <TaskTimePill taskId="task-1" minutes={minutes} canEdit={canEdit} />
        </div>
      </Match>
      <Match when={surface === 'dialog'}>
        <PlanTimeDialog
          open
          onOpenChange={() => {}}
          taskName="Write the brief"
          plan={recordPlan}
        />
      </Match>
    </Switch>
  );
}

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
        <Surface />
        <ImperativeDialogHost />
        <ToastRegion />
      </TimeTrackingContextProvider>
    ),
    root
  );
}
