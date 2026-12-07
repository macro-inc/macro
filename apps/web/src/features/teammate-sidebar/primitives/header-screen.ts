import { useDmScreenHarnessId } from '@app/features/agent-screen/dm-screen-button';
import type { Accessor } from 'solid-js';
import { useTeammateSidebar } from '../context/teammate-sidebar';

/**
 * The computer a DM header's Screen button offers: the other participant's
 * (`useDmScreenHarnessId`), except in an agent teammate's DM, whose computer
 * is its sidebar's Computer pane instead.
 */
export function useHeaderScreenHarnessId(
  channelId: string
): Accessor<string | undefined> {
  const dmScreenHarnessId = useDmScreenHarnessId(channelId);
  const teammateSidebar = useTeammateSidebar();
  return () => (teammateSidebar?.teammate() ? undefined : dmScreenHarnessId());
}
