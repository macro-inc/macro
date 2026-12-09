// Mirrors releases from the repository this runs in to the public one.
// `Sync Public Releases` runs it.
//
// Installed desktop apps and macrod look for updates on the public
// repository's releases, and releases are made on this one. Until they poll
// somewhere else, each release published here since SYNC_SINCE is copied
// there: its title and files, never its description, on a tag at the head of
// the public default branch. The `desktop-stable` channel, whose `latest.json`
// feed the desktop updater reads, is copied on every run.
//
// A feed names files by URL in this repository; the copy names them in the
// public one. A feed is copied only after every file it names is served
// there, so an app never follows it to a missing download; a run that finds
// one missing leaves the feed as it was, and the next run copies it.
//
// A release made on the public repository would start that repository's own
// release and deploy workflows, on a commit the release was never built from,
// so a run stops unless Actions is turned off there. A channel whose public
// feed is of a later version than this repository's is left alone: the public
// side is then ahead, and copying would roll installed apps' updates back.
//
// Nothing on the public repository is removed except a file being replaced
// by a newer copy of the same name. The copy is uploaded under a staging name
// and renamed over the old file, so a download link is missing for two API
// calls and not for the length of an upload. Each run compares both sides and
// copies what differs, so a late or failed run is made up by the next.

import { createHash } from 'node:crypto';
import { createWriteStream, openAsBlob } from 'node:fs';
import { mkdtemp, rm } from 'node:fs/promises';
import { join } from 'node:path';
import { Readable } from 'node:stream';
import { pipeline } from 'node:stream/promises';

/** Releases that are replaced in place instead of published once; copied on every run. */
export const CHANNEL_TAGS = ['desktop-stable'];

/** A `.json` file this small is a feed whose URLs are rewritten; anything else is copied as is. */
export const FEED_MAX_BYTES = 1024 * 1024;

/** The name a copy is uploaded under before it replaces the file it copies. */
export const STAGING_PREFIX = 'incoming-';

/**
 * Names that are never copied: this script's staging name, and the one
 * `publish_desktop_download_links.sh` holds an installer under mid-swap.
 */
export const TRANSIENT_PREFIXES = [STAGING_PREFIX, 'next-'];

/** How often, and how long apart at first, a rename onto a just-deleted file's name is tried. */
export const RENAME_ATTEMPTS = 5;
const RENAME_WAIT_MS = 2000;

/** The most pages of releases a run reads from either side. */
export const MAX_PAGES = 10;

export type Asset = {
  id: number;
  name: string;
  size: number;
  digest: string | null;
  content_type: string;
  /** `uploaded` once the file is whole; an upload in progress or cut short is not. */
  state: string;
};

export type Release = {
  id: number;
  tag_name: string;
  name: string | null;
  draft: boolean;
  prerelease: boolean;
  published_at: string | null;
  assets: Asset[];
};

export function isChannel(release: Release): boolean {
  return CHANNEL_TAGS.includes(release.tag_name);
}

/**
 * The releases to mirror: those published since `since`, oldest first, then
 * the channels, whose feeds name the files of the releases before them.
 */
export function selected(source: Release[], since: Date): Release[] {
  const published = (release: Release) => Date.parse(release.published_at ?? '');
  const live = source.filter((release) => !release.draft);
  const versions = live
    .filter((release) => !isChannel(release) && published(release) >= since.getTime())
    .sort((a, b) => published(a) - published(b));
  return [...versions, ...live.filter(isChannel)];
}

export function uploaded(asset: Asset): boolean {
  return asset.state === 'uploaded';
}

export function isFeed(asset: Asset): boolean {
  return asset.name.endsWith('.json') && asset.size <= FEED_MAX_BYTES;
}

/** `feed` with its release URLs in `sourceRepo` pointing at `targetRepo`. */
export function retarget(feed: string, sourceRepo: string, targetRepo: string): string {
  return feed.split(`https://github.com/${sourceRepo}/releases/`).join(`https://github.com/${targetRepo}/releases/`);
}

