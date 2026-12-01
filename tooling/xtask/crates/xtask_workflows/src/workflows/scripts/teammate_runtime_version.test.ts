// The teammate runtime version check's rules. Run by xtask_workflows' tests.

import assert from 'node:assert/strict';
import { describe, test } from 'node:test';
import {
  changedTemplateKeys,
  compareVersions,
  formatVersion,
  type Input,
  parseVersion,
  verdict,
} from './teammate_runtime_version.ts';

function version(text: string) {
  const parsed = parseVersion(text);
  assert.ok(parsed, text);
  return parsed;
}

describe('parseVersion', () => {
  test('reads SemVer versions and prereleases', () => {
    assert.equal(formatVersion(version('0.2.0')), '0.2.0');
    assert.equal(formatVersion(version('1.0.0-rc.1')), '1.0.0-rc.1');
    assert.equal(version('12345678901234567890.0.0').major, 12345678901234567890n);
  });

  test('rejects anything else, build metadata included', () => {
    for (const text of ['0.2', 'v0.2.0', '01.2.0', '0.2.0+build.1', '1.0.0-01', '0.2.0-', '', 2, null]) {
      assert.equal(parseVersion(text), undefined, String(text));
    }
  });
});

describe('compareVersions', () => {
  test('orders by number, not text', () => {
    assert.ok(compareVersions(version('0.10.0'), version('0.9.0')) > 0);
    assert.ok(compareVersions(version('0.2.10'), version('0.2.9')) > 0);
    assert.ok(compareVersions(version('10.0.0'), version('9.9.9')) > 0);
    assert.equal(compareVersions(version('0.2.0'), version('0.2.0')), 0);
  });

  test('orders prereleases below their release, as SemVer does', () => {
    const ordered = [
      '1.0.0-alpha',
      '1.0.0-alpha.1',
      '1.0.0-alpha.beta',
      '1.0.0-beta',
      '1.0.0-beta.2',
      '1.0.0-beta.11',
      '1.0.0-rc.1',
      '1.0.0',
    ];
    for (let i = 1; i < ordered.length; i++) {
      assert.ok(compareVersions(version(ordered[i]), version(ordered[i - 1])) > 0, ordered[i]);
      assert.ok(compareVersions(version(ordered[i - 1]), version(ordered[i])) < 0, ordered[i]);
    }
  });
});

describe('changedTemplateKeys', () => {
  test('compares the dependency fields as values, ignoring key order and other fields', () => {
    const base = { name: 'a', version: '1', dependencies: { x: '1', y: '2' }, scripts: { a: 'b' } };
    assert.deepEqual(
      changedTemplateKeys(base, { ...base, name: 'b', scripts: {}, dependencies: { y: '2', x: '1' } }),
      [],
    );
    assert.deepEqual(changedTemplateKeys(base, { ...base, dependencies: { x: '1', y: '3' } }), ['dependencies']);
    assert.deepEqual(changedTemplateKeys(base, { ...base, overrides: { z: '1' } }), ['overrides']);
    assert.deepEqual(changedTemplateKeys({ ...base, workspaces: ['a'] }, base), ['workspaces']);
  });
});

describe('verdict', () => {
  const unchanged: Input = {
    base: '0.2.0',
    head: '0.2.0',
    runtimeChanged: false,
    templateKeys: [],
    changedFiles: [],
  };
  const changed: Input = {
    ...unchanged,
    runtimeChanged: true,
    changedFiles: ['packages/sdk/src/index.ts'],
  };

  test('passes an unchanged runtime without a bump', () => {
    assert.equal(verdict(unchanged).ok, true);
  });

  test('asks for a bump when the runtime changed and the version did not', () => {
    assert.deepEqual(verdict(changed), {
      ok: false,
      message:
        "packages/teammate/package.json: the teammate runtime changed (.#macro-agent-runtime's derivation " +
        'differs from the base\'s: packages/sdk/src/index.ts), so bump "version" from 0.2.0 to at least 0.2.1 ' +
        "(or 1.0.0 if the template's dependencies changed).",
    });
  });

  test('passes any greater version for a runtime change', () => {
    for (const head of ['0.2.1', '0.3.0', '1.0.0', '0.2.1-rc.1']) {
      assert.equal(verdict({ ...changed, head }).ok, true, head);
    }
  });

  test('refuses a lower version and says what it is', () => {
    const result = verdict({ ...changed, head: '0.1.9' });
    assert.equal(result.ok, false);
    assert.match(result.message, /to at least 0\.2\.1 \(or 1\.0\.0 .*\) \(it is 0\.1\.9\)\.$/);
  });

  test("asks for a release of a prerelease base, not the next patch", () => {
    const result = verdict({ ...changed, base: '1.0.0-rc.1', head: '1.0.0-rc.1' });
    assert.match(result.message, /from 1\.0\.0-rc\.1 to at least 1\.0\.0 \(or 2\.0\.0/);
    assert.equal(verdict({ ...changed, base: '1.0.0-rc.1', head: '1.0.0-rc.2' }).ok, true);
  });

  test('asks for a new major when the template dependencies changed', () => {
    const template = { ...changed, templateKeys: ['dependencies', 'overrides'] };
    assert.deepEqual(verdict({ ...template, head: '0.3.0' }), {
      ok: false,
      message:
        "packages/teammate/package.json: the template's dependencies changed " +
        '(packages/starter-agent/package.json: dependencies, overrides), so bump "version" from 0.2.0 ' +
        'to at least 1.0.0 (it is 0.3.0).',
    });
    assert.equal(verdict({ ...template, head: '1.0.0' }).ok, true);
    assert.equal(verdict({ ...template, head: '1.0.0-rc.1' }).ok, true);
  });

  test('explains a version that is not SemVer', () => {
    const result = verdict({ ...changed, head: '0.3' });
    assert.equal(result.ok, false);
    assert.match(result.message, /at least 0\.2\.1 .*It is "0\.3", which is not a SemVer version/);
  });
});
