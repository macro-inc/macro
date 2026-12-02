export function focusConversationRow(
  container: HTMLElement | undefined,
  conversationId: string | undefined
) {
  if (!container || !conversationId) return;
  const row = [
    ...container.querySelectorAll<HTMLElement>('[data-agent-session-row]'),
  ].find((element) => element.dataset.agentSessionRow === conversationId);
  row?.querySelector('button')?.focus({ preventScroll: true });
}
