// Teammate emergency broadcasts from `teammates/broadcasts/` (its README has
// the format). Three entry points, one per workflow step:
//
// - `checkPullRequest`: the PR check. Against the merge commit's base
//   (`BASE_REV`), the folder may only gain files, and each must be valid.
// - `plan`: on a push to main, the same rules between `BEFORE` and the pushed
//   commit; on a dispatch, the one file `INPUT_ID` for `INPUT_ENVIRONMENT`.
//   Writes each broadcast's request body, in filename order, to
//   `BROADCASTS_FILE`, and whether dev and prod get any.
// - `send`: posts each broadcast for `ENVIRONMENT` to the agent harness, in
//   order, stopping at the first failure. The harness answers a resend of the
//   same content 200, so a re-run sends nothing twice.
//
// The frontmatter is a small YAML subset (`key: value`, one nested map,
// `[a, b]` and `- item` lists, quoted or plain strings), parsed here so the
// script needs no dependencies. Logs carry ids, statuses and counts, never a
// broadcast's text.

import { execFileSync } from 'node:child_process';
import { appendFileSync, mkdirSync, readFileSync, writeFileSync } from 'node:fs';
import { dirname } from 'node:path';

export const FOLDER = 'teammates/broadcasts';
const README = 'README.md';

// Mirror `crates/teammate_broadcast/src/domain/models.rs`.
const MAX_TEXT_CHARS = 4000;
const MAX_TARGET_VALUES = 1000;
const MAX_ID_LENGTH = 80;

const KINDS = ['notice', 'stop', 'resume'] as const;
const ENVIRONMENTS = ['dev', 'prod'] as const;
export type Environment = (typeof ENVIRONMENTS)[number];

const FILE_NAME = /^(\d{4}-[a-z0-9-]+)\.md$/;
const UUID = /^[0-9a-f]{8}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{12}$/i;
// semver.org's regular expression.
const SEMVER =
  /^(0|[1-9]\d*)\.(0|[1-9]\d*)\.(0|[1-9]\d*)(?:-((?:0|[1-9]\d*|\d*[a-zA-Z-][0-9a-zA-Z-]*)(?:\.(?:0|[1-9]\d*|\d*[a-zA-Z-][0-9a-zA-Z-]*))*))?(?:\+([0-9a-zA-Z-]+(?:\.[0-9a-zA-Z-]+)*))?$/;
const COMMIT = /^[0-9a-f]{40}$/;
const ZERO_COMMIT = /^0{40}$/;

type Value = string | string[] | { [key: string]: Value };

export type Targets = { teams?: string[]; channels?: string[]; runtimeVersions?: string[] };

export type Broadcast = {
  id: string;
  kind: (typeof KINDS)[number];
  text: string;
  /// The one environment it is for, or null for both.
  environment: Environment | null;
  targets: Targets;
};

export type Source = { commit: string; pr: number | null; author: string };

/// What `plan` hands `send`: a request body and where it goes.
export type Planned = { id: string; environment: Environment | null; body: RequestBody };

export type RequestBody = {
  id: string;
  kind: Broadcast['kind'];
  text: string;
  targets: Targets;
  source: Source;
};

class Invalid extends Error {}

// --- Frontmatter -----------------------------------------------------------

type Line = { number: number; indent: number; text: string };

