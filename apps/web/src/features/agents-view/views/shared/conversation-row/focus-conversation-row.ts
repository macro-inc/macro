export function focusConversationRow(
  container: HTMLElement | undefined,
  conversationId: string | undefined
) {
  if (!container) return;
  const rows = [
    ...container.querySelectorAll<HTMLElement>('[data-agent-session-row]'),
  ];
  // The row can be gone (deleted) or in a collapsed section; the list then
  // keeps the keyboard on its first row.
  const row =
    rows.find(
      (element) => element.dataset.agentSessionRow === conversationId
    ) ?? rows[0];
  row?.querySelector('button')?.focus({ preventScroll: true });
}