/** A feed's version as numbers, or null when it has none of that shape. */
export function versionOf(feed: string): number[] | null {
  let version: unknown;
  try {
    version = JSON.parse(feed)?.version;
  } catch {
    return null;
  }
  return typeof version === 'string' && /^\d+(\.\d+)*$/.test(version) ? version.split('.').map(Number) : null;
}

/** Whether `held`, the feed the target serves, is of a later version than `incoming`. */
export function ahead(held: string, incoming: string): boolean {
  const [have, want] = [versionOf(held), versionOf(incoming)];
  if (!have || !want) {
    return false;
  }
  for (let part = 0; part < Math.max(have.length, want.length); part++) {
    const difference = (have[part] ?? 0) - (want[part] ?? 0);
    if (difference !== 0) {
      return difference > 0;
    }
  }
  return false;
}

/** A digest as GitHub reports an asset's. */
export function digest(content: string): string {
  return `sha256:${createHash('sha256').update(content).digest('hex')}`;
}

/**
 * The whole source assets the target lacks or holds with other content.
 * `feedDigests` has each feed's digest after retargeting, which is what the
 * target's copy must match.
 */
export function stale(source: Asset[], target: Asset[], feedDigests: Map<string, string>): Asset[] {
  const held = new Map(target.filter(uploaded).map((asset) => [asset.name, asset]));
  return source.filter((asset) => {
    if (!uploaded(asset) || TRANSIENT_PREFIXES.some((prefix) => asset.name.startsWith(prefix))) {
      return false;
    }
    const have = held.get(asset.name);
    if (!have) {
      return true;
    }
    const want = feedDigests.get(asset.name) ?? asset.digest;
    if (want && have.digest) {
      return want !== have.digest;
    }
    // Without digests a feed's size says nothing: versions are the same length.
    return feedDigests.has(asset.name) || asset.size !== have.size;
  });
}

/** The files of `targetRepo`'s releases a feed names, as `tag/name`. */
export function named(feed: string, targetRepo: string): string[] {
  const repo = targetRepo.replace(/[.*+?^${}()|[\]\\]/g, '\\$&');
  const url = new RegExp(`https://github\\.com/${repo}/releases/download/([^/"\\s]+)/([^/"\\s?#]+)`, 'g');
  return [...feed.matchAll(url)].map((match) => `${decodeURIComponent(match[1])}/${decodeURIComponent(match[2])}`);
}

/** The files a feed names that the target doesn't serve. */
export function unserved(feed: string, targetRepo: string, target: Release[]): string[] {
  const served = new Set(
    target.flatMap((release) => release.assets.filter(uploaded).map((asset) => `${release.tag_name}/${asset.name}`)),
  );
  return named(feed, targetRepo).filter((file) => !served.has(file));
}

type Repository = { repo: string; token: string };

function env(name: string): string {
  const value = process.env[name];
  if (!value) {
    throw new Error(`${name} is not set`);
  }
  return value;
}

function headers(repository: Repository, accept: string): Record<string, string> {
  return {
    accept,
    authorization: `Bearer ${repository.token}`,
    'x-github-api-version': '2022-11-28',
  };
}

/** A read is retried; a write is made once, and the next run finishes what it left. */
async function github(repository: Repository, method: string, path: string, body?: unknown): Promise<any> {
  const attempts = method === 'GET' ? 3 : 1;
  for (let attempt = 1; ; attempt++) {
    const { response, text } = await fetch(`https://api.github.com${path}`, {
      method,
      headers: headers(repository, 'application/vnd.github+json'),
      body: body === undefined ? undefined : JSON.stringify(body),
    })
      .then(async (response) => ({ response, text: await response.text() }))
      .catch((error: unknown) => ({ response: null, text: String(error) }));
    if (response?.ok) {
      return text === '' ? undefined : JSON.parse(text);
    }
    const retried = response === null || response.status >= 500 || response.status === 429;
    if (attempt === attempts || !retried) {
      throw new Error(`${method} ${path}: ${response ? `HTTP ${response.status} ` : ''}${text}`);
    }
    await new Promise((resolve) => setTimeout(resolve, 5000 * attempt));
  }
}

