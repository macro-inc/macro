
/**
 * Whether mail from `address` is from one of `senders`, a comma-separated
 * list: an address itself, or any address at a domain or its subdomains.
 */
function fromSenders(address: string | undefined, senders: string): boolean {
  const from = String(address ?? '').trim().toLowerCase();
  const at = from.lastIndexOf('@');
  const domain = at < 0 ? '' : from.slice(at + 1);
  return senders
    .split(',')
    .map((sender) => sender.trim().toLowerCase())
    .filter((sender) => sender !== '')
    .some((sender) =>
      sender.includes('@')
        ? sender === from
        : domain !== '' && (domain === sender || domain.endsWith(`.${sender}`)),
    );
}
