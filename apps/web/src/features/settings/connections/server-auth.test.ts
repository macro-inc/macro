import { ThrownResultError } from '@core/util/result';
import { describe, expect, it } from 'vitest';
import {
  buildApiKeyAuthInput,
  buildServerAuthInput,
  serverDescription,
  serverErrorMessage,
} from './server-auth';

describe('buildServerAuthInput', () => {
  it('omits auth for OAuth mode', () => {
    expect(
      buildServerAuthInput('oauth', 'ignored', 'X-API-Key')
    ).toBeUndefined();
  });

  it('builds a Bearer API key payload when headerName is blank', () => {
    expect(buildServerAuthInput('apiKey', '  sk_test_123  ', '   ')).toEqual({
      type: 'apiKey',
      apiKey: 'sk_test_123',
    });
  });

  it('includes trimmed headerName when a custom header is supplied', () => {
    expect(buildApiKeyAuthInput('sk_test_123', '  X-API-Key  ')).toEqual({
      type: 'apiKey',
      apiKey: 'sk_test_123',
      headerName: 'X-API-Key',
    });
  });
});

describe('serverDescription', () => {
  it('leaves OAuth and untagged servers as their URL subtitle', () => {
    expect(serverDescription('mcp.example.com/mcp', undefined)).toBe(
      'mcp.example.com/mcp'
    );
    expect(serverDescription('mcp.example.com/mcp', { type: 'oauth' })).toBe(
      'mcp.example.com/mcp'
    );
  });

  it('appends API key metadata for static-auth servers', () => {
    expect(serverDescription('mcp.example.com/mcp', { type: 'apiKey' })).toBe(
      'mcp.example.com/mcp · API key'
    );
    expect(
      serverDescription('mcp.example.com/mcp', {
        type: 'apiKey',
        headerName: 'X-API-Key',
      })
    ).toBe('mcp.example.com/mcp · API key (X-API-Key)');
  });
});

describe('serverErrorMessage', () => {
  it('surfaces specific 400 validation messages', () => {
    const error = new ThrownResultError([
      {
        code: 'HTTP_ERROR',
        status: 400,
        message: 'custom header name is reserved',
      },
    ]);
    expect(serverErrorMessage(error, 'Failed to add server')).toBe(
      'custom header name is reserved'
    );
  });

  it('falls back for generic HTTP errors or non-400 errors', () => {
    expect(
      serverErrorMessage(
        new ThrownResultError([
          {
            code: 'HTTP_ERROR',
            status: 400,
            message: 'HTTP error! status: 400',
          },
        ]),
        'Failed to add server'
      )
    ).toBe('Failed to add server');
    expect(
      serverErrorMessage(
        new ThrownResultError([{ code: 'SERVER_ERROR', message: 'Internal' }]),
        'Failed to add server'
      )
    ).toBe('Failed to add server');
    expect(serverErrorMessage(new Error('boom'), 'Failed to add server')).toBe(
      'Failed to add server'
    );
  });
});
