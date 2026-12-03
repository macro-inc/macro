import { createQueryKeys } from '@lukemorales/query-key-factory';

export const teamAgentKeys = createQueryKeys('team-agents', {
  list: (teamId: string) => [teamId],
  voices: (teamId: string) => [teamId],
  voiceSample: (teamId: string, model: string) => [teamId, model],
  voice: (teamId: string, userId: string) => [teamId, userId],
  mailbox: (userId: string) => [userId],
  mail: (userId: string) => [userId],
  mailMessage: (userId: string, messageId: string) => [userId, messageId],
  costs: (userId: string, month: string) => [userId, month],
  browserNetwork: (userId: string) => [userId],
});
