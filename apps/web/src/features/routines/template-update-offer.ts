import { useFeatureFlag } from '@app/lib/analytics/posthog';
import { t } from '@app/lib/i18n';
import { toast } from '@core/component/Toast/Toast';
import { enableRoutineSharing } from '@core/constant/featureFlags';
import type { RoutineTemplateUpdate } from '@service-scheduled-action/generated/schemas';
import type { Accessor } from 'solid-js';
import {
  useIgnoreTemplateUpdateMutation,
  useTemplateUpdateQuery,
} from './queries/template-update';

/**
 * The update offered to a routine's owner when the template it was made from
 * has a newer version, and Ignore. None while sharing is off, for anyone but
 * the owner of a routine made from a template, or when the read fails.
 * Ignoring hides it at once, and a refused ignore brings it back with a toast.
 */
export function createTemplateUpdateOffer(
  scheduleId: Accessor<string>,
  routine: Accessor<{ ownerId: string; templateId?: string } | undefined>,
  userId: Accessor<string | undefined>
) {
  const sharing = useFeatureFlag(enableRoutineSharing);
  const query = useTemplateUpdateQuery(scheduleId, () => {
    const current = routine();
    return Boolean(
      sharing().enabled && current?.templateId && current.ownerId === userId()
    );
  });
  const ignore = useIgnoreTemplateUpdateMutation({
    onError: () => toast.failure(t('routineTemplates.ignoreFailed')),
  });
  return {
    update: (): RoutineTemplateUpdate | undefined => {
      if (!sharing().enabled || query.isPending || query.isError) return;
      const current = routine();
      if (current?.ownerId !== userId()) return;
      return query.data ?? undefined;
    },
    ignore: (update: RoutineTemplateUpdate) =>
      ignore.mutate({
        scheduleId: scheduleId(),
        templateId: update.template.id,
        version: update.template.version,
      }),
  };
}
