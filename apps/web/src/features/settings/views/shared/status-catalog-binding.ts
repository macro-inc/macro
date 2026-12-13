import { t } from '@app/lib/i18n';
import { SYSTEM_PROPERTY_IDS } from '@property';
import { usePropertyOptionsQuery } from '@queries/properties/options';
import { saveStatusCatalog } from '@queries/properties/status-options';
import type { PropertyOption } from '@service-properties/generated/schemas/propertyOption';
import type { TaskCompletionSettings } from '@service-properties/generated/schemas/taskCompletionSettings';
import { type Accessor, createMemo } from 'solid-js';
import {
  catalogOptions,
  draftFromOptions,
  type StatusDraft,
} from '../../core/status-editor';
import type {
  StatusCatalogAdapter,
  StatusCatalogBinding,
} from '../../primitives/status-catalog-adapter';

const ownedBy = (
  options: readonly PropertyOption[],
  owner: { scope: 'user' } | { scope: 'team'; teamId: string }
) =>
  catalogOptions(options, (option) =>
    owner.scope === 'user'
      ? option.owner?.scope === 'user'
      : option.owner?.scope === 'team' && option.owner.team_id === owner.teamId
  );

/**
 * The status settings page over the Status property's options and the
 * `/properties/status_options` writes. The only file of the page that knows
 * that API; re-wire here. `team` is the caller's team from the task settings
 * read, which also says whether they may edit the team's catalog.
 */
export function useStatusCatalogAdapter(
  team: Accessor<TaskCompletionSettings | null | undefined>
): StatusCatalogAdapter {
  const options = usePropertyOptionsQuery(() => SYSTEM_PROPERTY_IDS.STATUS);
  const teamId = () => team()?.team_id ?? undefined;

  const binding = (
    saved: Accessor<StatusDraft | undefined>,
    canEdit: Accessor<boolean>,
    catalogTeamId: Accessor<string | undefined>
  ): StatusCatalogBinding => ({
    loading: () => options.isPlaceholderData,
    failed: () => options.isError && !answered(),
    retry: () => options.refetch(),
    saved,
    canEdit,
    save: (changes) =>
      saveStatusCatalog(
        { teamId: catalogTeamId() ?? null },
        {
          ...changes,
          created: changes.created.map((status) => ({
            id: status.id,
            name: status.label,
            group: status.category,
            color: status.color,
          })),
        }
      ),
  });

  // Status always has its built-ins, so an empty list is no answer yet. A
  // failed refetch keeps the list it had on screen.
  const answered = () => options.data.length > 0;
  const personal = binding(
    createMemo(() =>
      answered()
        ? draftFromOptions(ownedBy(options.data, { scope: 'user' }))
        : undefined
    ),
    () => true,
    () => undefined
  );
  const teamCatalog = binding(
    createMemo(() => {
      const id = teamId();
      if (!answered() || !id) return undefined;
      return draftFromOptions(
        ownedBy(options.data, { scope: 'team', teamId: id })
      );
    }),
    () => team()?.can_edit ?? false,
    teamId
  );

  return {
    team: createMemo(
      () => {
        const id = teamId();
        if (!id) return undefined;
        return { id, name: team()?.team_name ?? t('settingsTasks.team') };
      },
      undefined,
      { equals: (a, b) => a?.id === b?.id && a?.name === b?.name }
    ),
    catalog: (target) => (target === 'team' ? teamCatalog : personal),
  };
}
