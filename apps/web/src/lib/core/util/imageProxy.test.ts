import { describe, expect, it } from 'vitest';
import { SERVER_HOSTS } from '../constant/servers';
import {
  displayImageUrl,
  githubRawImageUrl,
  isSessionImageUrl,
  proxyImageUrl,
  pullRequestImageUrl,
} from './imageProxy';

describe('githubRawImageUrl', () => {
  it('rewrites a blob link with ?raw=true to the raw file host', () => {
    expect(
      githubRawImageUrl(
        'https://github.com/macro-inc/macro/blob/pr-assets/time-range-timeline/typed-1-all-day.png?raw=true'
      )
    ).toBe(
      'https://raw.githubusercontent.com/macro-inc/macro/pr-assets/time-range-timeline/typed-1-all-day.png'
    );
  });

  it('strips refs/heads from a /raw/ redirect', () => {
    expect(
      githubRawImageUrl(
        'https://github.com/macro-inc/macro/raw/refs/heads/pr-assets/time-range-timeline/typed-1-all-day.png'
      )
    ).toBe(
      'https://raw.githubusercontent.com/macro-inc/macro/pr-assets/time-range-timeline/typed-1-all-day.png'
    );
  });

  it('leaves user-attachment and already-raw URLs alone', () => {
    const attachment =
      'https://github.com/user-attachments/assets/1ac88ed4-ef69-4b5f-847b-02bd105ffdd4';
    const raw =
      'https://raw.githubusercontent.com/macro-inc/macro/pr-assets/shot.png';
    expect(githubRawImageUrl(attachment)).toBe(attachment);
    expect(githubRawImageUrl(raw)).toBe(raw);
  });
});

describe('displayImageUrl', () => {
  it('proxies a rewritten GitHub blob image', () => {
    const src =
      'https://github.com/macro-inc/macro/blob/pr-assets/shot.png?raw=true';
    expect(displayImageUrl(src)).toBe(
      `${SERVER_HOSTS['image-proxy-service']}/proxy?url=${encodeURIComponent(
        'https://raw.githubusercontent.com/macro-inc/macro/pr-assets/shot.png'
      )}`
    );
  });

  it('loads a static file directly instead of through the proxy', () => {
    const src = `${SERVER_HOSTS['static-file']}/file/299c189c-df42-4a9a-b42b-7220264b607b`;
    expect(displayImageUrl(src)).toBe(src);
  });

  it('loads public Klipy GIFs directly without proxy authentication', () => {
    const src = 'https://static.klipy.com/media/example/medium.gif';
    expect(displayImageUrl(src)).toBe(src);
  });

  it('does not bypass the proxy for a host impersonating Klipy', () => {
    const src = 'https://static.klipy.com.example.com/medium.gif';
    expect(displayImageUrl(src)).toBe(
      `${SERVER_HOSTS['image-proxy-service']}/proxy?url=${encodeURIComponent(src)}`
    );
  });

  it('proxies a host that only begins like the static file host', () => {
    const src = `${SERVER_HOSTS['static-file']}.example.com/shot.png`;
    expect(displayImageUrl(src)).toBe(
      `${SERVER_HOSTS['image-proxy-service']}/proxy?url=${encodeURIComponent(src)}`
    );
  });

  it('leaves data URLs unchanged', () => {
    expect(proxyImageUrl('data:image/png;base64,AAAA')).toBe(
      'data:image/png;base64,AAAA'
    );
  });
});

describe('pullRequestImageUrl', () => {
  const pullRequestId = '0198c7a4-5f3e-7b21-9a0d-2c4e6f8a1b3c';
  const route = (src: string) =>
    `${SERVER_HOSTS['document-storage-service']}/github_pull_requests/${pullRequestId}/image?url=${encodeURIComponent(src)}`;

  it('loads every GitHub attachment URL through the pull request', () => {
    for (const src of [
      'https://github.com/user-attachments/assets/e219d3e6-d2cd-4222-8f04-9838f84db1a3',
      'https://github.com/macro-inc/macro/assets/50156/e219d3e6-d2cd-4222-8f04-9838f84db1a3',
      'https://private-user-images.githubusercontent.com/50156/670603650-e219d3e6-d2cd-4222-8f04-9838f84db1a3.png?jwt=expired',
    ]) {
      expect(pullRequestImageUrl(pullRequestId, src)).toBe(route(src));
    }
  });

  it('keeps other images on the image proxy', () => {
    for (const src of [
      'https://example.com/shot.png',
      'https://github.com/user-attachments/assets/not-an-attachment-id',
      'https://github.com.example.com/user-attachments/assets/e219d3e6-d2cd-4222-8f04-9838f84db1a3',
      'http://github.com/user-attachments/assets/e219d3e6-d2cd-4222-8f04-9838f84db1a3',
      'https://github.com/macro-inc/macro/blob/pr-assets/shot.png?raw=true',
    ]) {
      expect(pullRequestImageUrl(pullRequestId, src)).toBe(
        displayImageUrl(src)
      );
    }
  });
});

describe('isSessionImageUrl', () => {
  it('recognizes proxied and pull request image URLs and nothing else', () => {
    const src = 'https://example.com/shot.png';
    const attachment =
      'https://github.com/user-attachments/assets/e219d3e6-d2cd-4222-8f04-9838f84db1a3';
    expect(isSessionImageUrl(proxyImageUrl(src))).toBe(true);
    expect(isSessionImageUrl(pullRequestImageUrl('pr-1', attachment))).toBe(
      true
    );
    expect(isSessionImageUrl(src)).toBe(false);
    expect(isSessionImageUrl(attachment)).toBe(false);
    expect(
      isSessionImageUrl(
        `${SERVER_HOSTS['document-storage-service']}/github_pull_requests/pr-1/changes`
      )
    ).toBe(false);
    expect(
      isSessionImageUrl(`${SERVER_HOSTS['static-file']}/file/299c189c`)
    ).toBe(false);
    expect(isSessionImageUrl('data:image/png;base64,AAAA')).toBe(false);
  });
});
