import type { CatalogModelOption } from '@core/component/AI/component/input/modelCatalog';
import { MODEL_PRETTYNAME, PAID_MODELS } from '@core/component/AI/constant';

/**
 * Macro's own catalog as a free user should see it: the server lists only the
 * models the plan may run, so the paid models it left out are added back
 * locked, where choosing one opens the paywall instead of looking like Macro
 * offers nothing else. A paid plan, and a catalog that has not loaded, are
 * returned unchanged.
 */
export function withPlanLockedModels(
  options: CatalogModelOption[],
  hasPaidAccess: boolean
): CatalogModelOption[] {
  if (hasPaidAccess || options.length === 0) return options;
  const listed = new Set(options.map((option) => option.id));
  const locked = PAID_MODELS.filter((id) => !listed.has(id)).map((id) => ({
    id,
    label: MODEL_PRETTYNAME[id],
    locked: true,
  }));
  return locked.length === 0 ? options : [...options, ...locked];
}
