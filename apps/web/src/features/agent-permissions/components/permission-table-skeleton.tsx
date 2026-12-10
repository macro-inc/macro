import { t } from '@app/lib/i18n';
import { Skeleton } from '@ui/components/Skeleton';
import { For } from 'solid-js';

/** The table's four action rows while the policy and catalog load. */
export function PermissionTableSkeleton() {
  return (
    <Skeleton.Root label={t('agentPermissions.loading')}>
      <div class="flex flex-col">
        <For each={[0, 1, 2, 3]}>
          {() => (
            <div class="flex h-12 items-center justify-between gap-3 border-b border-edge-muted last:border-b-0">
              <Skeleton.Line size="sm" width={96} />
              <Skeleton.Box radius="full" class="h-8 w-44" />
            </div>
          )}
        </For>
      </div>
    </Skeleton.Root>
  );
}
