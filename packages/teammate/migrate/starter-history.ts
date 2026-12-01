/**
 * Writes `starter-history.json`: what any version of the starter template
 * ever held, from this monorepo's git history. `thin.ts` drops a file the
 * template put in a teammate's repository, and names one whose contents no
 * template version had (the teammate or its owner changed it).
 *
 *   bun migrate/starter-history.ts   (from packages/teammate)
 *
 * Run it again whenever `packages/starter-agent` changes; `thin.test.ts`
 * fails until you do.
 */
import { join } from 'node:path';
import { manifestId } from './thin.ts';

const prefixes = ['packages/starter-agent/', 'agent-teammates/starter-agent/'];
/** Paths an agent's own repository keeps: never counted as the template's. */
const owned = new Set([
  'AGENT.md',
  'agent.json',
  'config',
  'capabilities',
  'state',
]);

const git = async (...args: string[]): Promise<string> => {
  // Pathspecs are the monorepo's, wherever this runs from.
  const child = Bun.spawn(['git', ...args], {
    cwd: join(import.meta.dir, '..', '..', '..'),
    stdout: 'pipe',
    stderr: 'inherit',
  });
  const [out, code] = await Promise.all([
    new Response(child.stdout).text(),
    child.exited,
  ]);
  if (code !== 0) throw new Error(`git ${args.join(' ')} exited ${code}`);
  return out;
};

export type StarterHistory = {
  /** Every blob id any template version held. */
  readonly blobs: readonly string[];
  /** Top-level names the template put in a repository, minus what it owns. */
  readonly topLevel: readonly string[];
  /** The capabilities the old template carried in `behavior/capabilities`. */
  readonly capabilities: readonly string[];
  /** Every template `package.json`, whatever teammate version it names. */
  readonly manifests: readonly string[];
  /** Every heading any template's `AGENT.md` had, but the standing one. */
  readonly charterHeadings: readonly string[];
};

export const starterHistory = async (): Promise<StarterHistory> => {
  // A shallow clone's truncated history would forget old template files.
  if ((await git('rev-parse', '--is-shallow-repository')).trim() !== 'false')
    throw new Error(
      'the template history needs a full clone: git fetch --unshallow'
    );
  const commits = (await git('log', '--format=%H', 'HEAD', '--', ...prefixes))
    .split('\n')
    .filter((line) => line !== '');
  if (commits.length === 0)
    throw new Error(`no commit touches ${prefixes.join(', ')}`);
  const blobs = new Set<string>();
  const topLevel = new Set<string>();
  const capabilities = new Set<string>();
  const manifests = new Set<string>();
  const charterHeadings = new Set<string>();
  for (const commit of commits) {
    const listing = await git('ls-tree', '-r', '-z', commit, '--', ...prefixes);
    for (const record of listing.split('\0')) {
      const match = /^\d+ blob ([0-9a-f]+)\t(.+)$/.exec(record);
      if (match === null) continue;
      const [, blob = '', full = ''] = match;
      const prefix = prefixes.find((candidate) => full.startsWith(candidate));
      if (prefix === undefined) continue;
      const path = full.slice(prefix.length);
      blobs.add(blob);
      const top = path.split('/')[0] ?? '';
      if (!owned.has(top)) topLevel.add(top);
      const capability = /^behavior\/capabilities\/([^/]+)\//.exec(path)?.[1];
      if (capability !== undefined) capabilities.add(capability);
      if (path === 'AGENT.md')
        for (const heading of (await git('cat-file', 'blob', blob)).matchAll(
          /^#{1,2} .*$/gm
        ))
          if (heading[0].trimEnd() !== '## Standing instructions')
            charterHeadings.add(heading[0].trimEnd());
      if (path === 'package.json')
        manifests.add(
          manifestId(
            new TextEncoder().encode(await git('cat-file', 'blob', blob))
          )
        );
    }
  }
  return {
    blobs: [...blobs].sort(),
    topLevel: [...topLevel].sort(),
    capabilities: [...capabilities].sort(),
    manifests: [...manifests].filter((id) => id !== '').sort(),
    charterHeadings: [...charterHeadings].sort(),
  };
};

if (import.meta.main) {
  const file = join(import.meta.dir, 'starter-history.json');
  await Bun.write(file, `${JSON.stringify(await starterHistory(), null, 2)}\n`);
  console.log(`wrote ${file}`);
}
