import { createHash, randomUUID } from 'node:crypto';
import { createReadStream } from 'node:fs';
import { Readable } from 'node:stream';
import {
  CloudFrontClient,
  CreateInvalidationCommand,
} from '@aws-sdk/client-cloudfront';
import {
  CopyObjectCommand,
  GetObjectCommand,
  ListObjectsV2Command,
  PutObjectCommand,
  S3Client,
  S3ServiceException,
} from '@aws-sdk/client-s3';
import { match, P } from 'ts-pattern';
import {
  type CdnPort,
  ConditionalWriteConflict,
  type StoragePort,
} from '../core/ports.ts';
import type {
  CopyOp,
  ImmutableUploadOp,
  PointerUploadOp,
} from '../core/types.ts';

export class S3Storage implements StoragePort {
  private readonly client = new S3Client({});

  constructor(private readonly bucket: string) {}

  async listPrefix(prefix: string): Promise<string[]> {
    const keys: string[] = [];
    let token: string | undefined;
    do {
      const page = await this.client.send(
        new ListObjectsV2Command({
          Bucket: this.bucket,
          Prefix: prefix,
          ContinuationToken: token,
        })
      );
      for (const { Key } of page.Contents ?? []) {
        if (Key !== undefined) keys.push(Key);
      }
      token = page.NextContinuationToken;
      if (page.IsTruncated && !token)
        throw new Error(`Incomplete S3 listing for ${prefix}`);
    } while (token);
    return keys;
  }

  private async getBody(key: string) {
    const { Body } = await this.client.send(
      new GetObjectCommand({ Bucket: this.bucket, Key: key })
    );
    if (!Body) throw new Error(`Missing S3 response body for ${key}`);
    return Body;
  }

  async getText(key: string): Promise<string> {
    return (await this.getBody(key)).transformToString('utf-8');
  }

  async getSha256(key: string): Promise<string> {
    const body = await this.getBody(key);
    if (!(body instanceof Readable))
      throw new Error(`Expected an S3 readable stream for ${key}`);
    const hash = createHash('sha256');
    for await (const chunk of body) hash.update(chunk);
    return hash.digest('hex');
  }

  async putImmutable(op: ImmutableUploadOp): Promise<void> {
    const body = createReadStream(op.file.path);
    try {
      await this.client.send(
        new PutObjectCommand({
          Bucket: this.bucket,
          Key: op.key,
          Body: body,
          ContentLength: op.file.size,
          ContentType: op.contentType,
          CacheControl: 'public, max-age=31536000, immutable',
          IfNoneMatch: '*',
          ChecksumAlgorithm: 'SHA256',
          ChecksumSHA256: Buffer.from(op.file.sha256, 'hex').toString('base64'),
          ...(op.retainUntil && {
            ObjectLockMode: 'GOVERNANCE',
            ObjectLockRetainUntilDate: op.retainUntil,
          }),
        })
      );
    } catch (error) {
      if (
        error instanceof S3ServiceException &&
        (error.$metadata.httpStatusCode === 412 ||
          error.$metadata.httpStatusCode === 409)
      ) {
        throw new ConditionalWriteConflict(op.key, error);
      }
      throw error;
    } finally {
      body.destroy();
    }
  }

  async copy(op: CopyOp): Promise<void> {
    const source = op.source.split('/').map(encodeURIComponent).join('/');
    await this.client.send(
      new CopyObjectCommand({
        Bucket: this.bucket,
        Key: op.key,
        CopySource: `${this.bucket}/${source}`,
        MetadataDirective: 'REPLACE',
        CacheControl: 'public, max-age=300',
        ContentType: op.contentType,
        ContentDisposition: `attachment; filename="${op.filename}"`,
      })
    );
  }

  async putPointer(op: PointerUploadOp): Promise<void> {
    const { body, size } = match(op.body)
      .with({ text: P.string }, ({ text }) => {
        const bytes = Buffer.from(text);
        return { body: bytes, size: bytes.length };
      })
      .with({ file: P.select() }, (file) => ({
        body: createReadStream(file.path),
        size: file.size,
      }))
      .exhaustive();
    try {
      await this.client.send(
        new PutObjectCommand({
          Bucket: this.bucket,
          Key: op.key,
          Body: body,
          ContentLength: size,
          ContentType: op.contentType,
          CacheControl:
            'public, max-age=60, s-maxage=60, stale-while-revalidate=300',
        })
      );
    } finally {
      if (body instanceof Readable) body.destroy();
    }
  }
}

export class CloudFrontCdn implements CdnPort {
  private readonly client = new CloudFrontClient({});

  constructor(private readonly distributionId: string) {}

  async invalidate(paths: string[]): Promise<void> {
    await this.client.send(
      new CreateInvalidationCommand({
        DistributionId: this.distributionId,
        InvalidationBatch: {
          CallerReference: randomUUID(),
          Paths: { Items: paths, Quantity: paths.length },
        },
      })
    );
  }
}
