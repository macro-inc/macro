import { NIL_UUID } from '@app/features/soup/filters';
import { describe, expect, it } from 'vitest';
import { driveShareProvenanceLabel } from '../core/drive-share-provenance';
import { driveShareProvenanceInput } from './drive-share-provenance';

const lit = (literal: Record<string, unknown>) => ({ literal });

describe('driveShareProvenanceInput', () => {
  it('reads exactly the named rows of each kind', () => {
    const input = driveShareProvenanceInput([
      { type: 'document', id: 'd1' },
      { type: 'document', id: 'd2' },
      { type: 'form', id: 'f1' },
    ]);

    expect(input.limit).toBe(3);
    expect(input.filters?.documentFilter).toEqual({
      or: { left: lit({ id: 'd1' }), right: lit({ id: 'd2' }) },
    });
    expect(input.filters?.formFilter).toEqual(lit({ id: 'f1' }));
    // No database was named, so none is read.
    expect(input.filters?.databaseFilter).toBeUndefined();
    expect(input.filters?.chatFilter).toEqual(lit({ chatId: NIL_UUID }));
    expect(input.filters?.projectFilter).toEqual(lit({ projectId: NIL_UUID }));
  });

  it('pins documents to nothing when it names none', () => {
    const input = driveShareProvenanceInput([{ type: 'database', id: 'db' }]);

    expect(input.filters?.documentFilter).toEqual(lit({ id: NIL_UUID }));
    expect(input.filters?.databaseFilter).toEqual(lit({ id: 'db' }));
  });
});

describe('driveShareProvenanceLabel', () => {
  const base = { entityType: 'document', entityId: 'd' };

  it('names the channel or team a share went through', () => {
    expect(
      driveShareProvenanceLabel({
        ...base,
        kind: 'channel',
        channelName: 'design',
      })
    ).toBe('#design');
    expect(
      driveShareProvenanceLabel({ ...base, kind: 'team', teamName: 'Ops' })
    ).toBe('Ops');
    expect(driveShareProvenanceLabel({ ...base, kind: 'dm' })).toBe(
      'Direct message'
    );
  });

  it('labels neither a direct share nor an unresolved row', () => {
    expect(driveShareProvenanceLabel({ ...base, kind: 'direct' })).toBe(
      undefined
    );
    expect(driveShareProvenanceLabel(undefined)).toBe(undefined);
  });
});