/// One scalar: a double-quoted JSON string, a single-quoted YAML string, or a
/// plain one, which ends at ` #`.
function scalar(raw: string, where: string): string {
  const text = raw.trim();
  if (text.startsWith('"')) {
    try {
      const value: unknown = JSON.parse(text);
      if (typeof value === 'string') {
        return value;
      }
    } catch {
      // Reported below.
    }
    throw new Invalid(`${where}: unterminated or invalid "double-quoted" string`);
  }

  if (text.startsWith("'")) {
    const inner = text.slice(1, -1);
    if (text.length < 2 || !text.endsWith("'") || inner.replaceAll("''", '').includes("'")) {
      throw new Invalid(`${where}: unterminated or invalid 'single-quoted' string`);
    }
    return inner.replaceAll("''", "'");
  }

  const plain = text.replace(/\s+#.*$/, '').trim();
  if (/^[{|>&*!%@`]/.test(plain)) {
    throw new Invalid(`${where}: ${plain[0]} is not supported here; quote the value`);
  }
  return plain;
}

/// `[a, "b", 'c']`, split at commas outside quotes.
function flowList(raw: string, where: string): string[] {
  const text = raw.replace(/\s+#[^\]"']*$/, '').trim();
  if (!text.endsWith(']')) {
    throw new Invalid(`${where}: a [list] must end with ] on the same line`);
  }

  const inner = text.slice(1, -1).trim();
  if (inner === '') {
    return [];
  }

  const items: string[] = [];
  let current = '';
  let quote: string | null = null;
  for (const char of inner) {
    if (quote) {
      if (char === quote) {
        quote = null;
      }
      current += char;
    } else if (char === '"' || char === "'") {
      quote = char;
      current += char;
    } else if (char === ',') {
      items.push(current);
      current = '';
    } else {
      current += char;
    }
  }
  items.push(current);

  return items.map((item) => {
    if (item.trim() === '') {
      throw new Invalid(`${where}: empty item in a [list]`);
    }
    return scalar(item, where);
  });
}

/// The map at `indent` starting at `lines[start]`; returns it and the index
/// of the first line after it.
function block(lines: Line[], start: number, indent: number): [Record<string, Value>, number] {
  const map: Record<string, Value> = {};
  let index = start;

  while (index < lines.length && lines[index].indent >= indent) {
    const line = lines[index];
    const where = `line ${line.number}`;
    if (line.indent !== indent) {
      throw new Invalid(`${where}: unexpected indentation`);
    }

    const match = /^([A-Za-z][A-Za-z0-9_]*):(?:\s+(.*))?$/.exec(line.text);
    if (!match) {
      throw new Invalid(`${where}: expected "key: value"`);
    }
    const [, key, rest] = match;
    if (key in map) {
      throw new Invalid(`${where}: "${key}" is given twice`);
    }
    index += 1;

    const value = (rest ?? '').trim();
    if (value !== '' && !value.startsWith('#')) {
      map[key] = value.startsWith('[') ? flowList(value, where) : scalar(value, where);
      continue;
    }

    // `key:` alone: a nested map or a `- item` list, indented further.
    const next = lines[index];
    if (!next || next.indent <= indent) {
      throw new Invalid(`${where}: "${key}" has no value`);
    }
    if (next.text.startsWith('-')) {
      const items: string[] = [];
      while (index < lines.length && lines[index].indent === next.indent && lines[index].text.startsWith('-')) {
        const item = lines[index];
        const itemMatch = /^-\s+(.+)$/.exec(item.text);
        if (!itemMatch) {
          throw new Invalid(`line ${item.number}: expected "- item"`);
        }
        items.push(scalar(itemMatch[1], `line ${item.number}`));
        index += 1;
      }
      map[key] = items;
    } else {
      const [nested, after] = block(lines, index, next.indent);
      map[key] = nested;
      index = after;
    }
  }

  return [map, index];
}

/// The frontmatter's fields and the trimmed body after it.
export function parseFrontmatter(source: string): { fields: Record<string, Value>; body: string } {
  const all = source.replace(/^﻿/, '').replaceAll('\r\n', '\n').split('\n');
  if (all[0] !== '---') {
    throw new Invalid('the file must start with a --- line, then the frontmatter, then another --- line');
  }

  const end = all.indexOf('---', 1);
  if (end === -1) {
    throw new Invalid('the frontmatter has no closing --- line');
  }

  const lines: Line[] = [];
  for (let index = 1; index < end; index += 1) {
    const raw = all[index];
    if (raw.trim() === '' || raw.trim().startsWith('#')) {
      continue;
    }
    const indent = raw.length - raw.trimStart().length;
    if (raw.slice(0, indent).includes('\t')) {
      throw new Invalid(`line ${index + 1}: indent with spaces, not tabs`);
    }
    lines.push({ number: index + 1, indent, text: raw.trim() });
  }

  const [fields, after] = block(lines, 0, 0);
  if (after < lines.length) {
    throw new Invalid(`line ${lines[after].number}: unexpected indentation`);
  }

  return { fields, body: all.slice(end + 1).join('\n').trim() };
}

// --- Schema ----------------------------------------------------------------

function string(value: Value | undefined, name: string): string | undefined {
  if (value === undefined) {
    return undefined;
  }
  if (typeof value !== 'string') {
    throw new Invalid(`"${name}" must be a single value`);
  }
  return value;
}

function list(value: Value | undefined, name: string, pattern: RegExp, what: string): string[] | undefined {
  if (value === undefined) {
    return undefined;
  }
  if (!Array.isArray(value)) {
    throw new Invalid(`"${name}" must be a list, like [a, b] or "- a" lines`);
  }
  if (value.length === 0) {
    throw new Invalid(`"${name}" must list at least one value; leave it out to match every value`);
  }
  if (value.length > MAX_TARGET_VALUES) {
    throw new Invalid(`"${name}" lists more than ${MAX_TARGET_VALUES} values`);
  }

  for (const item of value) {
    if (!pattern.test(item)) {
      throw new Invalid(`"${name}": ${JSON.stringify(item)} is not ${what}`);
    }
  }
  if (new Set(value).size !== value.length) {
    throw new Invalid(`"${name}" lists a value twice`);
  }
  return value;
}

function onlyKeys(map: Record<string, Value>, allowed: readonly string[], where: string) {
  for (const key of Object.keys(map)) {
    if (!allowed.includes(key)) {
      throw new Invalid(`${where}: unknown field "${key}" (expected ${allowed.join(', ')})`);
    }
  }
}

/// The broadcast a file named `fileName` in the folder says, or an error
/// naming what is wrong.
export function parseBroadcast(fileName: string, source: string): Broadcast {
  const nameMatch = FILE_NAME.exec(fileName);
  if (!nameMatch) {
    throw new Invalid(
      'the file name must be <NNNN>-<slug>.md: four digits, a dash, then lowercase letters, digits and dashes',
    );
  }
  const stem = nameMatch[1];
  if (stem.length > MAX_ID_LENGTH) {
    throw new Invalid(`the file name without .md must be at most ${MAX_ID_LENGTH} characters`);
  }

  const { fields, body } = parseFrontmatter(source);
  onlyKeys(fields, ['id', 'kind', 'targets'], 'frontmatter');

  const id = string(fields.id, 'id');
  if (id !== stem) {
    throw new Invalid(`"id" must be the file name without .md: ${stem}`);
  }

  const kind = string(fields.kind, 'kind');
  const knownKind = KINDS.find((known) => known === kind);
  if (!knownKind) {
    throw new Invalid(`"kind" must be one of ${KINDS.join(', ')}`);
  }

  let environment: Environment | null = null;
  const targets: Targets = {};
  if (fields.targets !== undefined) {
    if (typeof fields.targets === 'string' || Array.isArray(fields.targets)) {
      throw new Invalid('"targets" must be a map of environment, teams, channels and versions');
    }
    const given = fields.targets;
    onlyKeys(given, ['environment', 'teams', 'channels', 'versions'], 'targets');

    const named = string(given.environment, 'targets.environment');
    if (named !== undefined) {
      const known = ENVIRONMENTS.find((candidate) => candidate === named);
      if (!known) {
        throw new Invalid(`"targets.environment" must be one of ${ENVIRONMENTS.join(', ')}`);
      }
      environment = known;
    }

    const teams = list(given.teams, 'targets.teams', UUID, 'a team id (uuid)');
    const channels = list(given.channels, 'targets.channels', /^\S(.*\S)?$/, 'a channel name');
    const versions = list(given.versions, 'targets.versions', SEMVER, 'a semver version');
    if (teams) {
      targets.teams = teams.map((team) => team.toLowerCase());
    }
    if (channels) {
      targets.channels = channels;
    }
    if (versions) {
      targets.runtimeVersions = versions;
    }
  }

  if (knownKind === 'notice' && body === '') {
    throw new Invalid('a notice needs text: write it after the closing --- line');
  }
  if ([...body].length > MAX_TEXT_CHARS) {
    throw new Invalid(`the text is longer than ${MAX_TEXT_CHARS} characters`);
  }

  return { id: stem, kind: knownKind, text: body, environment, targets };
}

export function requestBody(broadcast: Broadcast, source: Source): RequestBody {
  return {
    id: broadcast.id,
    kind: broadcast.kind,
    text: broadcast.text,
    targets: broadcast.targets,
    source,
  };
}

// --- Changes ---------------------------------------------------------------

/// The folder's entries at one commit: name to git object id, and whether
/// the entry is a plain file.
export type Listing = Map<string, { object: string; file: boolean }>;

/// The files added from `base` to `head`, sorted, and an error for every
/// other change. The README may change freely.
export function addedFiles(base: Listing, head: Listing): { added: string[]; errors: string[] } {
  const added: string[] = [];
  const errors: string[] = [];
  const appendOnly = 'broadcast files are append-only: send a new file (for example a resume) instead';

  for (const [name, entry] of base) {
    if (name === README) {
      continue;
    }
    const now = head.get(name);
    if (!now) {
      errors.push(`${FOLDER}/${name} was deleted or renamed; ${appendOnly}`);
    } else if (now.object !== entry.object) {
      errors.push(`${FOLDER}/${name} was modified; ${appendOnly}`);
    }
  }

  for (const [name, entry] of head) {
    if (name === README || base.has(name)) {
      continue;
    }
    if (!entry.file) {
      errors.push(`${FOLDER}/${name} must be a plain file, not a directory, link or submodule`);
    } else {
      added.push(name);
    }
  }

  added.sort();
  return { added, errors: errors.sort() };
}

/// Parse every added file, collecting one error per bad file.
export function parseAdded(
  added: string[],
  read: (name: string) => string,
): { broadcasts: Broadcast[]; errors: string[] } {
  const broadcasts: Broadcast[] = [];
  const errors: string[] = [];

  for (const name of added) {
    try {
      broadcasts.push(parseBroadcast(name, read(name)));
    } catch (error) {
      if (!(error instanceof Invalid)) {
        throw error;
      }
      errors.push(`${FOLDER}/${name}: ${error.message}`);
    }
  }

  return { broadcasts, errors };
}

/// `git ls-tree` of the folder at `rev`; empty when it has no folder.
function gitListing(rev: string): Listing {
  const output = execFileSync('git', ['ls-tree', '-z', rev, '--', `${FOLDER}/`], { encoding: 'utf8' });
  const listing: Listing = new Map();

  for (const record of output.split('\0')) {
    if (record === '') {
      continue;
    }
    const [meta, path] = record.split('\t');
    const [mode, type, object] = meta.split(' ');
    const name = path.slice(FOLDER.length + 1);
    listing.set(name, { object, file: type === 'blob' && mode !== '120000' });
  }

  return listing;
}

function readHead(name: string): string {
  return readFileSync(`${FOLDER}/${name}`, 'utf8');
}

// --- GitHub ----------------------------------------------------------------

function env(name: string): string {
  const value = process.env[name];
  if (!value) {
    throw new Error(`${name} is not set`);
  }
  return value;
}

async function github(path: string): Promise<{ status: number; json: unknown }> {
  const response = await fetch(`https://api.github.com/${path}`, {
    headers: {
      accept: 'application/vnd.github+json',
      authorization: `Bearer ${env('GH_TOKEN')}`,
      'x-github-api-version': '2022-11-28',
    },
    signal: AbortSignal.timeout(30_000),
  });
  if (response.status !== 200 && response.status !== 404) {
    throw new Error(`GitHub API ${path} answered ${response.status}`);
  }
  return { status: response.status, json: await response.json() };
}

function record(value: unknown): Record<string, unknown> {
  if (value === null || typeof value !== 'object' || Array.isArray(value)) {
    return {};
  }
  return Object.fromEntries(Object.entries(value));
}

/// The folder at `rev` through the contents API, for a commit the shallow
/// checkout doesn't have.
async function apiListing(repository: string, rev: string): Promise<Listing> {
  const { status, json } = await github(`repos/${repository}/contents/${FOLDER}?ref=${rev}`);
  const listing: Listing = new Map();
  if (status === 404) {
    // No folder yet, unless the commit itself is unknown.
    if ((await github(`repos/${repository}/commits/${rev}`)).status === 404) {
      throw new Error(`the previous commit ${rev} is not in the repository`);
    }
    return listing;
  }
  if (!Array.isArray(json)) {
    throw new Error(`${FOLDER} is not a directory at ${rev}`);
  }

  for (const item of json) {
    const entry = record(item);
    listing.set(String(entry.name), { object: String(entry.sha), file: entry.type === 'file' });
  }
  return listing;
}

/// The pull request that merged `commit`, if any.
export function mergedPullRequest(pulls: unknown): number | null {
  if (!Array.isArray(pulls)) {
    return null;
  }
  const merged = pulls.map(record).find((pull) => pull.merged_at);
  return typeof merged?.number === 'number' ? merged.number : null;
}

async function source(repository: string, commit: string, author: string | undefined): Promise<Source> {
  const pulls = await github(`repos/${repository}/commits/${commit}/pulls`);
  let login = author;
  if (!login) {
    const details = await github(`repos/${repository}/commits/${commit}`);
    const commitAuthor = record(record(details.json).author).login;
    login = typeof commitAuthor === 'string' ? commitAuthor : env('ACTOR');
  }
  return { commit, pr: mergedPullRequest(pulls.json), author: login };
}

/// The commit on main that added `path`: the oldest that touched it, since
/// broadcast files never change.
async function addingCommit(repository: string, head: string, path: string): Promise<{ sha: string; author?: string }> {
  const { json } = await github(`repos/${repository}/commits?sha=${head}&path=${encodeURIComponent(path)}&per_page=100`);
  if (!Array.isArray(json) || json.length === 0) {
    throw new Error(`no commit on main adds ${path}`);
  }
  const oldest = record(json[json.length - 1]);
  const login = record(oldest.author).login;
  return { sha: String(oldest.sha), author: typeof login === 'string' ? login : undefined };
}

function fail(errors: string[]): never {
  for (const error of errors) {
    console.log(`::error::${error}`);
  }
  process.exit(1);
}

function output(name: string, value: string) {
  appendFileSync(env('GITHUB_OUTPUT'), `${name}=${value}\n`);
}

// --- Entry points ----------------------------------------------------------

export async function checkPullRequest() {
  const { added, errors } = addedFiles(gitListing(env('BASE_REV')), gitListing('HEAD'));
  const parsed = parseAdded(added, readHead);
  const all = [...errors, ...parsed.errors];
  if (all.length > 0) {
    fail(all);
  }

  for (const broadcast of parsed.broadcasts) {
    console.log(`${broadcast.id}: a valid ${broadcast.kind}, sent to ${broadcast.environment ?? 'dev, then prod'} on merge`);
  }
  if (parsed.broadcasts.length === 0) {
    console.log(`No new broadcasts in ${FOLDER}.`);
  }
}

/// Which planned broadcasts go to `environment`.
export function forEnvironment(planned: Planned[], environment: Environment): Planned[] {
  return planned.filter((item) => item.environment === null || item.environment === environment);
}

export async function plan() {
  const repository = env('REPOSITORY');
  const head = env('SHA');
  const planned: Planned[] = [];

  if (env('EVENT_NAME') === 'workflow_dispatch') {
    if (env('REF') !== 'refs/heads/main') {
      fail(['run the break-glass dispatch from main']);
    }
    const id = env('INPUT_ID');
    const target = ENVIRONMENTS.find((known) => known === env('INPUT_ENVIRONMENT'));
    if (!target) {
      fail([`environment must be one of ${ENVIRONMENTS.join(', ')}`]);
    }
    const name = `${id}.md`;
    if (!FILE_NAME.test(name) || !gitListing('HEAD').get(name)?.file) {
      fail([`${FOLDER}/${name} does not exist on main`]);
    }

    const parsed = parseAdded([name], readHead);
    if (parsed.errors.length > 0) {
      fail(parsed.errors);
    }
    const broadcast = parsed.broadcasts[0];
    if (broadcast.environment !== null && broadcast.environment !== target) {
      fail([`${broadcast.id} is for ${broadcast.environment} only, not ${target}`]);
    }

    const adding = await addingCommit(repository, head, `${FOLDER}/${name}`);
    const body = requestBody(broadcast, await source(repository, adding.sha, adding.author));
    planned.push({ id: broadcast.id, environment: target, body });
  } else {
    const before = env('BEFORE');
    if (!COMMIT.test(before) || ZERO_COMMIT.test(before)) {
      fail([`the push has no previous commit (${before}); send each broadcast with the break-glass dispatch`]);
    }

    const { added, errors } = addedFiles(await apiListing(repository, before), gitListing('HEAD'));
    const parsed = parseAdded(added, readHead);
    const all = [...errors, ...parsed.errors];
    if (all.length > 0) {
      fail(all);
    }

    if (parsed.broadcasts.length > 0) {
      const from = await source(repository, head, undefined);
      for (const broadcast of parsed.broadcasts) {
        planned.push({ id: broadcast.id, environment: broadcast.environment, body: requestBody(broadcast, from) });
      }
    }
  }

  mkdirSync(dirname(env('BROADCASTS_FILE')), { recursive: true });
  writeFileSync(env('BROADCASTS_FILE'), JSON.stringify(planned));
  for (const item of planned) {
    console.log(`${item.id}: ${item.body.kind} for ${item.environment ?? 'dev, then prod'}`);
  }
  if (planned.length === 0) {
    console.log(`No new broadcasts in ${FOLDER}.`);
  }
  output('dev', String(forEnvironment(planned, 'dev').length > 0));
  output('prod', String(forEnvironment(planned, 'prod').length > 0));
}

export type Post = (body: string) => Promise<{ status: number; text: string }>;

/// The number of deliveries a send answer reports, or `?`.
function deliveries(text: string): string {
  try {
    const count = record(JSON.parse(text)).deliveries;
    if (typeof count === 'number') {
      return String(count);
    }
    return Array.isArray(count) ? String(count.length) : '?';
  } catch {
    return '?';
  }
}

/// Send each broadcast in order, stopping at the first that isn't sent: a
/// later one (a resume) must not land before an earlier one (its stop).
/// Returns whether all were sent.
export async function sendAll(
  planned: Planned[],
  environment: Environment,
  post: Post,
  log: (line: string) => void,
): Promise<boolean> {
  for (const item of forEnvironment(planned, environment)) {
    const { status, text } = await post(JSON.stringify(item.body));
    const line = `${item.id} ${environment}: ${status}`;

    if (status === 201) {
      log(`${line} sent, deliveries ${deliveries(text)}`);
    } else if (status === 200) {
      log(`${line} already sent with the same content, deliveries ${deliveries(text)}`);
    } else if (status === 409) {
      log(`::error::${line} ${item.id} was already sent with different content; send a new file instead`);
      return false;
    } else {
      log(`::error::${line} the harness refused or failed the broadcast`);
      return false;
    }
  }
  return true;
}

export async function send() {
  const environment = ENVIRONMENTS.find((known) => known === env('ENVIRONMENT'));
  if (!environment) {
    throw new Error('ENVIRONMENT must be dev or prod');
  }
  const url = `${env('URL')}/internal/teammate-broadcasts`;
  const key = env('TEAMMATE_BROADCAST_INTERNAL_KEY');
  const planned: Planned[] = JSON.parse(readFileSync(env('BROADCASTS_FILE'), 'utf8'));

  const post: Post = async (body) => {
    const response = await fetch(url, {
      method: 'POST',
      headers: { 'content-type': 'application/json', 'x-internal-auth-key': key },
      body,
      signal: AbortSignal.timeout(60_000),
    });
    return { status: response.status, text: await response.text() };
  };

  if (!(await sendAll(planned, environment, post, console.log))) {
    process.exitCode = 1;
  }
}
