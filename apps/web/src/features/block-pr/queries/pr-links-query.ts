import { throwOnErr } from '@core/util/result';
import {
  type EntityData,
  getTaskReferencedEntityIds,
  isTaskEntity,
  type TaskEntityWithProperties,
} from '@entity';
import {
  getTaskPriorityOptionId,
  isTaskClosed,
} from '@entity/utils/task-properties';
import { PROPERTY_OPTION_IDS, SYSTEM_PROPERTY_IDS } from '@property/constants';
import { useSystemTaskStatusCategories } from '@property/hooks/useSystemTaskStatusCategories';
import type { TaskStatusCategories } from '@property/utils/task-status';
import { agentSessionPullRequestKeys } from '@queries/agent-session/keys';
import type { SoupEntityRef } from '@queries/soup/graphql/entity-input';
import { fetchGraphqlSoupEntities } from '@queries/soup/graphql/fetch-page';
import { graphqlSoupEntity } from '@queries/soup/graphql/soup-entity';
import { agentHarnessServiceClient } from '@service-agent-harness/client';
import type { MessageParent } from '@service-agent-harness/generated/schemas';
import { storageServiceClient } from '@service-storage/client';
import { queryOptions, useQueries } from '@tanstack/solid-query';
import { type Accessor, createMemo } from 'solid-js';
import {
  buildPrLinks,
  type PrLinkSession,
  type PrLinkSessionParent,
  type PrLinks,
  type PrLinkTask,
  type PrPriorityId,
} from '../data/pr-links';
import { prHtmlUrl, toGithubKey } from '../util/prKey';

/** The batch endpoints answer at most one Reviews page at a time. */
const LINKS_CHUNK_SIZE = 100;
const LINKS_STALE_TIME = 60_000;

const PRIORITY_BY_OPTION_ID: Record<string, PrPriorityId> = {
  [PROPERTY_OPTION_IDS.PRIORITY.URGENT]: 'urgent',
  [PROPERTY_OPTION_IDS.PRIORITY.HIGH]: 'high',
  [PROPERTY_OPTION_IDS.PRIORITY.MEDIUM]: 'medium',
  [PROPERTY_OPTION_IDS.PRIORITY.LOW]: 'low',
};

/** A pull request whose links to look up, with what its origin is read from. */
export type PrLinksTarget = {
  url: string;
  githubKey: string;
  labels: readonly { name: string }[];
  description?: string;
  headBranch?: string;
  authorLogin?: string;
};

export const prLinksTarget = (pullRequest: {
  owner: string;
  repo: string;
  number: number;
  labels?: readonly { name: string }[] | null;
  description?: string | null;
  headBranch?: string | null;
  authorLogin?: string | null;
}): PrLinksTarget => ({
  url: prHtmlUrl(pullRequest),
  githubKey: toGithubKey(pullRequest),
  labels: pullRequest.labels ?? [],
  description: pullRequest.description ?? undefined,
  headBranch: pullRequest.headBranch ?? undefined,
  authorLogin: pullRequest.authorLogin ?? undefined,
});

const sessionParent = (
  parent: MessageParent | null | undefined
): PrLinkSessionParent | undefined => {
  if (!parent) return undefined;
  switch (parent.type) {
    case 'channel':
    case 'document':
    case 'crm_company':
    case 'crm_contact':
      return { type: parent.type, id: parent.id };
    default:
      return { type: 'other', id: parent.id };
  }
};

/** Soup rows for exactly `ids` of one entity type, with their properties. */
async function fetchSoupEntitiesById(
  entityType: SoupEntityRef['entityType'],
  ids: readonly string[]
): Promise<EntityData[]> {
  if (ids.length === 0) return [];
  const page = await fetchGraphqlSoupEntities(
    ids.map((entityId) => ({ entityType, entityId })),
    { requestPolicy: 'network-only' }
  );
  return page.items.flatMap((record) => {
    const entity = graphqlSoupEntity(record);
    return entity ? [entity] : [];
  });
}

const toLinkTask = (
  entity: EntityData,
  categories?: TaskStatusCategories
): PrLinkTask | undefined => {
  if (!isTaskEntity(entity)) return undefined;
  const optionId = getTaskPriorityOptionId(entity);
  return {
    id: entity.id,
    name: entity.name,
    priority: (optionId && PRIORITY_BY_OPTION_ID[optionId]) || 'none',
    closed: isTaskClosed(entity, categories),
    companyIds: getTaskReferencedEntityIds(
      entity,
      SYSTEM_PROPERTY_IDS.COMPANIES
    ),
  };
};

export type PrLinkCompany = { id: string; name: string };

export type PrLinksPage = {
  /** Links per pull request URL. */
  links: Map<string, PrLinks>;
  /** Names of the customers the links name, for the ones the viewer can see. */
  companies: Map<string, PrLinkCompany>;
};

type PrLinksSnapshot = {
  entries: {
    target: PrLinksTarget;
    sessions: PrLinkSession[];
    tasks: TaskEntityWithProperties[];
  }[];
  companies: Map<string, PrLinkCompany>;
};

/**
 * Agent sessions, tasks, channels, and customers linked to up to 100 pull
 * requests, with each pull request's priority.
 */
