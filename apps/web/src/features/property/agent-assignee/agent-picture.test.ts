import { MACRO_AGENT_PRINCIPAL_ID } from '@core/constant/macroAgent';
import { describe, expect, it } from 'vitest';
import { agentPicture } from './agent-picture';

const RESEARCH = 'bot|00000000-0000-0000-0000-0000000000r2';

describe('agentPicture', () => {
  it('shows an agent its own photo, with its initial behind it', () => {
    expect(
      agentPicture({
        id: RESEARCH,
        name: 'research bot',
        photoUrl: 'https://example.com/research.png',
      })
    ).toEqual({
      kind: 'photo',
      url: 'https://example.com/research.png',
      initial: 'R',
    });
  });

  it('shows an agent without a photo its initial, as a person gets', () => {
    expect(agentPicture({ id: RESEARCH, name: 'research bot' })).toEqual({
      kind: 'initial',
      initial: 'R',
    });
    expect(
      agentPicture({ id: RESEARCH, name: 'Research', photoUrl: '' })
    ).toEqual({ kind: 'initial', initial: 'R' });
  });

  it('leaves the avatar blank while the name loads, never a stand-in letter', () => {
    expect(agentPicture({ id: RESEARCH, name: undefined })).toEqual({
      kind: 'initial',
      initial: '',
    });
    expect(
      agentPicture({
        id: RESEARCH,
        name: undefined,
        photoUrl: 'https://example.com/research.png',
      })
    ).toEqual({
      kind: 'photo',
      url: 'https://example.com/research.png',
      initial: '',
    });
  });

  it("keeps Macro's own mark, photo or not", () => {
    expect(
      agentPicture({
        id: MACRO_AGENT_PRINCIPAL_ID,
        name: 'Macro',
        photoUrl: 'https://example.com/macro.png',
      }).kind
    ).toBe('mark');
  });
});
