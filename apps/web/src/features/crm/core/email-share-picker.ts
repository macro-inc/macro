import type { EmailRuleSet } from './email-policy';

/** Picker groups in display order; `added` holds what the person typed or saved outside the read. */
export const SHARE_GROUPS = [
  'added',
  'two_way',
  'they_wrote',
  'you_wrote',
  'automated',
] as const;

export type ShareGroup = (typeof SHARE_GROUPS)[number];

export type SharePerson = {
  email: string;
  name?: string;
  lastInteraction?: string;
};

export type ShareCompany = {
  domain: string;
  group: ShareGroup;
  lastInteraction?: string;
  people: SharePerson[];
  totalPeople: number;
};

export type ShareSelection = {
  domains: readonly string[];
  addresses: readonly string[];
};

type Rule = EmailRuleSet['include'][number];

/** A person Mail's correspondent search found. */
export type MailCorrespondent = { email: string; name?: string | null };

/** The correspondents read, as far as the picker uses it. */
export type CorrespondentsRead = {
  domains: readonly {
    domain: string;
    group: Exclude<ShareGroup, 'added'>;
    last_interaction: string;
    people: readonly {
      email: string;
      name?: string | null;
      last_interaction: string;
    }[];
    total_people: number;
  }[];
  /** Absent from a service older than the field: then no address counts as a colleague's. */
  internal_domains?: readonly string[];
};

/** A saved rule set as the picker reads it: rules of any other kind are kept as they are. */
export type SavedShareRules = {
  domains: readonly string[];
  addresses: readonly string[];
  kept: Rule[];
};

export function savedShareRules(
  rules: EmailRuleSet | null | undefined
): SavedShareRules {
  const domains = new Set<string>();
  const addresses = new Set<string>();
  const kept: Rule[] = [];
  for (const rule of rules?.include ?? []) {
    if (rule.kind === 'domain') domains.add(rule.domain.toLowerCase());
    else if (rule.kind === 'address') addresses.add(rule.address.toLowerCase());
    else kept.push(rule);
  }
  return { domains: [...domains], addresses: [...addresses], kept };
}

/** Whether the saved rules name any domain or address, the rules the picker shows. */
export function hasShareTargets(saved: SavedShareRules): boolean {
  return saved.domains.length + saved.addresses.length > 0;
}

export function domainOf(address: string): string {
  return address.slice(address.lastIndexOf('@') + 1);
}

/** Whether a domain rule for `parent` matches `domain`: the same domain or a subdomain. */
export function atOrUnder(domain: string, parent: string): boolean {
  return domain === parent || domain.endsWith(`.${parent}`);
}

/**
 * An address at or under the mailbox's own domain or another team mailbox's:
 * a colleague, whom the read leaves out and a mail search must not offer.
 */
export function isColleagueAddress(
  address: string,
  read: CorrespondentsRead | undefined
): boolean {
  return colleagueDomain(address, read) !== undefined;
}

/**
 * The domain the read calls internal that an address or domain names
 * colleagues at: at or under it, or, for a domain, a parent a rule for it
 * would cover. The server refuses such a rule too.
 */
export function colleagueDomain(
  entry: string,
  read: CorrespondentsRead | undefined
): string | undefined {
  const value = entry.toLowerCase();
  const domain = domainOf(value);
  const above = !value.includes('@');
  return (read?.internal_domains ?? []).find(
    (internal) =>
      atOrUnder(domain, internal) || (above && atOrUnder(internal, domain))
  );
}

/** The ticked domain that already covers `domain` or an address there, other than itself. */
export function coveringDomain(
  selection: ShareSelection,
  target: string
): string | undefined {
  const domain = target.includes('@') ? domainOf(target) : target;
  for (const ticked of selection.domains)
    if (ticked !== target && atOrUnder(domain, ticked)) return ticked;
  return undefined;
}

export function shareCompanies(
  read: CorrespondentsRead | undefined
): ShareCompany[] {
  return (read?.domains ?? []).map((domain) => ({
    domain: domain.domain,
    group: domain.group,
    lastInteraction: domain.last_interaction,
    people: domain.people.map((person) => ({
      email: person.email,
      name: person.name?.trim() || undefined,
      lastInteraction: person.last_interaction,
    })),
    totalPeople: domain.total_people,
  }));
}

/**
 * Every listed company, plus a row under Added for each domain or address the
 * list doesn't show, so whatever is ticked can be seen and unticked. An
 * address at a listed company joins that company's people.
 */
export function withShareTargets(
  companies: readonly ShareCompany[],
  domains: Iterable<string>,
  addresses: Iterable<string>
): ShareCompany[] {
  const listed = [...companies];
  const added: ShareCompany[] = [];
  const addedRow = (domain: string) =>
    added.find((company) => company.domain === domain);
  const listedAt = (domain: string) =>
    listed.findIndex((company) => company.domain === domain);
  for (const domain of domains)
    if (listedAt(domain) < 0 && !addedRow(domain))
      added.push({ domain, group: 'added', people: [], totalPeople: 0 });
  for (const email of addresses) {
    const domain = domainOf(email);
    const at = listedAt(domain);
    const company = at < 0 ? addedRow(domain) : listed[at];
    if (company?.people.some((person) => person.email === email)) continue;
    const people = [...(company?.people ?? []), { email }];
    // The read may already count this person among the ones it doesn't list.
    const next: ShareCompany = {
      domain,
      group: company?.group ?? 'added',
      lastInteraction: company?.lastInteraction,
      people,
      totalPeople: Math.max(company?.totalPeople ?? 0, people.length),
    };
    if (at >= 0) listed[at] = next;
    else if (company) added[added.indexOf(company)] = next;
    else added.push(next);
  }
  return [...added, ...listed];
}

