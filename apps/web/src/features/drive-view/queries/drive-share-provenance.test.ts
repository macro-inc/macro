import { NIL_UUID } from '@app/features/soup/filters';
import type { DriveSoupShareProvenanceQuery } from '@service-storage/graphql/generated/graphql';
import { CombinedError } from '@urql/core';
import * as Effect from 'effect/Effect';
import { describe, expect, it } from 'vitest';
import { DriveShareProvenanceReader } from '../context/drive-services';
import { driveShareProvenanceLabel } from '../core/drive-share-provenance';
import {
  type DriveShareProvenanceClient,
  driveShareProvenanceInput,
  graphqlDriveShareProvenanceReader,
} from './drive-share-provenance';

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

describe('graphqlDriveShareProvenanceReader', () => {
  const answer = (
    result: Awaited<
      ReturnType<ReturnType<DriveShareProvenanceClient['query']>['toPromise']>
    >
  ) => {
    const sent: Parameters<DriveShareProvenanceClient['query']>[] = [];
    const client: DriveShareProvenanceClient = {
      query: (...args) => {
        sent.push(args);
        return { toPromise: () => Promise.resolve(result) };
      },
    };
    const read = Effect.flatMap(DriveShareProvenanceReader, (reader) =>
      reader.read([{ key: 'form:f-1', type: 'form', id: 'f-1' }])
    ).pipe(Effect.provide(graphqlDriveShareProvenanceReader(() => client)));
    return { sent, read };
  };
  const data: DriveSoupShareProvenanceQuery = {
    user: {
      id: 'u',
      soup: {
        items: [
          {
            __typename: 'GraphqlSoupForm',
            id: 'f-1',
            shareProvenance: {
              kind: 'CHANNEL',
              channelId: 'c',
              channelName: 'design',
              teamId: null,
              teamName: null,
            },
          },
        ],
      },
    },
  };

  it('asks the network for the named rows and reads their edges', async () => {
    const { sent, read } = answer({ data });
    const result = await Effect.runPromise(read);

    expect(sent).toHaveLength(1);
    expect(sent[0][1].input.initial).toEqual(
      driveShareProvenanceInput([{ type: 'form', id: 'f-1' }])
    );
    expect(sent[0][2]).toEqual({ requestPolicy: 'network-only' });
    expect(result).toEqual({
      found: [
        {
          entityType: 'form',
          entityId: 'f-1',
          kind: 'channel',
          channelId: 'c',
          channelName: 'design',
          teamId: null,
          teamName: null,
        },
      ],
      whole: true,
      returned: 1,
    });
  });

  it('calls an answer that carries an error partial', async () => {
    const { read } = answer({
      data,
      error: new CombinedError({ graphQLErrors: ['one source failed'] }),
    });
    const result = await Effect.runPromise(read);

    expect(result.whole).toBe(false);
    expect(result.found).toHaveLength(1);
  });
});
