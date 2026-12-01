import { describe, expect, it } from 'vitest';
import { DEFAULT_PROJECT_SETTINGS } from './project';
import {
  captureProjectSavedView,
  readProjectSavedView,
} from './project-saved-view';

describe('project saved views', () => {
  it('saves a tag filter and tag grouping', () => {
    const settings = {
      ...DEFAULT_PROJECT_SETTINGS,
      tags: [{ propertyDefinitionId: 'team-tags', optionId: 'eng' }],
      groupBy: 'tag' as const,
    };
    const captured = captureProjectSavedView(settings, 'all');
    expect(captured._unsafeUnwrap().settings).toEqual(settings);
    expect(readProjectSavedView(captured._unsafeUnwrap())).toEqual({
      config: captured._unsafeUnwrap(),
      issues: [],
    });
  });

  it('rejects a tag filter without its tag set', () => {
    const { issues } = readProjectSavedView({
      kind: 'projects',
      version: 1,
      scope: 'all',
      settings: { ...DEFAULT_PROJECT_SETTINGS, tags: ['eng'] },
    });
    expect(issues).not.toEqual([]);
  });

  it('reads views saved before tags without a tag filter', () => {
    const { tags: _tags, ...settings } = DEFAULT_PROJECT_SETTINGS;
    const { config, issues } = readProjectSavedView({
      kind: 'projects',
      version: 1,
      scope: 'all',
      settings,
    });
    expect(issues).toEqual([]);
    expect(config.settings.tags).toEqual([]);
  });
});