export async function fetchPrLinks(
  pullRequests: readonly PrLinksTarget[]
): Promise<PrLinksSnapshot> {
  const [sessionsResponse, tasksResponse] = await Promise.all([
    throwOnErr(() =>
      agentHarnessServiceClient.sessionsForPullRequests(
        pullRequests.map((pullRequest) => pullRequest.url)
      )
    ),
    throwOnErr(() =>
      storageServiceClient.getGithubPullRequestTasks({
        githubKeys: pullRequests.map((pullRequest) => pullRequest.githubKey),
      })
    ),
  ]);

  const sessionsByUrl = new Map<string, PrLinkSession[]>(
    sessionsResponse.pullRequests.map((pullRequest) => [
      pullRequest.url,
      pullRequest.sessions.map((session) => ({
        id: session.sessionId,
        source: session.source,
        parent: sessionParent(session.threadParent),
        messageId: session.originMessageId ?? undefined,
      })),
    ])
  );
  const taskIdsByKey = new Map<string, string[]>(
    tasksResponse.pullRequests.map((pullRequest) => [
      pullRequest.githubKey,
      pullRequest.taskIds,
    ])
  );
  // A session started from a task's thread links that task too.
  const taskIdsFor = (pullRequest: PrLinksTarget) => [
    ...new Set([
      ...(taskIdsByKey.get(pullRequest.githubKey) ?? []),
      ...(sessionsByUrl.get(pullRequest.url) ?? []).flatMap((session) =>
        session.parent?.type === 'document' ? [session.parent.id] : []
      ),
    ]),
  ];

  const taskIds = [...new Set(pullRequests.flatMap(taskIdsFor))];
  // The harness of a session whose agent opened a PR names the tool it ran.
  const openerIds = [
    ...new Set(
      [...sessionsByUrl.values()].flatMap((sessions) =>
        sessions.flatMap((session) =>
          session.source === 'agent' ? [session.id] : []
        )
      )
    ),
  ];
  const [taskEntities, openerEntities] = await Promise.all([
    fetchSoupEntitiesById('DOCUMENT', taskIds),
    fetchSoupEntitiesById('AGENT_SESSION', openerIds),
  ]);
  const tasks = new Map(
    taskEntities.flatMap((entity) => {
      return isTaskEntity(entity) ? [[entity.id, entity] as const] : [];
    })
  );
  const harnesses = new Map(
    openerEntities.flatMap((entity) =>
      entity.type === 'agent_session' && entity.harness
        ? [[entity.id, entity.harness] as const]
        : []
    )
  );

  const entries = pullRequests.map((target) => ({
    target,
    sessions: (sessionsByUrl.get(target.url) ?? []).map((session) => ({
      ...session,
      harness: harnesses.get(session.id),
    })),
    tasks: taskIdsFor(target).flatMap((id) => tasks.get(id) ?? []),
  }));

  const companyIds = [
    ...new Set(
      entries.flatMap(({ tasks, sessions }) => [
        ...tasks.flatMap((task) =>
          getTaskReferencedEntityIds(task, SYSTEM_PROPERTY_IDS.COMPANIES)
        ),
        ...sessions.flatMap((session) =>
          session.parent?.type === 'crm_company' ? [session.parent.id] : []
        ),
      ])
    ),
  ];
  const companies = new Map(
    (await fetchSoupEntitiesById('COMPANY', companyIds)).map((entity) => [
      entity.id,
      { id: entity.id, name: entity.name },
    ])
  );
  return { entries, companies };
}

/** Recompute category-dependent ordering and priority without refetching linked entities. */
export function projectPrLinksPage(
  snapshot: PrLinksSnapshot,
  categories?: TaskStatusCategories
): PrLinksPage {
  const links = new Map(
    snapshot.entries.map(({ target, sessions, tasks }) => {
      const link = buildPrLinks({
        ...target,
        sessions,
        tasks: tasks.flatMap((task) => toLinkTask(task, categories) ?? []),
      });
      link.companyIds = link.companyIds.filter((id) =>
        snapshot.companies.has(id)
      );
      return [target.url, link] as const;
    })
  );
  return { links, companies: snapshot.companies };
}

const chunk = <T>(items: readonly T[], size: number): T[][] =>
  Array.from({ length: Math.ceil(items.length / size) }, (_, index) =>
    items.slice(index * size, (index + 1) * size)
  );

function prLinksQueryOptions(pullRequests: readonly PrLinksTarget[]) {
  return queryOptions({
    queryKey: agentSessionPullRequestKeys.linksForPullRequests(
      pullRequests.map((pullRequest) => pullRequest.url)
    ).queryKey,
    queryFn: () => fetchPrLinks(pullRequests),
    staleTime: LINKS_STALE_TIME,
  });
}

/**
 * Links for each pull request, fetched one page-sized chunk at a time so a
 * list that loads another page reuses the earlier chunks' cache entries.
 */
export function usePrLinksQuery(
  pullRequests: Accessor<readonly PrLinksTarget[]>
) {
  const chunks = createMemo(() => chunk(pullRequests(), LINKS_CHUNK_SIZE));
  const statusCategories = useSystemTaskStatusCategories();
  const queries = useQueries(() => ({
    queries: chunks().map((pullRequests) => prLinksQueryOptions(pullRequests)),
  }));

  const page = createMemo<PrLinksPage>(() => {
    const links = new Map<string, PrLinks>();
    const companies = new Map<string, PrLinkCompany>();
    for (const query of queries) {
      if (!query.isSuccess) continue;
      const projected = projectPrLinksPage(query.data, statusCategories());
      for (const [url, link] of projected.links) links.set(url, link);
      for (const [id, company] of projected.companies)
        companies.set(id, company);
    }
    return { links, companies };
  });

  return {
    /** Links for the pull request at `url`, or `undefined` while they load. */
    linksFor: (url: string): PrLinks | undefined => page().links.get(url),
    companyName: (id: string) => page().companies.get(id)?.name,
    isLoading: () => queries.some((query) => query.isPending),
    isError: () => queries.some((query) => query.isError),
    retry: () =>
      Promise.all(
        queries.filter((query) => query.isError).map((query) => query.refetch())
      ),
  };
}
