// The bench's stand-ins on the stack's network. Start the stack with
// `--env-file crates/ai/suggestions/suggestion_generation/bench/stack.env` so the services
// point at them:
//
// - A Caddy container answers PostHog on `:8080`: `/flags` with `flags.json`,
//   which the bench writes before each section (generations read flags fresh
//   at each start), and accepts and drops analytics.
// - `email_rpc_stand_in` (crates/testing/email_rpc_stand_in) serves the email
//   service's internal gRPC API on `:8448` with the stack's email-service
//   certificate. `RecentMail` answers the persona's newest mail from
//   `inbox/{email}.json`, exactly the month read (`WINDOW_*`, the read the
//   finding step makes) from `window/{email}.json`, and exactly the sent read
//   (`SENT_*`) from `sent/{email}.json`, empty for a person written without
//   it; it refuses any other window or folder for that person, since the
//   files hold that month alone: the routines brief reads mail from Gmail or
//   Outlook, which seeded mail never reaches. Every other call, and a person
//   with no file, goes to the real email service.

import { existsSync, mkdirSync, rmSync, writeFileSync } from 'node:fs';
import { homedir } from 'node:os';
import { join, resolve } from 'node:path';

import { SENT_MESSAGES, SENT_TEXTS, WINDOW_DAYS, WINDOW_MESSAGES, WINDOW_SNIPPET_CHARS, WINDOW_TEXTS } from './personas';

const ALIAS = 'suggestions-bench-stub';
const IMAGE = 'caddy:2-alpine';
/** The mail stand-in's name on the network, which `stack.env` points `OVERRIDE_EMAIL_SERVICE_RPC_URL` at. */
const MAIL_ALIAS = 'suggestions-bench-mail';
const MAIL_BINARY = 'email_rpc_stand_in';
const REPO = resolve(import.meta.dir, '../../../../..');

/** The two window reads the mail stand-in answers from files: its `reads.json`. */
const SERVED_READS = {
  month: { days: WINDOW_DAYS, limit: WINDOW_MESSAGES, texts: WINDOW_TEXTS, snippet_chars: WINDOW_SNIPPET_CHARS },
  sent: { days: WINDOW_DAYS, limit: SENT_MESSAGES, texts: SENT_TEXTS, snippet_chars: WINDOW_SNIPPET_CHARS },
};

const CADDYFILE = `{
	auto_https off
	admin off
}
:8080 {
	handle /flags* {
		root * /srv
		rewrite * /flags.json
		# PostHog's client asks with POST; the file server answers only GET.
		method GET
		header Content-Type application/json
		file_server
	}
	respond \`{"status":1}\` 200
}
`;

/** Where an instance's stand-in keeps its files. */
export const stubDir = (instance: string) => join(homedir(), '.cache/suggestions-bench', instance, 'stub');

const container = (instance: string) => `macro-${instance}-suggestions-bench-stub`;
const mailContainer = (instance: string) => `macro-${instance}-suggestions-bench-mail`;

function docker(args: string[], allowFail = false) {
  const result = Bun.spawnSync(['docker', ...args], { stderr: 'pipe', stdout: 'pipe' });
  if (result.exitCode !== 0 && !allowFail) {
    throw new Error(`docker ${args.join(' ')}: ${result.stderr.toString().trim() || result.exitCode}`);
  }
  return result.stdout.toString().trim();
}

/** Start the stand-ins on `instance`'s network, or restart running ones. */
export function startStub(instance: string) {
  const dir = stubDir(instance);
  mkdirSync(join(dir, 'inbox'), { recursive: true });
  mkdirSync(join(dir, 'window'), { recursive: true });
  mkdirSync(join(dir, 'sent'), { recursive: true });
  writeFileSync(join(dir, 'Caddyfile'), CADDYFILE);
  writeFileSync(join(dir, 'reads.json'), JSON.stringify(SERVED_READS));
  if (!existsSync(join(dir, 'flags.json'))) writeFlags(instance, {});
  startMail(instance, dir);
  const name = container(instance);
  const running = docker(['ps', '-q', '--filter', `name=^${name}$`]);
  if (running) {
    // Caddy reads its file once; a changed one needs a restart.
    docker(['restart', name]);
    return;
  }
  docker(['rm', '-f', name], true);
  docker([
    'run', '-d', '--name', name, '--restart', 'unless-stopped',
    '--network', `macro-${instance}_services`, '--network-alias', ALIAS,
    '-v', `${dir}:/srv:ro`, '-v', `${join(dir, 'Caddyfile')}:/etc/caddy/Caddyfile:ro`,
    IMAGE,
  ]);
}

