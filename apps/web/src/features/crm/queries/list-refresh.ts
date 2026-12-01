const NIL_UUID = '00000000-0000-0000-0000-000000000000';

/** A leaf `{ l: { [field]: value } }`, or undefined for any other node. */
function literal(node: object): Record<string, unknown> | undefined {
  return 'l' in node && typeof node.l === 'object' && node.l !== null
    ? (node.l as Record<string, unknown>)
    : undefined;
}

/** Contacts: a nil ID on an `And` path from the root matches no contact. */
function excludesCrmContacts(filter: unknown): boolean {
  if (typeof filter !== 'object' || filter === null) return false;
  if ('&' in filter && Array.isArray(filter['&']))
    return filter['&'].some(excludesCrmContacts);
  return literal(filter)?.id === NIL_UUID;
}

/** Companies, as the server reads them (`item_filter_index` `crm.rs`
 * `companies_requested`): it collects the IDs under `And` and `Or` and skips
 * companies only when they are all nil and the filter does not ask for
 * hidden ones. A filter it cannot read lists companies. */
function excludesCrmCompanies(filter: unknown): boolean {
  const ids: unknown[] = [];
  let hidden = false;
  const read = (node: unknown, underOr: boolean): boolean => {
    if (typeof node !== 'object' || node === null) return false;
    if ('&' in node && Array.isArray(node['&']))
      return !underOr && node['&'].every((child) => read(child, false));
    if ('|' in node && Array.isArray(node['|']))
      return node['|'].every((child) => read(child, true));
    const leaf = literal(node);
    if (leaf && 'id' in leaf) {
      ids.push(leaf.id);
      return true;
    }
    if (!underOr && leaf && typeof leaf.hidden === 'boolean') {
      hidden ||= leaf.hidden;
      return true;
    }
    return false;
  };
  return (
    read(filter, false) &&
    !hidden &&
    ids.length > 0 &&
    ids.every((id) => id === NIL_UUID)
  );
}

export function listCanIncludeCrm(body: unknown): boolean {
  return listCanIncludeCrmCompanies(body) || listCanIncludeCrmContacts(body);
}

/** Companies are in a general Soup list unless its company filter leaves them out. */
export function listCanIncludeCrmCompanies(body: unknown): boolean {
  return (
    typeof body === 'object' &&
    body !== null &&
    !('ccf' in body && excludesCrmCompanies(body.ccf))
  );
}

/** A CRM email list (a company's or contact's mail) or CRM activity, which
 * show mail by the company's email policy. */
export function listReadsCrmEmail(body: unknown): boolean {
  return (
    typeof body === 'object' &&
    body !== null &&
    ('ecd' in body || 'eca' in body || 'crma' in body)
  );
}

/** Contacts are an explicit Soup target; an absent or excluded target cannot change. */
export function listCanIncludeCrmContacts(body: unknown): boolean {
  return (
    typeof body === 'object' &&
    body !== null &&
    'crmf' in body &&
    body.crmf != null &&
    !excludesCrmContacts(body.crmf)
  );
}
