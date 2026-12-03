import { useUserId } from '@core/context/user';
import { fireAndForget } from '@core/util/fireAndForget';
import { throwOnErr } from '@core/util/result';
import { Telemetry } from '@macro-inc/observability';
import type { CreateTaskTemplateRequest } from '@service-storage/generated/schemas/createTaskTemplateRequest';
import type { TaskTemplate } from '@service-storage/generated/schemas/taskTemplate';
import type { UpdateTaskTemplateRequest } from '@service-storage/generated/schemas/updateTaskTemplateRequest';
import {
  createTaskTemplate,
  deleteTaskTemplate,
  listTaskTemplates,
  updateTaskTemplate,
} from '@service-storage/task-templates';
import {
  queryOptions,
  useIsMutating,
  useMutation,
  useQuery,
  useQueryClient,
} from '@tanstack/solid-query';
import type { Accessor } from 'solid-js';

function taskTemplatesOptions(
  viewerId: string | undefined,
  teamId: string | undefined,
  enabled: boolean
) {
  return queryOptions({
    queryKey: ['task-templates', viewerId, teamId ?? null],
    queryFn: ({ signal }) =>
      throwOnErr(() => listTaskTemplates(teamId, signal)),
    enabled: Boolean(viewerId) && enabled,
    staleTime: 0,
  });
}
export function useTaskTemplatesQuery(scope: {
  viewerId: Accessor<string | undefined>;
  teamId: Accessor<string | undefined>;
  enabled: Accessor<boolean>;
}) {
  const removing = useIsMutating(() => ({
    mutationKey: ['task-template-delete', scope.viewerId()],
  }));
  return useQuery(() =>
    taskTemplatesOptions(
      scope.viewerId(),
      scope.teamId(),
      scope.enabled() && removing() === 0
    )
  );
}

export function useCreateTaskTemplate() {
  const client = useQueryClient();
  const viewerId = useUserId();
  return useMutation(() => ({
    mutationFn: (input: {
      viewerId: string;
      body: CreateTaskTemplateRequest;
    }) => {
      if (!viewerId() || viewerId() !== input.viewerId)
        throw new Error('Task template account changed');
      return Telemetry.span('task_template.create', async (span) => {
        const created = await throwOnErr(() => createTaskTemplate(input.body));
        span.setAttr('task_template.id', created.id);
        return created;
      });
    },
    onSuccess: (_created, input) => {
      fireAndForget(
        client.invalidateQueries({
          queryKey: ['task-templates', input.viewerId],
        }),
        'task-templates'
      );
    },
  }));
}

export function useUpdateTaskTemplate() {
  const client = useQueryClient();
  const viewerId = useUserId();
  return useMutation(() => ({
    mutationFn: (input: {
      viewerId: string;
      id: string;
      body: UpdateTaskTemplateRequest;
    }) => {
      if (!viewerId() || viewerId() !== input.viewerId)
        throw new Error('Task template account changed');
      return Telemetry.span('task_template.update', async (span) => {
        span.setAttr('task_template.id', input.id);
        return throwOnErr(() => updateTaskTemplate(input.id, input.body));
      });
    },
    onSuccess: (_updated, input) => {
      fireAndForget(
        client.invalidateQueries({
          queryKey: ['task-templates', input.viewerId],
        }),
        'task-templates'
      );
    },
  }));
}

export function useDeleteTaskTemplate() {
  const client = useQueryClient();
  const viewerId = useUserId();
  return useMutation(() => ({
    mutationKey: ['task-template-delete', viewerId()],
    mutationFn: (input: { viewerId: string; id: string; revision: number }) => {
      if (!viewerId() || viewerId() !== input.viewerId)
        throw new Error('Task template account changed');
      return Telemetry.span('task_template.delete', async (span) => {
        span.setAttr('task_template.id', input.id);
        return throwOnErr(() => deleteTaskTemplate(input.id, input.revision));
      });
    },
    onMutate: async (input) => {
      if (!viewerId() || viewerId() !== input.viewerId)
        throw new Error('Task template account changed');
      const filter = { queryKey: ['task-templates', input.viewerId] };
      await client.cancelQueries(filter);
      if (viewerId() !== input.viewerId)
        throw new Error('Task template account changed');
      const previous = client.getQueriesData<TaskTemplate[]>(filter);
      client.setQueriesData<TaskTemplate[]>(filter, (templates) =>
        templates?.filter((template) => template.id !== input.id)
      );
      return previous;
    },
    onError: (_error, input, previous) => {
      if (viewerId() !== input.viewerId) return;
      for (const [key, templates] of previous ?? []) {
        const index =
          templates?.findIndex((template) => template.id === input.id) ?? -1;
        const deleted = templates?.[index];
        if (!deleted) continue;
        client.setQueryData<TaskTemplate[]>(key, (current) => {
          if (!current || current.some((template) => template.id === input.id))
            return current;
          const restored = [...current];
          restored.splice(index, 0, deleted);
          return restored;
        });
      }
    },
    onSettled: (_deleted, _error, input) => {
      if (
        client.isMutating({
          mutationKey: ['task-template-delete', input.viewerId],
        }) === 1
      )
        fireAndForget(
          client.invalidateQueries({
            queryKey: ['task-templates', input.viewerId],
          }),
          'task-templates'
        );
    },
  }));
}
