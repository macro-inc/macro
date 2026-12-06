// Runs in the @npm repository after `bun install`: writes `stamp` (a hash of
// what the install read) and `links.json` (the node_modules directories and the
// links in them that point at workspace packages). See bun_install.bzl.
//
// usage: bun npm_finalize.mjs <repo dir> <bun version> <flags> <workspaces json> <input files...>

import { createHash } from 'node:crypto';
import { existsSync, lstatSync, readdirSync, readFileSync, readlinkSync, writeFileSync } from 'node:fs';
import { dirname, join, relative, resolve, sep } from 'node:path';

const [repoArg, bunVersion, flags, workspacesJson, ...inputs] = process.argv.slice(2);
const repo = resolve(repoArg);
const workspaces = JSON.parse(workspacesJson);

const hash = createHash('sha256');
hash.update(`bun ${bunVersion}\0flags ${flags}\0`);
for (const input of inputs) {
  hash.update(`${input}\0`);
  hash.update(readFileSync(join(repo, input)));
  hash.update('\0');
}
writeFileSync(join(repo, 'stamp'), `${hash.digest('hex')}\n`);

const nodeModulesDirs = ['node_modules', ...workspaces.map((ws) => `${ws}/node_modules`)].filter(
  (dir) => existsSync(join(repo, dir))
);

/** Workspace links: a symlink whose target is in the repo but in no node_modules. */
const workspaceLinks = [];
const visit = (rel) => {
  const path = join(repo, rel);
  if (!lstatSync(path).isSymbolicLink()) return;
  const target = relative(repo, resolve(dirname(path), readlinkSync(path)));
  if (target.startsWith('..') || target.split(sep).includes('node_modules')) return;
  workspaceLinks.push([rel, target]);
};
for (const dir of nodeModulesDirs) {
  for (const entry of readdirSync(join(repo, dir))) {
    const rel = `${dir}/${entry}`;
    if (entry.startsWith('@') && lstatSync(join(repo, rel)).isDirectory()) {
      for (const scoped of readdirSync(join(repo, rel))) visit(`${rel}/${scoped}`);
    } else {
      visit(rel);
    }
  }
}
workspaceLinks.sort(([a], [b]) => (a < b ? -1 : a > b ? 1 : 0));

writeFileSync(
  join(repo, 'links.json'),
  `${JSON.stringify({ node_modules_dirs: nodeModulesDirs, workspace_links: workspaceLinks }, null, 1)}\n`
);
console.log(`npm: ${nodeModulesDirs.length} node_modules dirs, ${workspaceLinks.length} workspace links`);
