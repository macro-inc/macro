import { SERVER_HOSTS } from '@core/constant/servers';
import { displayImageUrl } from '@core/util/imageProxy';
import { describe, expect, it } from 'vitest';
import { pullRequestImageSource } from './pr-image-source';

describe('pullRequestImageSource', () => {
  const pullRequestId = '0198c7a4-5f3e-7b21-9a0d-2c4e6f8a1b3c';
  const route = (src: string) =>
    `${SERVER_HOSTS['document-storage-service']}/github_pull_requests/${pullRequestId}/image?url=${encodeURIComponent(src)}`;

  it('loads every GitHub attachment URL through the pull request, with credentials', () => {
    for (const src of [
      'https://github.com/user-attachments/assets/e219d3e6-d2cd-4222-8f04-9838f84db1a3',
      'https://github.com/macro-inc/macro/assets/50156/e219d3e6-d2cd-4222-8f04-9838f84db1a3',
      'https://private-user-images.githubusercontent.com/50156/670603650-e219d3e6-d2cd-4222-8f04-9838f84db1a3.png?jwt=expired',
    ]) {
      expect(
        pullRequestImageSource({ pullRequestId, native: false }, src)
      ).toEqual({
        src: route(src),
        credentials: true,
      });
    }
  });

  it('keeps other images on their usual display URL', () => {
    for (const src of [
      'https://example.com/shot.png',
      'https://github.com/user-attachments/assets/not-an-attachment-id',
      'https://github.com.example.com/user-attachments/assets/e219d3e6-d2cd-4222-8f04-9838f84db1a3',
      'http://github.com/user-attachments/assets/e219d3e6-d2cd-4222-8f04-9838f84db1a3',
      'https://github.com:8443/user-attachments/assets/e219d3e6-d2cd-4222-8f04-9838f84db1a3',
      'https://github.com/macro-inc/macro/blob/pr-assets/shot.png?raw=true',
      'not a url',
    ]) {
      expect(
        pullRequestImageSource({ pullRequestId, native: false }, src)
      ).toEqual({
        src: displayImageUrl(src),
        credentials: false,
      });
    }
  });

  it('uses the image proxy in the native apps and before the page loads', () => {
    const attachment =
      'https://github.com/user-attachments/assets/e219d3e6-d2cd-4222-8f04-9838f84db1a3';
    const proxied = { src: displayImageUrl(attachment), credentials: false };
    expect(
      pullRequestImageSource({ pullRequestId, native: true }, attachment)
    ).toEqual(proxied);
    expect(
      pullRequestImageSource(
        { pullRequestId: undefined, native: false },
        attachment
      )
    ).toEqual(proxied);
  });
});
