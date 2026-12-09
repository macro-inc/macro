function isAutomatedMailboxName(name: string): boolean {
  return (
    /^(?:notifications|mailer-daemon|postmaster|bounce)(?:[+._-]|$)/i.test(
      name
    ) || /(?:no[._-]?reply|do[._-]?not[._-]?reply)/i.test(name)
  );
}

/** Suggest people, not automated mailboxes. Explicitly typed addresses stay valid. */
export function isAutomatedAddress(email: string): boolean {
  const at = email.indexOf('@');
  const local = at < 0 ? email : email.slice(0, at);
  const domain = at < 0 ? '' : email.slice(at + 1);
  // A subdomain label counts like a local part (`noreply.example.com`); the
  // last two labels never do, so a company named like a marker keeps its people.
  return (
    isAutomatedMailboxName(local) ||
    domain.split('.').slice(0, -2).some(isAutomatedMailboxName)
  );
}

/** Automated mailboxes stay hidden from suggestions unless their full address is typed. */
export function isSuggestedAddress(email: string, query: string): boolean {
  if (!isAutomatedAddress(email)) return true;
  return (
    query
      .trim()
      .toLowerCase()
      .replace(/^macro\|/, '') === email.toLowerCase()
  );
}
