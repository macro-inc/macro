use aws_sdk_s3 as s3;
use model_owner::Owner;
use s3::types::{Delete, ObjectIdentifier};
use s3_key::build_cloud_storage_bucket_document_prefix;
use tracing::instrument;

#[instrument(skip(client))]
pub(in crate::service::s3) async fn delete_objects(
    client: &s3::Client,
    bucket: &str,
    objects: Vec<String>,
) -> anyhow::Result<()> {
    if cfg!(feature = "local") {
        return Ok(());
    }

    let mut delete_objects: Vec<ObjectIdentifier> = vec![];

    for obj in objects {
        let obj_id = ObjectIdentifier::builder()
            .set_key(Some(obj))
            .build()
            .expect("building ObjectIdentifier");
        delete_objects.push(obj_id);
    }

    let delete = Delete::builder()
        .set_objects(Some(delete_objects))
        .build()
        .expect("building Delete");

    let output = client
        .delete_objects()
        .bucket(bucket)
        .delete(delete)
        .send()
        .await?;
    if !output.errors().is_empty() {
        let details: Vec<String> = output
            .errors()
            .iter()
            .map(|e| {
                format!(
                    "{}: {} ({})",
                    e.key().unwrap_or("<unknown>"),
                    e.code().unwrap_or("<unknown>"),
                    e.message().unwrap_or("")
                )
            })
            .collect();
        anyhow::bail!(
            "s3 delete_objects reported {} partial failure(s): {}",
            details.len(),
            details.join(", ")
        );
    }

    Ok(())
}

/// Deletes all document instances stored under an owner's document
#[instrument(skip(client))]
pub(crate) async fn delete_document(
    client: &s3::Client,
    bucket: &str,
    owner: &Owner,
    document_id: &str,
) -> anyhow::Result<()> {
    if cfg!(feature = "local") {
        return Ok(());
    }

    let mut to_delete: Vec<String> = Vec::new();

    let prefix = build_cloud_storage_bucket_document_prefix(owner, document_id);
    let resp = client
        .list_objects_v2()
        .bucket(bucket)
        .prefix(prefix)
        .send()
        .await?;

    for object in resp.contents() {
        if let Some(key) = object.key() {
            to_delete.push(key.to_string());
        }
    }

    if !to_delete.is_empty() {
        delete_objects(client, bucket, to_delete).await?;
    }
    delete_artifact_files(client, bucket, document_id).await?;
    delete_office_asset_files(client, bucket, document_id).await
}

/// Delete an artifact's version files, kept once per artifact under their
/// hash. An artifact can hold more than one listing page of them, so this
/// follows the listing to its end, one delete request per page.
#[instrument(skip(client))]
async fn delete_artifact_files(
    client: &s3::Client,
    bucket: &str,
    document_id: &str,
) -> anyhow::Result<()> {
    let prefix = artifacts_outbound::s3_objects::document_prefix(document_id);
    delete_prefix_objects(client, bucket, &prefix).await
}

/// Delete private document-scoped Office binary assets under
/// `office-assets/{document_id}/`, following pagination to completion.
#[instrument(skip(client))]
async fn delete_office_asset_files(
    client: &s3::Client,
    bucket: &str,
    document_id: &str,
) -> anyhow::Result<()> {
    let prefix = office_assets_outbound::office_asset_prefix(document_id);
    delete_prefix_objects(client, bucket, &prefix).await
}

#[instrument(skip(client))]
async fn delete_prefix_objects(
    client: &s3::Client,
    bucket: &str,
    prefix: &str,
) -> anyhow::Result<()> {
    let mut continuation: Option<String> = None;
    loop {
        let page = client
            .list_objects_v2()
            .bucket(bucket)
            .prefix(prefix)
            .set_continuation_token(continuation.take())
            .send()
            .await?;
        let keys: Vec<String> = page
            .contents()
            .iter()
            .filter_map(|object| object.key().map(str::to_owned))
            .collect();
        if !keys.is_empty() {
            delete_objects(client, bucket, keys).await?;
        }
        match page.next_continuation_token() {
            Some(token) if page.is_truncated() == Some(true) => {
                continuation = Some(token.to_owned());
            }
            _ => return Ok(()),
        }
    }
}

#[cfg(test)]
mod tests {
    use mockall::predicate::eq;
    use model_owner::Owner;

    use crate::service::s3::S3;

    #[tokio::test]
    async fn test_delete_document() {
        let owner = Owner::from_principal_str("macro|user@example.com").unwrap();
        let mut mock = S3::default();
        mock.expect_delete_document()
            .with(eq(owner.clone()), eq("document_id"))
            .return_once(|_, _| Ok(()));

        let result = mock.delete_document(&owner, "document_id").await;

        assert!(result.is_ok());
    }
}
