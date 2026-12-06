import type {
  EntityPropertyWithDefinition,
  SetPropertyValue,
} from '../../../generated/properties/types.gen';
import type { MacroClient } from '../../utils/client';
import { Agent } from './agent';

/**
 * The system Agent property on tasks and initiatives: one in-app agent that
 * works on the item by itself. Mirrors `SystemPropertyKey::Agent` in the
 * backend's `system_properties` crate.
 */
export const AGENT_PROPERTY_ID = '00000001-0000-0000-0000-000000000017';

/** Prefix of an agent's principal in user references. */
const BOT_PREFIX = 'bot|';

/** The Agent property value naming `agent`. */
export function agentValue(agent: Agent) {
  return {
    type: 'entity_reference' as const,
    reference: { entity_id: `${BOT_PREFIX}${agent.id}`, entity_type: 'USER' },
  } satisfies SetPropertyValue;
}

/** The agent an Agent property value names, if any. */
export function agentIn(
  client: MacroClient,
  properties: EntityPropertyWithDefinition[],
): Agent | undefined {
  const value = properties.find(
    (p) => p.definition.id === AGENT_PROPERTY_ID,
  )?.value;
  if (value?.type !== 'EntityReference') return undefined;
  const id = value.value[0]?.entity_id;
  if (!id?.startsWith(BOT_PREFIX)) return undefined;
  return Agent.byId(client, id.slice(BOT_PREFIX.length));
}
