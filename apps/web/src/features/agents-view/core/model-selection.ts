import {
  buildModelCatalog,
  type CatalogModelOption,
  matchesModelQuery,
} from '@core/component/AI/component/input/modelCatalog';
import {
  channelChoices,
  channelRef,
  latestInChannel,
  type ModelChannel,
  parseSelection,
} from '@core/component/AI/constant/model-channels';
import {
  type ModelSpeed,
  nativeSpeeds,
} from '@core/component/AI/constant/speed';
import type { RosterAgent } from './roster';

/** A row that follows a channel: the latest model's name and logo, the channel's id. */
function channelRow(
  channel: ModelChannel,
  latest: CatalogModelOption
): CatalogModelOption {
  return { ...latest, id: channelRef(channel.id), resolved: latest.id };
}

/**
 * The row a saved selection shows as: a channel's row while the catalog has
 * a member of it, or the pinned model's own row.
 */
export function selectionRow(
  selection: string,
  options: readonly CatalogModelOption[]
): CatalogModelOption | undefined {
  const parsed = parseSelection(selection);
  if (parsed?.kind === 'model')
    return options.find((option) => option.id === parsed.id);
  if (!parsed) return undefined;
  const latest = latestInChannel(parsed.channel.id, options);
  return latest ? channelRow(parsed.channel, latest) : undefined;
}

export function modelSelection(
  options: CatalogModelOption[],
  agents: RosterAgent[],
  query: string,
  includeSuggested = false
) {
  const search = query.trim().toLocaleLowerCase();
  const catalog = buildModelCatalog(options, true);
  // Suggested follows channels; All models lists every concrete release, so
  // picking one there pins it.
  const auto = catalog.frontier.find((option) => /^auto$/i.test(option.label));
  const channels = channelChoices(options).map(({ channel, latest }) =>
    channelRow(channel, latest)
  );
  const suggested = [...(auto ? [auto] : []), ...channels];
  const suggestedIds = new Set(suggested.map((option) => option.id));
  const allProviders = catalog.providers
    .map((provider) => ({
      ...provider,
      options: provider.options.filter(
        (option) =>
          (includeSuggested || !suggestedIds.has(option.id)) &&
          matchesModelQuery(option, search)
      ),
    }))
    .filter((provider) => provider.options.length > 0);
  const allModels = allProviders.flatMap((provider) => provider.options);
  const autoOption = allModels.find(
    (option) => option.id.toLowerCase() === 'auto'
  );
  return {
    suggested: (search ? options : suggested).filter((option) =>
      matchesModelQuery(option, search)
    ),
    auto: autoOption,
    /** The channel rows the query matches, which a search lists first. */
    channels: channels.filter((option) => matchesModelQuery(option, search)),
    // Keep Auto searchable while presenting it outside every provider group.
    allProviders: allProviders
      .map((provider) => ({
        ...provider,
        options: provider.options.filter((option) => option !== autoOption),
      }))
      .filter((provider) => provider.options.length > 0),
    allModels,
    agents: agents.filter((agent) =>
      agent.name.toLocaleLowerCase().includes(search)
    ),
  };
}

const SPEED_TIER_ORDER = { standard: 0, fast: 1, ultrafast: 2 };
/** Display tiers are distinct from the wire values, especially priority (OpenAI Fast). */
export function speedChoices(values: readonly string[]) {
  const offered = nativeSpeeds(values);
  if (!offered) return [];
  const tiers: {
    value: ModelSpeed;
    tier: 'standard' | 'fast' | 'ultrafast';
  }[] = [];
  for (const value of offered) {
    const tier =
      value === 'standard'
        ? 'standard'
        : value === 'ultrafast'
          ? 'ultrafast'
          : 'fast';
    if (tiers.some((choice) => choice.tier === tier)) continue;
    tiers.push({ value, tier });
  }
  return tiers.sort(
    (a, b) => SPEED_TIER_ORDER[a.tier] - SPEED_TIER_ORDER[b.tier]
  );
}

export function speedTier(value: string | undefined) {
  return value === 'ultrafast'
    ? 'ultrafast'
    : value === 'priority' || value === 'fast'
      ? 'fast'
      : 'standard';
}

/** Only the currently advertised options enable configuration rows. */
export function selectorOptions(state: {
  modelCount: number;
  customAgent: boolean;
  effortCount: number;
  speedValues: readonly string[];
}) {
  return {
    model: state.customAgent && state.modelCount > 1,
    effort: state.effortCount > 1,
    speed: speedChoices(state.speedValues).length > 1,
  };
}

export function hasSelectorOptions(
  options: ReturnType<typeof selectorOptions>
) {
  return options.model || options.effort || options.speed;
}