/**
 * Build `email_rpc_stand_in` on the host and run it the way the stack runs
 * its services: in the email service's runtime image with the binary, the
 * Nix store and its library path mounted, and the stack's internal-RPC
 * certificates (issued anew at each stack-up, so it always starts anew).
 */
function startMail(instance: string, dir: string) {
  const email = docker([
    'ps', '-q', '--filter', `label=com.docker.compose.project=macro-${instance}`,
    '--filter', 'label=com.docker.compose.service=email_service',
  ]);
  if (!email) throw new Error(`no email_service container is running on instance ${instance}`);
  const image = docker(['inspect', '-f', '{{.Config.Image}}', email]);
  const libraryPath = docker(['inspect', '-f', '{{range .Config.Env}}{{println .}}{{end}}', email])
    .split('\n')
    .find((line) => line.startsWith('LD_LIBRARY_PATH='));
  const binary = buildMail();
  const name = mailContainer(instance);
  docker(['rm', '-f', name], true);
  docker([
    'run', '-d', '--name', name, '--restart', 'unless-stopped',
    '--network', `macro-${instance}_services`, '--network-alias', MAIL_ALIAS,
    ...(libraryPath ? ['-e', libraryPath] : []),
    '-v', `${binary}:/app/${MAIL_BINARY}:ro`, '-v', '/nix/store:/nix/store:ro',
    '-v', `${dir}:/srv:ro`,
    '-v', `${join(REPO, 'infra/local/generated', instance, 'internal-rpc')}:/certs:ro`,
    '-v', `${join(REPO, 'infra/local/certs/ca.pem')}:/ca.pem:ro`,
    image,
    `/app/${MAIL_BINARY}`, '--mailboxes', '/srv', '--certificates', '/certs', '--ca-bundle', '/ca.pem',
  ]);
}

/** `cargo build` the mail stand-in and return its executable. */
function buildMail(): string {
  const result = Bun.spawnSync(
    ['cargo', 'build', '-p', MAIL_BINARY, '--bin', MAIL_BINARY, '--message-format=json-render-diagnostics'],
    { cwd: REPO, stderr: 'inherit', stdout: 'pipe' },
  );
  if (result.exitCode !== 0) throw new Error(`building ${MAIL_BINARY} failed`);
  const executable = result.stdout
    .toString()
    .split('\n')
    .filter((line) => line.startsWith('{'))
    .map((line) => JSON.parse(line) as { reason?: string; executable?: string | null })
    .find((message) => message.reason === 'compiler-artifact' && message.executable)?.executable;
  if (!executable) throw new Error(`cargo built no ${MAIL_BINARY} executable`);
  return executable;
}

export function stopStub(instance: string) {
  docker(['rm', '-f', container(instance)], true);
  docker(['rm', '-f', mailContainer(instance)], true);
}

/** Flags on for everyone, by key; every other flag is off. */
export function writeFlags(instance: string, on: Record<string, boolean>) {
  const flags = Object.fromEntries(
    Object.entries(on)
      .filter(([, enabled]) => enabled)
      .map(([key]) => [key, { key, enabled: true }]),
  );
  writeFileSync(join(stubDir(instance), 'flags.json'), JSON.stringify({ flags, errorsWhileComputingFlags: false }));
}

/** Serve `newest` as `email`'s newest mail, `month` as their mail of a window of days, and `sent` as what they sent in it. */
export function writeInbox(instance: string, email: string, newest: unknown, month: unknown, sent: unknown) {
  // A stand-in started before the month or sent read has no folder for it.
  for (const folder of ['window', 'sent']) mkdirSync(join(stubDir(instance), folder), { recursive: true });
  writeFileSync(join(stubDir(instance), 'inbox', `${email}.json`), JSON.stringify(newest));
  writeFileSync(join(stubDir(instance), 'window', `${email}.json`), JSON.stringify(month));
  writeFileSync(join(stubDir(instance), 'sent', `${email}.json`), JSON.stringify(sent));
}

export function clearInbox(instance: string, email: string) {
  for (const folder of ['inbox', 'window', 'sent']) rmSync(join(stubDir(instance), folder, `${email}.json`), { force: true });
}

/** Ask the PostHog stand-in, from inside the network, what it serves for `path`. */
export function probe(instance: string, path: string): string {
  return docker([
    'run', '--rm', '--network', `macro-${instance}_services`, 'alpine',
    'wget', '-qO-', `http://${ALIAS}:8080${path}`,
  ]);
}
