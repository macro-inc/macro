# image_optimizer

A Lambda behind CloudFront (Function URL) that resizes and transcodes an image
on first request and caches the variant in S3 with a long TTL, so CloudFront
serves it afterwards. `src/request.rs` parses the CloudFront-rewritten
`rawPath` (`/file/{uuid}/format=avif,size=1080`); the rewrite itself is infra.
Fetching remote images is `image_proxy_service`.
Check: `just rust-test -p image_optimizer`.

- A failed transform caches the original at the variant key, to avoid retry
  storms.
- `TransformParams` caps sizes at `MAX_SIZE` (4096) and never upscales.
