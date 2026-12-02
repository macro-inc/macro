import { fireAndForget } from '@core/util/fireAndForget';
import { createLiveQuery } from '@graphql-cache/solid/create-live-query';
import {
  InitiativeReferencesDocument,
  type InitiativeReferencesQuery,
} from '@service-storage/graphql/generated/graphql';
import type { Client } from '@urql/core';
import { type Accessor, createMemo } from 'solid-js';
import { match } from 'ts-pattern';
import type { ProjectReference } from '../core/project-reference';
import { registerProjectRevalidation } from './project-revalidation';

type ReferencedProject = NonNullable<
  InitiativeReferencesQuery['user']['visibleInitiative']
>;

type PipelineRow = ReferencedProject['referencingPipelineRows'][number];

/** The company or contact a deal is for; a record type this build doesn't know names none. */
function pipelineRecord(
  recordType: PipelineRow['recordType'],
  recordId: PipelineRow['recordId']
) {
  if (!recordType || !recordId) return undefined;
  const type = match(recordType)
    .returnType<'company' | 'contact' | undefined>()
    .with('COMPANY', () => 'company')
    .with('CONTACT', () => 'contact')
    .exhaustive(() => undefined);
  return type ? { type, id: recordId } : undefined;
}

function toReferences(project: ReferencedProject): ProjectReference[] {
  const pipelineRows = project.referencingPipelineRows.map(
    (row): ProjectReference => ({
      kind: 'pipeline_row',
      rowId: row.id,
      pipelineId: row.pipelineId,
      containerName: row.pipelineName,
      record: pipelineRecord(row.recordType, row.recordId),
      title: row.title ?? undefined,
    })
  );
  const databaseRows = project.referencingDatabaseRows.map(
    (row): ProjectReference => ({
      kind: 'database_row',
      rowId: row.id,
      databaseId: row.databaseId,
      tableId: row.tableId,
      containerName: row.databaseName,
      title: row.title ?? undefined,
    })
  );
  return [...pipelineRows, ...databaseRows];
}

/**
 * The rows that name a project, as the server lists them for the viewer. It
 * reads `cache-and-network` as the project opens, as a record's Pipelines
 * card does, and again whenever mounted projects revalidate, which a Projects
 * cell's write asks for (`refreshProjectReferences`).
 */
export function createProjectReferencesQuery(
  client: () => Client,
  projectId: Accessor<string>
) {
  const currentClient = createMemo(client);
  const query = createLiveQuery(
    InitiativeReferencesDocument,
    () => (projectId() ? { initiativeId: projectId() } : undefined),
    () => ({
      client: currentClient(),
      requestPolicy: 'cache-and-network',
      keepPreviousData: false,
      select: (data) => {
        const project = data.user.visibleInitiative;
        return project ? toReferences(project) : [];
      },
    })
  );
  registerProjectRevalidation(
    currentClient,
    () => Boolean(projectId()),
    () => query.refetch({ requestPolicy: 'network-only' }),
    ({ updated, deleted }) =>
      updated.has(projectId()) || deleted.has(projectId())
  );
  return {
    // Cached rows stay on screen through a failed refresh.
    references: (): ProjectReference[] =>
      query.isPending ? [] : (query.data ?? []),
    failed: () => !query.isPending && query.isError && !query.data?.length,
    retry: () => {
      fireAndForget(
        query.refetch({ requestPolicy: 'network-only' }),
        'projects'
      );
    },
  };
}
