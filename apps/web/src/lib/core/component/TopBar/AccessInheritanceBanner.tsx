import { useFeatureFlag } from '@app/lib/analytics/posthog';
import { t } from '@app/lib/i18n';
import { toast } from '@core/component/Toast/Toast';
import { enableProjectFolders } from '@core/constant/featureFlags';
import { fireAndForget } from '@core/util/fireAndForget';
import LockSimpleIcon from '@icon/system/regular/lock-simple.svg';
import TreeStructureIcon from '@icon/system/regular/tree-structure.svg';
import {
  type AccessInheritanceState,
  accessInheritanceQueryKey,
  accessInheritanceQueryOptions,
  shareItemTypeToAccessInheritanceRef,
  updateEntityAccessInheritance,
} from '@queries/share/access-inheritance';
import { refreshActiveGraphqlSoupQueries } from '@queries/soup/graphql/active-queries';
import { refreshActiveGraphqlFoldersQueries } from '@queries/storage/graphql-folders';
import { useQuery, useQueryClient } from '@tanstack/solid-query';
import { Button, cn } from '@ui';
import { createSignal, Show } from 'solid-js';
import type { ShareItemType } from './linkShare';

/**
 * Whether the Share modal shows the card: for a filed item, or for one with
 * custom access whose parent is gone or hidden from the viewer.
 */
export function showsAccessInheritanceCard(
  state: AccessInheritanceState | undefined
): boolean {
  if (!state) return false;
  return Boolean(state.parentContainerId) || !state.inheritsParentAccess;
}

export type AccessInheritanceBannerViewProps = {
  state: AccessInheritanceState;
  /** Whether to offer Stop inheriting / Restore inheritance. */
  canChange: boolean;
  pending: boolean;
  onToggle: (nextInherit: boolean) => void;
  class?: string;
};

/**
 * The Share modal's parent-access card: what access applies now, and what
 * stopping or restoring inheritance would change.
 */
export function AccessInheritanceBannerView(
  props: AccessInheritanceBannerViewProps
) {
  const inheriting = () => props.state.inheritsParentAccess;
  const parent = () => props.state.parentContainerName ?? undefined;

  const title = () => {
    if (!inheriting()) return t('drive.accessCustomTitle');
    const name = parent();
    return name
      ? t('drive.accessInheritingFrom', { parent: name })
      : t('drive.accessInheritingGeneric');
  };
  const effect = () => {
    const name = parent();
    if (inheriting()) {
      return name
        ? t('drive.accessInheritingEffectFrom', { parent: name })
        : t('drive.accessInheritingEffectGeneric');
    }
    return name
      ? t('drive.accessCustomEffectFrom', { parent: name })
      : t('drive.accessCustomEffect');
  };
  const consequence = () => {
    if (!props.canChange) return t('drive.accessOwnerOnly');
    const name = parent();
    if (inheriting()) {
      return name
        ? t('drive.accessStopHintFrom', { parent: name })
        : t('drive.accessStopHintGeneric');
    }
    return name
      ? t('drive.accessRestoreHintFrom', { parent: name })
      : t('drive.accessRestoreHintGeneric');
  };

  return (
    <div
      role="group"
      aria-label={t('drive.accessInheritanceTitle')}
      data-access-inheritance-banner=""
      data-inheriting={inheriting() ? 'true' : 'false'}
      class={cn('flex flex-col gap-3 text-sm text-ink', props.class)}
    >
      <div class="flex items-start gap-3" aria-live="polite">
        <span class="flex size-8 shrink-0 items-center justify-center rounded-lg bg-inset text-ink-muted">
          <Show
            when={inheriting()}
            fallback={<LockSimpleIcon class="size-4" aria-hidden="true" />}
          >
            <TreeStructureIcon class="size-4" aria-hidden="true" />
          </Show>
        </span>
        <div class="flex min-w-0 flex-1 flex-col gap-0.5">
          <span class="font-medium leading-snug">{title()}</span>
          <p class="text-xs leading-snug text-ink-muted">{effect()}</p>
        </div>
      </div>
      <div class="flex flex-wrap items-center justify-between gap-x-3 gap-y-2 border-t border-edge-muted pt-3">
        <p class="min-w-0 flex-1 text-xs leading-snug text-ink-muted">
          {consequence()}
        </p>
        <Show when={props.canChange}>
          <Button
            type="button"
            variant="secondary"
            size="xs"
            loading={props.pending}
            onClick={() => props.onToggle(!inheriting())}
          >
            {inheriting()
              ? t('drive.accessStopButton')
              : t('drive.accessRestoreButton')}
          </Button>
        </Show>
      </div>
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
  /** Whether to offer the toggle; the Share modal offers it to the item's owner. */
  canChange: boolean;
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

  const query = useQuery(() =>
    accessInheritanceQueryOptions(entityRef(), enabled())
  );

  const state = () => query.data;

  const handleToggle = async (nextInherit: boolean) => {
    const ref = entityRef();
    if (!ref || pending()) return;
    setPending(true);
    try {
      const updated = await updateEntityAccessInheritance(ref, nextInherit);
      queryClient.setQueryData(accessInheritanceQueryKey(ref), updated);
      // The card shows the new state. Restoring with no visible parent hides
      // the card, so only then say it worked.
      if (!showsAccessInheritanceCard(updated))
        toast.success(t('drive.accessRestoredToast'));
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
    <Show
      when={
        enabled() && showsAccessInheritanceCard(state()) ? state() : undefined
      }
    >
      {(current) => (
        <AccessInheritanceBannerView
          state={current()}
          canChange={props.canChange}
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