async function releases(repository: Repository): Promise<Release[]> {
  const perPage = 100;
  const all: Release[] = [];
  for (let page = 1; page <= MAX_PAGES; page++) {
    const batch: Release[] = await github(repository, 'GET', `/repos/${repository.repo}/releases?per_page=${perPage}&page=${page}`);
    all.push(...batch);
    if (batch.length < perPage) {
      return all;
    }
  }
  throw new Error(`${repository.repo} has more than ${MAX_PAGES} pages of releases`);
}

/** An asset's bytes; GitHub redirects to storage, and `fetch` drops the token on the way. */
async function content(repository: Repository, asset: Asset): Promise<Response> {
  const response = await fetch(`https://api.github.com/repos/${repository.repo}/releases/assets/${asset.id}`, {
    headers: headers(repository, 'application/octet-stream'),
  });
  if (!response.ok || !response.body) {
    throw new Error(`download ${asset.name}: HTTP ${response.status}`);
  }
  return response;
}

/** What to put on a release: a file's name, type, bytes, and the digest they must arrive with. */
type Upload = { name: string; type: string; body: Blob; digest: string | null };

/** Put `file` on `release`, replacing the file of that name. */
async function upload(repository: Repository, release: Release, file: Upload): Promise<void> {
  const assets = `/repos/${repository.repo}/releases/assets`;
  const staging = `${STAGING_PREFIX}${file.name}`;
  // What a run that stopped mid-upload left behind.
  for (const left of release.assets.filter((asset) => asset.name === staging)) {
    await github(repository, 'DELETE', `${assets}/${left.id}`);
  }
  const response = await fetch(
    `https://uploads.github.com/repos/${repository.repo}/releases/${release.id}/assets?name=${encodeURIComponent(staging)}`,
    {
      method: 'POST',
      headers: { ...headers(repository, 'application/vnd.github+json'), 'content-type': file.type },
      body: file.body,
    },
  );
  if (!response.ok) {
    throw new Error(`upload ${file.name} to ${release.tag_name}: HTTP ${response.status} ${await response.text()}`);
  }
  const staged: Asset = await response.json();
  const whole = staged.size === file.body.size && (!file.digest || !staged.digest || staged.digest === file.digest);
  if (!whole) {
    await github(repository, 'DELETE', `${assets}/${staged.id}`);
    throw new Error(`upload ${file.name} to ${release.tag_name}: the copy that arrived is not the file sent`);
  }
  for (const replaced of release.assets.filter((asset) => asset.name === file.name)) {
    await github(repository, 'DELETE', `${assets}/${replaced.id}`);
  }
  // The old name can take a moment to free up after the delete.
  let renamed: Asset | undefined;
  for (let attempt = 1; !renamed; attempt++) {
    renamed = await github(repository, 'PATCH', `${assets}/${staged.id}`, { name: file.name }).catch(async (error) => {
      if (attempt === RENAME_ATTEMPTS) {
        throw error;
      }
      await new Promise((resolve) => setTimeout(resolve, RENAME_WAIT_MS * attempt));
    });
  }
  release.assets = [...release.assets.filter((asset) => asset.name !== file.name && asset.name !== staging), renamed];
}

/**
 * Bring `mirror` in line with `release`. False when a feed was left as it
 * was, so the target doesn't yet serve everything the release has.
 */
