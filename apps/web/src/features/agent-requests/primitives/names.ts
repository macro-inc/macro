import { t } from '@app/lib/i18n';

/** "Waiting for Dana" (and others): who the agent asked, for viewers who can't answer. */
export function waitingForText(
  addressedTo: readonly string[],
  displayName: (userId: string) => string
): string {
  const [first, ...others] = addressedTo;
  if (!first) return t('agentRequests.waitingForOwner');
  const name = displayName(first);
  if (others.length === 0) return t('agentRequests.waitingFor', { name });
  return t('agentRequests.waitingForMany', { name, count: others.length });
}

/** Who answered, by name, or "Someone" when the state doesn't say. */
export function answeredByText(
  by: string | null,
  displayName: (userId: string) => string
): string {
  return by ? displayName(by) : t('agentRequests.someone');
}
