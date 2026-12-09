#!/usr/bin/env node
// Reopens your own open pull requests from the public repository on the
// private one, so each keeps its author: same title, body, base, head branch
// and draft state, and the labels the private repository has (never `run-ci`,
// which would ask for CI on its own).
//
// A pull request is authored by whoever's token opens it, so each person runs
// this for themselves. Safe to rerun: a head branch that already has an open
// pull request on the private repository is skipped. Pull requests from forks
// are left out, since their branches aren't mirrored.
//
//   GH_TOKEN=$(gh auth token) DRY_RUN=1 node tooling/scripts/reopen-my-prs.mjs   # list, create nothing
//   GH_TOKEN=$(gh auth token) node tooling/scripts/reopen-my-prs.mjs
//
// SINCE (an ISO time) limits it to pull requests updated since then; by
// default those updated in the two weeks before the move. SINCE=2000-01-01
// reopens all of yours. Delete this script once the move is over.

const SRC = 'macro-inc/macro';
const DST = 'macro-inc/macro-internal';
const SINCE = process.env.SINCE ?? '2026-11-25T00:00:00Z';
const DRY_RUN = Boolean(process.env.DRY_RUN);
const PAUSE_MS = 3000;
const TOKEN = process.env.GH_TOKEN;
if (!TOKEN || Number.isNaN(Date.parse(SINCE))) {
  throw new Error('set GH_TOKEN (for example GH_TOKEN=$(gh auth token)); SINCE must be an ISO time');
}

const sleep = (ms) => new Promise((resolve) => setTimeout(resolve, ms));

/** One API call; waits out a rate limit and tries again. */
async function api(method, path, body) {
  for (let attempt = 1; ; attempt++) {
    const response = await fetch(`https://api.github.com${path}`, {
      method,
      headers: {
        accept: 'application/vnd.github+json',
        authorization: `Bearer ${TOKEN}`,
        'x-github-api-version': '2022-11-28',
      },
      body: body === undefined ? undefined : JSON.stringify(body),
    });
    const text = await response.text();
    const limited = response.status === 429 || (response.status === 403 && /rate limit|abuse|secondary/i.test(text));
    if (limited && attempt <= 8) {
      const wait = Number(response.headers.get('retry-after') ?? 0) * 1000 || 120_000 * attempt;
      console.log(`  rate limited; waiting ${Math.round(wait / 1000)}s`);
      await sleep(wait);
      continue;
    }
    if (response.status >= 500 && attempt <= 3) {
      await sleep(10_000 * attempt);
      continue;
    }
    return { status: response.status, ok: response.ok, body: text === '' ? undefined : JSON.parse(text) };
  }
}

async function all(path) {
  const items = [];
  for (let page = 1; ; page++) {
    const { ok, status, body } = await api('GET', `${path}${path.includes('?') ? '&' : '?'}per_page=100&page=${page}`);
    if (!ok) {
      throw new Error(`GET ${path}: HTTP ${status} ${body?.message ?? ''}`);
    }
    items.push(...body);
    if (body.length < 100) {
      return items;
    }
  }
}

/** A bare `#123` would point at the private repository's own numbers. */
function localize(body, number) {
  const text = (body ?? '').replace(/\r\n/g, '\n').replace(/(^|[^\w/&#[])#(\d+)\b/gm, `$1${SRC}#$2`);
  return `${text}${text === '' ? '' : '\n\n---\n'}Reopened from ${SRC}#${number}.`;
}

async function hasBranch(name) {
  return (await api('GET', `/repos/${DST}/branches/${name.split('/').map(encodeURIComponent).join('/')}`)).ok;
}

const me = (await api('GET', '/user')).body?.login;
if (!me) {
  throw new Error('GH_TOKEN is not a valid GitHub token');
}
const reopened = new Set((await all(`/repos/${DST}/pulls?state=open`)).map((pull) => pull.head.ref));
const labels = new Set((await all(`/repos/${DST}/labels`)).map((label) => label.name));
const mine = (await all(`/repos/${SRC}/pulls?state=open&sort=created&direction=asc`)).filter(
  (pull) => pull.user.login === me && Date.parse(pull.updated_at) >= Date.parse(SINCE),
);
console.log(`${me}: ${mine.length} open pull requests on ${SRC} updated since ${SINCE}`);

const skipped = {};
const skip = (reason, pull) => {
  (skipped[reason] ??= []).push(pull.number);
};
let created = 0;

for (const pull of mine) {
  const head = pull.head.ref;
  if (pull.head.repo?.full_name !== SRC) {
    skip('from a fork', pull);
  } else if (reopened.has(head)) {
    skip('already open on the private repository', pull);
  } else if (!(await hasBranch(head))) {
    skip('head branch is not on the private repository', pull);
  } else if (!(await hasBranch(pull.base.ref))) {
    skip('base branch is not on the private repository', pull);
  } else if (DRY_RUN) {
    created++;
    console.log(`would reopen #${pull.number} ${head} -> ${pull.base.ref}: ${pull.title}`);
  } else {
    const made = await api('POST', `/repos/${DST}/pulls`, {
      title: pull.title,
      head,
      base: pull.base.ref,
      body: localize(pull.body, pull.number),
      draft: pull.draft,
    });
    if (!made.ok) {
      const why = made.body?.errors?.map((error) => error.message).join('; ') || made.body?.message || `HTTP ${made.status}`;
      skip(`refused (${why})`, pull);
      continue;
    }
    reopened.add(head);
    const keep = pull.labels.map((label) => label.name).filter((name) => name !== 'run-ci' && labels.has(name));
    if (keep.length > 0) {
      await api('PATCH', `/repos/${DST}/issues/${made.body.number}`, { labels: keep });
    }
    created++;
    console.log(`#${pull.number} -> ${DST}#${made.body.number}: ${pull.title}`);
    await sleep(PAUSE_MS);
  }
}

console.log(`\n${DRY_RUN ? 'would reopen' : 'reopened'}: ${created}`);
for (const [reason, numbers] of Object.entries(skipped)) {
  console.log(`skipped, ${reason}: ${numbers.join(', ')}`);
}
