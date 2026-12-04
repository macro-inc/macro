import { useFeatureFlag } from '@app/lib/analytics/posthog';
import { t } from '@app/lib/i18n';
import { EntityIcon } from '@core/component/EntityIcon';
import { toast } from '@core/component/Toast/Toast';
import { enableProjectFolders } from '@core/constant/featureFlags';
import { fireAndForget } from '@core/util/fireAndForget';
import LockSimpleIcon from '@icon/system/regular/lock-simple.svg';
import {
  type AccessInheritanceState,
  fetchAccessInheritance,
  shareItemTypeToAccessInheritanceRef,
  updateEntityAccessInheritance,
} from '@queries/share/access-inheritance';
import { refreshActiveGraphqlSoupQueries } from '@queries/soup/graphql/active-queries';
import { refreshActiveGraphqlFoldersQueries } from '@queries/storage/graphql-folders';
import { useQuery, useQueryClient } from '@tanstack/solid-query';
import { Button, cn } from '@ui';
import { createSignal, Show } from 'solid-js';
import type { ShareItemType } from './linkShare';

export type AccessInheritanceBannerViewProps = {
  state: AccessInheritanceState;
  isOwner: boolean;
  pending: boolean;
  onToggle: (nextInherit: boolean) => void;
  class?: string;
};

/** Pure view for the Share modal's parent-access inheritance banner. */
export function AccessInheritanceBannerView(
  props: AccessInheritanceBannerViewProps
) {
  const inheriting = () => props.state.inheritsParentAccess;
  const parentName = () => props.state.parentContainerName ?? undefined;
  const heading = () => {
    const parent = parentName();
    if (inheriting()) {
      return parent
        ? t('drive.accessInheritingFrom', { parent })
        : t('drive.accessInheritingGeneric');
    }
    return parent
      ? t('drive.accessRestrictedFrom', { parent })
      : t('drive.accessRestrictedGeneric');
  };
  const description = () =>
    inheriting()
      ? t('drive.accessInheritingDescription')
      : t('drive.accessRestrictedDescription');

  return (
    <div
      data-access-inheritance-banner=""
      data-inheriting={inheriting() ? 'true' : 'false'}
      class={cn(
        'flex flex-wrap items-center justify-between gap-3 rounded-xl border px-3.5 py-2.5 text-sm',
        inheriting()
          ? 'border-edge-muted bg-inset/40 text-ink'
          : 'border-warning/35 bg-warning/8 text-ink',
        props.class
      )}
    >
      <div class="flex min-w-0 flex-1 items-start gap-2.5">
        <span class="mt-0.5 flex size-4 shrink-0 items-center justify-center">
          <Show
            when={inheriting()}
            fallback={
              <LockSimpleIcon class="size-4 text-warning" aria-hidden="true" />
            }
          >
            <EntityIcon
              targetType={
                props.state.parentInitiativeId ? 'initiative' : 'project'
              }
              size="sm"
            />
          </Show>
        </span>
        <div class="flex min-w-0 flex-col gap-0.5">
          <span class="font-medium leading-snug">{heading()}</span>
          <p class="text-xs leading-snug text-ink-muted">{description()}</p>
        </div>
      </div>
      <Show when={props.isOwner}>
        <Button
          type="button"
          variant="secondary"
          size="xs"
          disabled={props.pending}
          onClick={() => props.onToggle(!inheriting())}
        >
          {inheriting()
            ? t('drive.accessRestrictButton')
            : t('drive.accessRestoreButton')}
        </Button>
      </Show>
    </div>
  );
}

/**
 * Displays and toggles whether a filed item inherits permissions from its
 * parent folder or project. Hidden for unfiled top-level items with default
 * inheritance and when `enable-project-folders` is disabled.
 */
export function AccessInheritanceBanner(props: {
  itemType: ShareItemType;
  id: string;
  open: boolean;
  isOwner: boolean;
  onChanged?: () => void;
  class?: string;
}) {
  const flag = useFeatureFlag(enableProjectFolders);
  const queryClient = useQueryClient();
  const [pending, setPending] = createSignal(false);

  const entityRef = () =>
    shareItemTypeToAccessInheritanceRef(props.itemType, props.id);
  const enabled = () =>
    props.open && !flag().loading && flag().enabled && Boolean(entityRef());

  const query = useQuery(() => {
    const ref = entityRef();
    return {
      queryKey: ['access-inheritance', ref?.type ?? '', ref?.id ?? ''] as const,
      queryFn: () => fetchAccessInheritance(ref!),
      enabled: enabled(),
      staleTime: 0,
    };
  });

  const state = () => query.data;
  const shouldShow = () => {
    const current = state();
    if (!current) return false;
    return Boolean(current.parentContainerId) || !current.inheritsParentAccess;
  };

  const handleToggle = async (nextInherit: boolean) => {
    const ref = entityRef();
    if (!ref || pending()) return;
    setPending(true);
    try {
      const updated = await updateEntityAccessInheritance(ref, nextInherit);
      queryClient.setQueryData(
        ['access-inheritance', ref.type, ref.id],
        updated
      );
      toast.success(
        nextInherit
          ? t('drive.toastAccessRestored')
          : t('drive.toastAccessRestricted')
      );
      props.onChanged?.();
      fireAndForget(
        Promise.allSettled([
          refreshActiveGraphqlSoupQueries(),
          refreshActiveGraphqlFoldersQueries(),
        ]),
        'access-inheritance'
      );
    } catch {
      toast.failure(t('drive.toastAccessInheritanceFailed'));
    } finally {
      setPending(false);
    }
  };

  return (
    <Show when={enabled() && shouldShow() ? state() : undefined}>
      {(current) => (
        <AccessInheritanceBannerView
          state={current()}
          isOwner={props.isOwner}
          pending={pending()}
          onToggle={(next) =>
            fireAndForget(handleToggle(next), 'access-inheritance')
          }
          class={props.class}
        />
      )}
    </Show>
  );
}
