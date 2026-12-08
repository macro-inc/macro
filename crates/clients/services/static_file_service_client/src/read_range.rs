use super::StaticFileServiceClient;
use anyhow::Result;
use nom::IResult;
use nom::Parser as _;
use nom::branch::alt;
use nom::bytes::complete::tag;
use nom::character::complete::u64 as decimal;
use nom::combinator::{all_consuming, map, value};
use nom::sequence::separated_pair;

#[cfg(test)]
mod test;

/// Part of a file read from the distribution.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FileRange {
    /// The bytes read, from the requested start. Fewer than asked for when
    /// the file ends sooner; empty when it starts past the end.
    pub bytes: bytes::Bytes,
    /// The whole file's length, when the response says.
    pub total_len: Option<u64>,
}

impl StaticFileServiceClient {
    /// Read up to `len` bytes of a file from byte `start`, from the
    /// distribution, without downloading the rest. A server that ignores the
    /// range is read only as far as the range's end.
    #[tracing::instrument(skip(self), err)]
    pub async fn read_file_range(&self, file_id: &str, start: u64, len: u64) -> Result<FileRange> {
        anyhow::ensure!(len > 0, "an empty range");
        let full_url = format!("{}/file/{}", self.url, file_id);
        let mut headers = reqwest::header::HeaderMap::new();
        macro_tower_layers::inject_trace_headers(&mut headers);
        let mut response = self
            .client
            .get(&full_url)
            .headers(headers)
            .header(
                reqwest::header::RANGE,
                format!("bytes={start}-{}", start.saturating_add(len - 1)),
            )
            .send()
            .await
            .map_err(reqwest::Error::without_url)?;
        let status = response.status();
        let content_range = || {
            response
                .headers()
                .get(reqwest::header::CONTENT_RANGE)
                .and_then(|value| value.to_str().ok())
                .and_then(content_range_total)
        };
        let (total_len, skip) = match status {
            reqwest::StatusCode::PARTIAL_CONTENT => (content_range(), 0),
            reqwest::StatusCode::RANGE_NOT_SATISFIABLE => {
                return Ok(FileRange {
                    bytes: bytes::Bytes::new(),
                    total_len: content_range(),
                });
            }
            // The whole file: skip to the range's start.
            reqwest::StatusCode::OK => (response.content_length(), start),
            reqwest::StatusCode::NOT_FOUND => anyhow::bail!("File not found: {}", file_id),
            status => anyhow::bail!("HTTP {}", status),
        };
        let wanted = usize::try_from(len).unwrap_or(usize::MAX);
        let mut skip = skip;
        let mut body = bytes::BytesMut::new();
        while body.len() < wanted
            && let Some(chunk) = response
                .chunk()
                .await
                .map_err(reqwest::Error::without_url)?
        {
            let chunk_len = chunk.len() as u64;
            if skip >= chunk_len {
                skip -= chunk_len;
                continue;
            }
            let from = usize::try_from(skip).unwrap_or(usize::MAX);
            skip = 0;
            let room = wanted - body.len();
            let chunk = chunk.slice(from..);
            body.extend_from_slice(&chunk[..chunk.len().min(room)]);
        }
        Ok(FileRange {
            bytes: body.freeze(),
            total_len,
        })
    }
}

/// The whole length a `Content-Range` header names (`bytes 0-99/1234` or
/// `bytes */1234`), or `None` when it says it doesn't know (`/*`).
fn content_range_total(header: &str) -> Option<u64> {
    all_consuming(content_range)
        .parse(header)
        .ok()
        .and_then(|(_, total)| total)
}

fn content_range(input: &str) -> IResult<&str, Option<u64>> {
    let (input, _) = tag("bytes ")(input)?;
    let (input, ()) = alt((
        value((), tag("*")),
        value((), separated_pair(decimal, tag("-"), decimal)),
    ))
    .parse(input)?;
    let (input, _) = tag("/")(input)?;
    alt((map(decimal, Some), value(None, tag("*")))).parse(input)
}
