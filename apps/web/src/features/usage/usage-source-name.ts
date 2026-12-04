import { getDisplayName, tryMacroId } from '@core/user';
import { thrownResultErrorHasCode } from '@core/util/result';
import { useAgentSessionMentionPreview } from '@queries/agent-session/mentions';
import { queryReadyGate } from '@queries/gate';
import type { Accessor } from 'solid-js';
import { match } from 'ts-pattern';
import { useRoutineQuery } from '../routines/queries/routines';
import type { UsageSource } from './core/usage';

/**
 * The app's names for usage sources: a routine's name, an agent session's
 * name, an agent teammate's display name. Call while creating a component:
 * routines and sessions subscribe to their queries.
 */
export function useUsageSourceName(source: UsageSource): Accessor<string> {
  return match(source.kind)
    .with('routine', () => useRoutineName(source.id))
    .with('agent_session', () => useAgentSessionName(source.id))
    .with('agent_teammate', () => () => {
      const name = getDisplayName(tryMacroId(source.id));
      return name || 'Agent teammate';
    })
    .exhaustive();
}

function useRoutineName(id: string): Accessor<string> {
  const routine = useRoutineQuery(() => id);
  return () => {
    if (queryReadyGate(routine)) return routine.data.name;
    // Only the owner can read a routine, so a refusal means it was deleted.
    const refused =
      routine.isError &&
      ['UNAUTHORIZED', 'FORBIDDEN', 'NOT_FOUND'].some((code) =>
        thrownResultErrorHasCode(routine.error, code)
      );
    return refused ? 'Deleted routine' : 'Routine';
  };
}

function useAgentSessionName(id: string): Accessor<string> {
  const preview = useAgentSessionMentionPreview(
    () => id,
    () => true
  );
  return () => {
    const current = preview.isSuccess ? preview.data : undefined;
    if (current?.access === 'no_access') return 'Private agent session';
    if (current?.access === 'does_not_exist') return 'Deleted agent session';
    return current?.access === 'access'
      ? current.data.name || 'Agent session'
      : 'Agent session';
  };
}
