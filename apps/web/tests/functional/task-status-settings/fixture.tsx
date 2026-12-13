import '../../../src/index.css';
import type {
  EditableStatus,
  StatusChanges,
  StatusDraft,
} from '@app/features/settings/core/status-editor';
import {
  SettingsPage,
  SettingsSheetContext,
} from '@app/features/settings/primitives';
import type {
  StatusCatalogAdapter,
  StatusCatalogBinding,
  StatusTarget,
} from '@app/features/settings/primitives/status-catalog-adapter';
import { MobileStatusCard } from '@app/features/settings/views/mobile/task-status-settings';
import {
  type LeaveGuard,
  TaskStatusSettingsPage,
} from '@app/features/settings/views/shared/task-status-page';
import { StatusCard } from '@app/features/settings/views/task-status-settings';
import { fireAndForget } from '@core/util/fireAndForget';
import { PROPERTY_OPTION_IDS } from '@property/identifiers';
import { Button } from '@ui';
import { createSignal } from 'solid-js';
import { render } from 'solid-js/web';

const STATUS = PROPERTY_OPTION_IDS.STATUS;
const search = new URLSearchParams(location.search);
const member = search.has('member');
const phone = search.has('phone');
const noTeam = search.has('no-team');
const loadFails = search.has('load-fails');

/** A built-in stands for itself until its catalog's first edit copies it. */
function row(
  id: string,
  label: string,
  category: EditableStatus['category'],
  builtin = false
): EditableStatus {
  return {
    id,
    label,
    color: null,
    category,
    sourceOptionId: builtin ? id : null,
    isNew: false,
  };
}

const BUILTINS: StatusDraft = [
  row(STATUS.BACKLOG, 'Backlog', 'backlog', true),
  row(STATUS.NOT_STARTED, 'Not Started', 'unstarted', true),
  row(STATUS.IN_PROGRESS, 'In Progress', 'started', true),
  row(STATUS.IN_REVIEW, 'In Review', 'started', true),
  row(STATUS.COMPLETED, 'Completed', 'completed', true),
  row(STATUS.CANCELED, 'Canceled', 'canceled', true),
  row(STATUS.DUPLICATE, 'Duplicate', 'canceled', true),
];

const insert = (draft: StatusDraft, status: EditableStatus, after: string) => {
  const index = draft.findIndex((existing) => existing.id === after) + 1;
  return [...draft.slice(0, index), status, ...draft.slice(index)];
};

const TEAM = insert(
  BUILTINS,
  row('needs-spec', 'Needs spec', 'unstarted'),
  STATUS.NOT_STARTED
);

const PERSONAL = insert(
  insert(BUILTINS, row('someday', 'Someday', 'backlog'), STATUS.BACKLOG),
  row('waiting', 'Waiting on me', 'started'),
  STATUS.IN_REVIEW
);

/** What the server holds after `changes`, as the binding reads it back. */
function applied(saved: StatusDraft, changes: StatusChanges): StatusDraft {
  const statuses = new Map(saved.map((status) => [status.id, status]));
  for (const status of changes.created)
    statuses.set(status.id, { ...status, isNew: false });
  for (const update of changes.updated) {
    const status = statuses.get(update.id);
    if (!status) continue;
    statuses.set(update.id, {
      ...status,
      label: update.name ?? status.label,
      color: update.color === undefined ? status.color : update.color,
    });
  }
  for (const id of changes.archived) statuses.delete(id);
  const order = changes.order ?? saved.map((status) => status.id);
  return order.flatMap((id) => statuses.get(id) ?? []);
}

/**
 * The real page over in-memory catalogs: saves fail while `Fail saves` is on,
 * and `?load-fails` fails the first read until Retry.
 */
function createFixtureAdapter(fails: () => boolean): StatusCatalogAdapter {
  const catalogs = {
    team: createSignal<StatusDraft>(TEAM),
    personal: createSignal<StatusDraft>(PERSONAL),
  };
  const [failedRead, setFailedRead] = createSignal(loadFails);
  const canEdit = (target: StatusTarget) => target === 'personal' || !member;
  const binding = (target: StatusTarget): StatusCatalogBinding => {
    const [saved, setSaved] = catalogs[target];
    return {
      loading: () => false,
      failed: failedRead,
      retry: async () => setFailedRead(false),
      saved: () => (failedRead() ? undefined : saved()),
      canEdit: () => canEdit(target),
      save: async (changes) => {
        if (fails()) throw new Error('Status names must be unique');
        setSaved(applied(saved(), changes));
      },
    };
  };
  const team = binding('team');
  const personal = binding('personal');
  return {
    team: () => (noTeam ? undefined : { id: 'team', name: 'Design' }),
    catalog: (target) => (target === 'team' ? team : personal),
  };
}

function Fixture() {
  const [fails, setFails] = createSignal(false);
  const [left, setLeft] = createSignal('');
  let guard: LeaveGuard | undefined;
  const adapter = createFixtureAdapter(fails);

  return (
    <SettingsSheetContext.Provider value={phone}>
      <main class="relative h-screen bg-panel text-ink">
        <nav class="fixed top-2 right-2 z-20 flex gap-2">
          <Button
            variant="secondary"
            size="sm"
            aria-pressed={fails()}
            onClick={() => setFails(!fails())}
          >
            Fail saves
          </Button>
          <Button
            variant="secondary"
            size="sm"
            onClick={() =>
              fireAndForget(
                (async () => setLeft(String(await (guard?.() ?? true))))(),
                'fixture-leave'
              )
            }
          >
            Leave page
          </Button>
          <output aria-label="Left">{left()}</output>
        </nav>
        <SettingsPage title="Tasks">
          <TaskStatusSettingsPage
            card={phone ? MobileStatusCard : StatusCard}
            adapter={adapter}
            registerLeave={(next) => {
              guard = next;
              return () => {
                if (guard === next) guard = undefined;
              };
            }}
          />
        </SettingsPage>
      </main>
    </SettingsSheetContext.Provider>
  );
}

const root = document.getElementById('root');
if (!root) throw new Error('Missing fixture root');
render(() => <Fixture />, root);
