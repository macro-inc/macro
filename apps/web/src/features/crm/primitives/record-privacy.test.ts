import { createRoot, createSignal } from 'solid-js';
import { describe, expect, it } from 'vitest';
import type { RecordPrivacyCommands } from '../context/crm-sources';
import type {
  PrivacyChangeFailure,
  RecordPrivacy,
  RecordPrivacyAnswer,
} from '../core/record-privacy';
import { createRecordPrivacyControl } from './record-privacy';

const RECORD = { kind: 'company' as const, id: 'company-1' };

function harness(
  initial: RecordPrivacyAnswer | undefined,
  outcome: { failure?: PrivacyChangeFailure } = {}
) {
  const [answer, setAnswer] = createSignal(initial);
  const changes: RecordPrivacy[] = [];
  const failures: string[] = [];
  const commands: RecordPrivacyCommands = {
    pending: () => false,
    async change(_record, visibility) {
      changes.push(visibility);
      if (outcome.failure) return { ok: false, failure: outcome.failure };
      const next = { visibility, authoring: true };
      setAnswer(next);
      return { ok: true, answer: next };
    },
  };
  const control = createRoot(() =>
    createRecordPrivacyControl(
      {
        createSource: (_record, enabled) => ({
          loading: () => !answer(),
          failed: () => false,
          answer: () => (enabled() ? answer() : undefined),
          retry: () => undefined,
        }),
        commands,
        feedback: { failure: (message) => failures.push(message) },
      },
      () => RECORD
    )
  );
  return { control, changes, failures };
}

describe('createRecordPrivacyControl', () => {
  it('reads nothing until the menu opens', () => {
    const { control } = harness({ visibility: 'team', authoring: true });
    expect(control.state()).toEqual({ kind: 'loading' });
    control.setOpen(true);
    expect(control.state()).toMatchObject({
      kind: 'ready',
      answer: { visibility: 'team' },
    });
  });

  it('makes an eligible record private', async () => {
    const { control, changes, failures } = harness({
      visibility: 'team',
      authoring: true,
    });
    control.setOpen(true);
    await control.choose('private');
    expect(changes).toEqual(['private']);
    expect(failures).toEqual([]);
  });

  it('sends nothing for a refused or current choice', async () => {
    const { control, changes } = harness({
      visibility: 'team',
      privateRefusal: 'shared_with_others',
      authoring: true,
    });
    control.setOpen(true);
    expect(control.refusal('private')).toBe('shared_with_others');
    await control.choose('private');
    await control.choose('team');
    expect(changes).toEqual([]);
  });

  it('says why the server refused', async () => {
    const { control, failures } = harness(
      { visibility: 'team', authoring: true },
      { failure: { kind: 'refused', refusal: 'no_ownership_evidence' } }
    );
    control.setOpen(true);
    await control.choose('private');
    expect(failures).toHaveLength(1);
  });

  it('asks to try again when another change held the lock', async () => {
    const { control, changes, failures } = harness(
      { visibility: 'team', authoring: true },
      { failure: { kind: 'busy' } }
    );
    control.setOpen(true);
    await control.choose('private');
    expect(changes).toEqual(['private']);
    expect(failures).toHaveLength(1);
  });

  it('says private records are unavailable and still offers the next change', async () => {
    const { control, changes, failures } = harness(
      { visibility: 'team', authoring: true },
      { failure: { kind: 'unavailable' } }
    );
    control.setOpen(true);
    await control.choose('private');
    await control.choose('private');
    expect(changes).toEqual(['private', 'private']);
    expect(failures).toHaveLength(2);
  });

  it('offers both choices when a read answers that the viewer cannot change visibility', async () => {
    const { control, changes } = harness({
      visibility: 'team',
      authoring: false,
    });
    control.setOpen(true);
    expect(control.state()).toMatchObject({ kind: 'ready' });
    expect(control.refusal('private')).toBeUndefined();
    await control.choose('private');
    expect(changes).toEqual(['private']);
  });

  it('leaves a missing record to the record view', async () => {
    const { control, failures } = harness(
      { visibility: 'team', authoring: true },
      { failure: { kind: 'missing' } }
    );
    control.setOpen(true);
    await control.choose('private');
    expect(failures).toEqual([]);
  });
});
