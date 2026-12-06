// The bench's stand-in on the stack's network: a Caddy container that
// answers for PostHog and for one email_service route. Start the stack with
// `--env-file crates/ai/suggestions/suggestion_generation/bench/stack.env` so the services
// point at it:
//
// - `:8080` answers PostHog's `/flags` with `flags.json`, which the bench
//   writes before each section (generations read flags fresh at each start),
//   and accepts and drops analytics.
// - `:8081` answers `/internal/recent_messages/macro|{email}` with the
//   persona's newest mail from `inbox/{email}.json`, and the same route
//   asked for the month (`?days=30&limit=500&texts=100&snippet_chars=500`,
//   the read the finding step makes) with it from `window/{email}.json`, and
//   refuses any other window for that person, since the file holds that month
//   alone: the routines brief reads mail from Gmail or Outlook, which seeded
//   mail never reaches. The month of their sent mail
//   (`&folder=sent`, at most `SENT_MESSAGES` with text for the newest
//   `SENT_TEXTS`) comes from `sent/{email}.json`, empty for a person written
//   without it. All their mail of the month (`&folder=all`, at most
//   `MAILBOX_MESSAGES`, no text), the read that draws Email routines, comes
//   from `mailbox/{email}.json`. Any other folder or window of them is
//   refused. Every other request, and a person with no file, goes to the
//   real email_service.

import { existsSync, mkdirSync, rmSync, writeFileSync } from 'node:fs';
import { homedir } from 'node:os';
import { join } from 'node:path';

import { MAILBOX_MESSAGES, SENT_MESSAGES, SENT_TEXTS, WINDOW_DAYS, WINDOW_MESSAGES, WINDOW_SNIPPET_CHARS, WINDOW_TEXTS } from './personas';

const ALIAS = 'suggestions-bench-stub';
const IMAGE = 'caddy:2-alpine';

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
:8081 {
	# The regexp's capture is set only once its matcher has run, so the file
	# check is a second matcher inside the first one's handler.
	@recent path_regexp user ^/internal/recent_messages/macro\\|(.+)$
	handle @recent {
		root * /srv
		# A sent read matches the inbox window's keys too: it goes first.
		@sent {
			query days=${WINDOW_DAYS} limit=${SENT_MESSAGES} texts=${SENT_TEXTS} snippet_chars=${WINDOW_SNIPPET_CHARS} folder=sent
			file /sent/{re.user.1}.json
		}
		handle @sent {
			rewrite * /sent/{re.user.1}.json
			header Content-Type application/json
			file_server
		}
		@mailbox {
			query days=${WINDOW_DAYS} limit=${MAILBOX_MESSAGES} texts=0 snippet_chars=${WINDOW_SNIPPET_CHARS} folder=all
			file /mailbox/{re.user.1}.json
		}
		handle @mailbox {
			rewrite * /mailbox/{re.user.1}.json
			header Content-Type application/json
			file_server
		}
		@otherFolder {
			query folder=*
			file /window/{re.user.1}.json
		}
		handle @otherFolder {
			respond "the bench's stand-in serves only folder=sent with days=${WINDOW_DAYS}&limit=${SENT_MESSAGES}&texts=${SENT_TEXTS}&snippet_chars=${WINDOW_SNIPPET_CHARS}, and folder=all with days=${WINDOW_DAYS}&limit=${MAILBOX_MESSAGES}&texts=0&snippet_chars=${WINDOW_SNIPPET_CHARS}" 400
		}
		@window {
			query days=${WINDOW_DAYS} limit=${WINDOW_MESSAGES} texts=${WINDOW_TEXTS} snippet_chars=${WINDOW_SNIPPET_CHARS}
			file /window/{re.user.1}.json
		}
		handle @window {
			rewrite * /window/{re.user.1}.json
			header Content-Type application/json
			file_server
		}
		@otherWindow {
			query days=*
			file /window/{re.user.1}.json
		}
		handle @otherWindow {
			respond "the bench's stand-in serves only days=${WINDOW_DAYS}&limit=${WINDOW_MESSAGES}&texts=${WINDOW_TEXTS}&snippet_chars=${WINDOW_SNIPPET_CHARS}" 400
		}
		@inbox {
			not query days=*
			file /inbox/{re.user.1}.json
		}
		handle @inbox {
			rewrite * /inbox/{re.user.1}.json
			header Content-Type application/json
			file_server
		}
		handle {
			reverse_proxy email-service:8080
		}
	}
	handle {
		reverse_proxy email-service:8080
	}
}
`;

/** Where an instance's stand-in keeps its files. */
export const stubDir = (instance: string) => join(homedir(), '.cache/suggestions-bench', instance, 'stub');

const container = (instance: string) => `macro-${instance}-suggestions-bench-stub`;

function docker(args: string[], allowFail = false) {
  const result = Bun.spawnSync(['docker', ...args], { stderr: 'pipe', stdout: 'pipe' });
  if (result.exitCode !== 0 && !allowFail) {
    throw new Error(`docker ${args.join(' ')}: ${result.stderr.toString().trim() || result.exitCode}`);
  }
  return result.stdout.toString().trim();
}

/** Start the stand-in on `instance`'s network, or leave a running one be. */
export function startStub(instance: string) {
  const dir = stubDir(instance);
  mkdirSync(join(dir, 'inbox'), { recursive: true });
  mkdirSync(join(dir, 'window'), { recursive: true });
  mkdirSync(join(dir, 'sent'), { recursive: true });
  mkdirSync(join(dir, 'mailbox'), { recursive: true });
  writeFileSync(join(dir, 'Caddyfile'), CADDYFILE);
  if (!existsSync(join(dir, 'flags.json'))) writeFlags(instance, {});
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

export function stopStub(instance: string) {
  docker(['rm', '-f', container(instance)], true);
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

/** Serve `newest` as `email`'s newest mail, `month` as their mail of a window of days, `sent` as what they sent in it, and `mailbox` as all of it. */
export function writeInbox(instance: string, email: string, newest: unknown, month: unknown, sent: unknown, mailbox: unknown) {
  // A stand-in started before the month, sent or mailbox read has no folder for it.
  for (const folder of ['window', 'sent', 'mailbox']) mkdirSync(join(stubDir(instance), folder), { recursive: true });
  writeFileSync(join(stubDir(instance), 'inbox', `${email}.json`), JSON.stringify(newest));
  writeFileSync(join(stubDir(instance), 'window', `${email}.json`), JSON.stringify(month));
  writeFileSync(join(stubDir(instance), 'sent', `${email}.json`), JSON.stringify(sent));
  writeFileSync(join(stubDir(instance), 'mailbox', `${email}.json`), JSON.stringify(mailbox));
}

export function clearInbox(instance: string, email: string) {
  for (const folder of ['inbox', 'window', 'sent', 'mailbox']) rmSync(join(stubDir(instance), folder, `${email}.json`), { force: true });
}

/** Ask the stand-in, from inside the network, what it serves for `path` on `port`. */
export function probe(instance: string, port: number, path: string): string {
  return docker([
    'run', '--rm', '--network', `macro-${instance}_services`, 'alpine',
    'wget', '-qO-', `http://${ALIAS}:${port}${path}`,
  ]);
}
