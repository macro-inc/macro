// The teammate template contract check's rules. Run by xtask_workflows' tests.

import assert from 'node:assert/strict';
import { describe, test } from 'node:test';
import { changedTemplateKeys, type Input, parseVersion, verdict } from './teammate_runtime_version.ts';

describe('parseVersion', () => {
  test('reads plain major.minor.patch', () => {
    assert.deepEqual(parseVersion('0.2.0'), { major: 0n, minor: 2n, patch: 0n });
    assert.equal(parseVersion('12345678901234567890.0.0')?.major, 12345678901234567890n);
  });

  test('rejects anything else, prereleases and build metadata included', () => {
    for (const text of ['0.2', 'v0.2.0', '01.2.0', '0.2.0+build.1', '1.0.0-rc.1', '', 2, null]) {
      assert.equal(parseVersion(text), undefined, String(text));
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
    baseTeammate: { version: '0.2.0', muppetApi: 5, dependencies: { a: '1' } },
    headTeammate: { version: '0.2.0', muppetApi: 5, dependencies: { a: '1' } },
    baseTemplate: { name: 'starter', dependencies: { x: '1' } },
    headTemplate: { name: 'starter', dependencies: { x: '1' } },
  };
  const template: Input = { ...unchanged, headTemplate: { name: 'starter', dependencies: { x: '2' } } };

  test('passes ordinary changes without a bump, the teammate dependencies included', () => {
    assert.equal(verdict(unchanged).ok, true);
    assert.equal(
      verdict({ ...unchanged, headTeammate: { ...unchanged.headTeammate, dependencies: { a: '2' } } }).ok,
      true,
    );
    assert.equal(verdict({ ...unchanged, headTemplate: { name: 'renamed', dependencies: { x: '1' } } }).ok, true);
  });

  test('asks for the next major when the template dependencies changed', () => {
    assert.deepEqual(verdict(template), {
      ok: false,
      message:
        'packages/teammate/package.json: bump "version" from 0.2.0 to 1.0.0: the template\'s ' +
        'dependencies changed (packages/starter-agent/package.json: dependencies).',
    });
    for (const version of ['0.3.0', '0.2.0']) {
      assert.equal(verdict({ ...template, headTeammate: { ...template.headTeammate, version } }).ok, false, version);
    }
    assert.equal(verdict({ ...template, headTeammate: { ...template.headTeammate, version: '1.0.0' } }).ok, true);
  });

  test('asks for the next major when muppetApi changed, with every reason', () => {
    const api: Input = { ...template, headTeammate: { ...template.headTeammate, muppetApi: 6 } };
    assert.deepEqual(verdict(api), {
      ok: false,
      message:
        'packages/teammate/package.json: bump "version" from 0.2.0 to 1.0.0: the template\'s ' +
        'dependencies changed (packages/starter-agent/package.json: dependencies), and "muppetApi" ' +
        'changed from 5 to 6.',
    });
    assert.equal(verdict({ ...api, headTeammate: { ...api.headTeammate, version: '1.0.0' } }).ok, true);
  });

  test('refuses a version that is not plain major.minor.patch', () => {
    const result = verdict({ ...unchanged, headTeammate: { ...unchanged.headTeammate, version: '0.3.0-rc.1' } });
    assert.equal(result.ok, false);
    assert.match(result.message, /"version" "0\.3\.0-rc\.1" must be major\.minor\.patch/);
  });

  const bumped = (version: string): Input => ({
    ...unchanged,
    headTeammate: { ...unchanged.headTeammate, version },
  });

  test('passes a new major or minor at patch 0', () => {
    for (const version of ['0.3.0', '1.0.0', '2.0.0']) {
      assert.equal(verdict(bumped(version)).ok, true, version);
    }
  });

  test('leaves patches to the release workflow', () => {
    assert.deepEqual(verdict(bumped('0.2.1')), {
      ok: false,
      message:
        'packages/teammate/package.json: set "version" back to 0.2.0: the Teammate runtime release ' +
        'numbers patches on main, so a pull request changes only the major or minor.',
    });
    assert.deepEqual(verdict(bumped('0.3.1')), {
      ok: false,
      message:
        'packages/teammate/package.json: set "version" to 0.3.0: a new major or minor starts at ' +
        'patch 0, and the Teammate runtime release numbers patches on main.',
    });
    assert.equal(verdict(bumped('1.0.2')).ok, false);
  });

  test('refuses a lower version', () => {
    for (const version of ['0.1.0', '0.1.9']) {
      assert.deepEqual(verdict(bumped(version)), {
        ok: false,
        message: `packages/teammate/package.json: "version" ${version} is lower than the base's 0.2.0; set it back to 0.2.0, or raise the major or minor.`,
      });
    }
  });
});
