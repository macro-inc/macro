#!/usr/bin/env bun
/**
 * agent-language accept <file|->
 * agent-language analyze [--config <config.json>] <file|->
 *
 * Prints the verdict as text (or JSON with --json) and exits 0 when the
 * program is accepted/analyzable, 1 when it is rejected, 2 on bad usage.
 */

import { readFileSync } from 'node:fs';
import { join } from 'node:path';
import { accept } from './accept';
import { analyze } from './analyze';
import { ConfigError, loadConfig } from './config';
import type { Diagnostic } from './language';

const USAGE = `usage:
  agent-language accept [--json] <file|->
  agent-language analyze [--json] [--config <config.json>] <file|->`;

const DEFAULT_CONFIG = join(import.meta.dir, '..', 'config', 'sdk-slice.json');

function readSource(path: string): string {
  return path === '-' ? readFileSync(0, 'utf8') : readFileSync(path, 'utf8');
}

function printErrors(file: string, errors: Diagnostic[]): void {
  for (const e of errors)
    console.log(
      `rejected ${file}:${e.line}:${e.column} [${e.rule}] ${e.message}`
    );
}

function main(argv: string[]): number {
  const [command, ...rest] = argv;
  let json = false;
  let configPath = DEFAULT_CONFIG;
  const files: string[] = [];
  for (let i = 0; i < rest.length; i++) {
    const arg = rest[i]!;
    if (arg === '--json') json = true;
    else if (arg === '--config') configPath = rest[++i] ?? '';
    else files.push(arg);
  }
  if (
    (command !== 'accept' && command !== 'analyze') ||
    files.length !== 1 ||
    !configPath
  ) {
    console.error(USAGE);
    return 2;
  }
  const file = files[0]!;
  let source: string;
  try {
    source = readSource(file);
  } catch (error) {
    console.error(
      `can't read ${file}: ${error instanceof Error ? error.message : error}`
    );
    return 2;
  }

  if (command === 'accept') {
    const result = accept(source);
    if (json) console.log(JSON.stringify(result, null, 2));
    else if (result.ok) console.log(`accepted ${file}`);
    else printErrors(file, result.errors);
    return result.ok ? 0 : 1;
  }

  let config;
  try {
    config = loadConfig(configPath);
  } catch (error) {
    if (error instanceof ConfigError) {
      console.error(`bad config ${configPath}: ${error.message}`);
      return 2;
    }
    throw error;
  }
  const result = analyze(source, config);
  if (json) console.log(JSON.stringify(result, null, 2));
  else if (result.ok) {
    console.log(
      `analyzable ${file}: may call ${result.calls.length} method(s)`
    );
    for (const call of result.calls) {
      const via = call.receivers.length
        ? ` (on ${call.receivers.join(', ')})`
        : '';
      const at = call.locations.map((l) => `${l.line}:${l.column}`).join(' ');
      console.log(`  ${call.method}${via}  at ${at}`);
    }
  } else printErrors(file, result.errors);
  return result.ok ? 0 : 1;
}

process.exit(main(process.argv.slice(2)));