/**
 * `next`, with each company equal to the one of its domain in `previous`
 * replaced by that object, so rows that didn't change keep their identity.
 */
export function keepCompanyIdentity(
  previous: readonly ShareCompany[] | undefined,
  next: ShareCompany[]
): ShareCompany[] {
  if (!previous) return next;
  const before = new Map(previous.map((company) => [company.domain, company]));
  return next.map((company) => {
    const old = before.get(company.domain);
    return old && sameCompany(old, company) ? old : company;
  });
}

function sameCompany(a: ShareCompany, b: ShareCompany) {
  return (
    a.group === b.group &&
    a.lastInteraction === b.lastInteraction &&
    a.totalPeople === b.totalPeople &&
    a.people.length === b.people.length &&
    a.people.every((person, index) => {
      const other = b.people[index];
      return (
        person.email === other.email &&
        person.name === other.name &&
        person.lastInteraction === other.lastInteraction
      );
    })
  );
}

/**
 * Whether a failed rule check refused the rule. The policy client words a
 * refusal with the server's message; a status it has no words for (429, a
 * 5xx) keeps the transport's `HTTP error! status: N`, which says nothing
 * about the rule.
 */
export function ruleRefused(
  errors: readonly { code: string; message: string }[]
): boolean {
  return errors.some((error) => {
    if (error.code !== 'HTTP_ERROR') return false;
    const status = Number(
      error.message.match(/^HTTP error! status: (\d+)/)?.[1]
    );
    return !status || (status < 500 && status !== 429);
  });
}

/** Ticked when the picker opens: the saved rules, or every two-way company. */
export function initialShareSelection(
  companies: readonly ShareCompany[],
  saved: SavedShareRules | undefined
): ShareSelection {
  if (saved) return { domains: saved.domains, addresses: saved.addresses };
  return {
    domains: companies
      .filter((company) => company.group === 'two_way')
      .map((company) => company.domain),
    addresses: [],
  };
}

function toggled(
  current: readonly string[],
  values: Iterable<string>,
  on: boolean
): readonly string[] {
  const changes = new Set(values);
  if (!on) return current.filter((value) => !changes.has(value));
  const next = new Set(current);
  for (const value of changes) next.add(value);
  return next.size === current.length ? current : [...next];
}

export function withCompanies(
  selection: ShareSelection,
  domains: Iterable<string>,
  on: boolean
): ShareSelection {
  return { ...selection, domains: toggled(selection.domains, domains, on) };
}

export function withPeople(
  selection: ShareSelection,
  addresses: Iterable<string>,
  on: boolean
): ShareSelection {
  return {
    ...selection,
    addresses: toggled(selection.addresses, addresses, on),
  };
}

export type ShareCheck = 'checked' | 'mixed' | 'unchecked';

export function companyCheck(
  selection: ShareSelection,
  company: ShareCompany
): ShareCheck {
  if (
    selection.domains.includes(company.domain) ||
    coveringDomain(selection, company.domain)
  )
    return 'checked';
  return company.people.some((person) =>
    selection.addresses.includes(person.email)
  )
    ? 'mixed'
    : 'unchecked';
}

export function groupCheck(
  selection: ShareSelection,
  companies: readonly ShareCompany[]
): ShareCheck {
  const checks = companies.map((company) => companyCheck(selection, company));
  if (checks.length > 0 && checks.every((check) => check === 'checked'))
    return 'checked';
  return checks.some((check) => check !== 'unchecked') ? 'mixed' : 'unchecked';
}

/** Ticked companies, and ticked people no ticked company covers. */
export function shareCounts(selection: ShareSelection) {
  return {
    companies: selection.domains.filter(
      (domain) => !coveringDomain(selection, domain)
    ).length,
    people: selection.addresses.filter(
      (address) => !coveringDomain(selection, address)
    ).length,
  };
}

/** The rule set a selection saves; rules of other kinds stay first, as saved. */
export function shareRules(
  selection: ShareSelection,
  kept: readonly Rule[]
): EmailRuleSet {
  const domains = selection.domains
    .filter((domain) => !coveringDomain(selection, domain))
    .toSorted();
  const addresses = selection.addresses
    .filter((address) => !coveringDomain(selection, address))
    .toSorted();
  return {
    schema_version: 1,
    include: [
      ...kept,
      ...domains.map((domain) => ({ kind: 'domain' as const, domain })),
      ...addresses.map((address) => ({ kind: 'address' as const, address })),
    ],
  };
}

/** Whether saving would change nothing the saved rules already say. */
export function sameShareRules(
  selection: ShareSelection,
  saved: SavedShareRules | undefined
): boolean {
  if (!saved) return false;
  const next = savedShareRules(shareRules(selection, saved.kept));
  const equal = (a: readonly string[], b: readonly string[]) =>
    a.length === b.length && a.every((value) => b.includes(value));
  return (
    equal(next.domains, saved.domains) && equal(next.addresses, saved.addresses)
  );
}

/** A saved company the selection no longer includes. */
export function stopsSharing(
  selection: ShareSelection,
  saved: SavedShareRules | undefined,
  domain: string
): boolean {
  return (
    !!saved?.domains.includes(domain) &&
    !selection.domains.includes(domain) &&
    !coveringDomain(selection, domain)
  );
}

export function matchesShareSearch(
  company: ShareCompany,
  query: string
): boolean {
  const needle = query.trim().toLowerCase();
  if (!needle) return true;
  return (
    company.domain.includes(needle) ||
    company.people.some(
      (person) =>
        person.email.includes(needle) ||
        !!person.name?.toLowerCase().includes(needle)
    )
  );
}