async function copy(
  source: Repository,
  target: Repository,
  release: Release,
  mirror: Release,
  mirrored: Release[],
  work: string,
): Promise<boolean> {
  const tag = release.tag_name;
  const feeds = new Map<string, string>();
  for (const asset of release.assets.filter(uploaded).filter(isFeed)) {
    feeds.set(asset.name, retarget(await (await content(source, asset)).text(), source.repo, target.repo));
  }
  const feedDigests = new Map([...feeds].map(([name, feed]) => [name, digest(feed)]));
  const copies = stale(release.assets, mirror.assets, feedDigests);

  for (const asset of copies.filter((asset) => feeds.has(asset.name))) {
    const have = mirror.assets.filter(uploaded).find((held) => held.name === asset.name);
    if (have && ahead(await (await content(target, have)).text(), feeds.get(asset.name) as string)) {
      console.log(`${tag}: ${target.repo} serves a later ${asset.name}; leaving the release as it is`);
      return false;
    }
  }
  for (const asset of copies.filter((asset) => !feeds.has(asset.name))) {
    console.log(`${tag}: copying ${asset.name}`);
    const path = join(work, 'asset');
    await pipeline(Readable.fromWeb((await content(source, asset)).body as any), createWriteStream(path));
    await upload(target, mirror, { name: asset.name, type: asset.content_type, body: await openAsBlob(path), digest: asset.digest });
    await rm(path);
  }
  let held = false;
  for (const asset of copies.filter((asset) => feeds.has(asset.name))) {
    const feed = feeds.get(asset.name) as string;
    const missing = unserved(feed, target.repo, mirrored);
    if (missing.length > 0) {
      console.log(`${tag}: holding ${asset.name} until ${target.repo} serves ${missing.join(', ')}`);
      held = true;
      continue;
    }
    console.log(`${tag}: copying ${asset.name}`);
    await upload(target, mirror, {
      name: asset.name,
      type: asset.content_type,
      body: new Blob([feed]),
      digest: feedDigests.get(asset.name) as string,
    });
  }
  return !held;
}

export async function main() {
  const source: Repository = { repo: env('GITHUB_REPOSITORY'), token: env('SOURCE_TOKEN') };
  const target: Repository = { repo: env('TARGET_REPOSITORY'), token: env('TARGET_TOKEN') };
  if (source.repo === target.repo) {
    throw new Error(`${source.repo} would mirror onto itself`);
  }
  const since = new Date(env('SYNC_SINCE'));
  if (Number.isNaN(since.getTime())) {
    throw new Error(`SYNC_SINCE is not a time: ${env('SYNC_SINCE')}`);
  }
  // A new release and its tag are events on the target, made with a token
  // that starts workflows; a token that can't read the setting stops the run too.
  if ((await github(target, 'GET', `/repos/${target.repo}/actions/permissions`)).enabled !== false) {
    throw new Error(`Actions is on in ${target.repo}: a release mirrored there would start its release and deploy workflows`);
  }
  const work = await mkdtemp(join(env('RUNNER_TEMP'), 'sync-public-releases-'));
  const branch: string = (await github(target, 'GET', `/repos/${target.repo}`)).default_branch;
  // A draft doesn't hold its tag or serve its files.
  const mirrored = (await releases(target)).filter((release) => !release.draft);
  const mirrors = new Map(mirrored.map((release) => [release.tag_name, release]));
  /** The releases whose every file the target serves after this run. */
  const complete = new Set<string>();
  /** The releases this run could not bring in line; the others are still copied. */
  const failed: string[] = [];

  for (const release of selected(await releases(source), since)) {
    const tag = release.tag_name;
    try {
      let mirror = mirrors.get(tag);
      if (!mirror) {
        console.log(`${tag}: creating the release`);
        mirror = (await github(target, 'POST', `/repos/${target.repo}/releases`, {
          tag_name: tag,
          // Where the tag goes when the target doesn't have it yet.
          target_commitish: branch,
          name: release.name ?? tag,
          body: '',
          prerelease: release.prerelease,
          make_latest: 'false',
        })) as Release;
        mirrors.set(tag, mirror);
        mirrored.push(mirror);
      }
      if (await copy(source, target, release, mirror, mirrored, work)) {
        complete.add(tag);
      }
    } catch (error) {
      console.error(`${tag}: ${error instanceof Error ? error.message : String(error)}`);
      failed.push(tag);
    }
  }

  // macrod installs from the release marked latest, so the mark moves only to
  // a release whose files are all there.
  const latest: string = (await github(source, 'GET', `/repos/${source.repo}/releases/latest`)).tag_name;
  const marked: string = (await github(target, 'GET', `/repos/${target.repo}/releases/latest`)).tag_name;
  if (latest !== marked && complete.has(latest)) {
    console.log(`${latest}: marking as latest`);
    await github(target, 'PATCH', `/repos/${target.repo}/releases/${(mirrors.get(latest) as Release).id}`, {
      make_latest: 'true',
    });
  }
  await rm(work, { recursive: true, force: true });
  if (failed.length > 0) {
    throw new Error(`could not mirror ${failed.join(', ')}; the next run tries again`);
  }
}
