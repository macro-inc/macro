import type { CatalogModelOption } from '@core/component/AI/component/input/modelCatalog';
import { FREE_MODELS, PAID_MODELS } from '@core/component/AI/constant';
import { modelLabel } from '@core/component/AI/constant/model-label';

/**
 * Macro's own catalog as a free user should see it: the server lists only the
 * models the plan may run, so the paid models it left out are added back
 * locked, where choosing one opens the paywall instead of looking like Macro
 * offers nothing else. A paid plan, a catalog that has not loaded, and one
 * that lists anything beyond the free tier (an agent on its own provider key,
 * which the plan doesn't limit) are returned unchanged.
 */
export function withPlanLockedModels(
  options: CatalogModelOption[],
  hasPaidAccess: boolean
): CatalogModelOption[] {
  if (hasPaidAccess || options.length === 0) return options;
  const freeTierOnly = options.every((option) =>
    FREE_MODELS.some((id) => id === option.id)
  );
  if (!freeTierOnly) return options;
  const listed = new Set(options.map((option) => option.id));
  const locked = PAID_MODELS.filter((id) => !listed.has(id)).map((id) => ({
    id,
    label: modelLabel(id),
    locked: true,
  }));
  return locked.length === 0 ? options : [...options, ...locked];
}
