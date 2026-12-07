use sqlx::PgPool;
use sqs_client::SQS;

#[tracing::instrument(skip_all)]
pub(crate) async fn delete_user_items(
    db: &PgPool,
    sqs_client: &SQS,
    user_id: &str,
) -> anyhow::Result<()> {
    tracing::info!("deleting user dss items");
    let mut transaction = db.begin().await.inspect_err(|e| {
        tracing::error!(error=?e, "failed to begin transaction");
    })?;

    let document_ids =
        macro_db_client::user::delete_user_dss_items::delete_documents::delete_user_documents(
            &mut transaction,
            user_id,
        )
        .await
        .inspect_err(|e| {
            tracing::error!(error=?e, "failed to delete user documents");
        })?;

    macro_db_client::user::delete_user_dss_items::delete_chats::delete_user_chats(
        &mut transaction,
        user_id,
    )
    .await
    .inspect_err(|e| {
        tracing::error!(error=?e, "failed to delete user chats");
    })?;

    macro_db_client::user::delete_user_dss_items::delete_projects::delete_user_projects(
        &mut transaction,
        user_id,
    )
    .await
    .inspect_err(|e| {
        tracing::error!(error=?e, "failed to delete user projects");
    })?;

    transaction.commit().await.inspect_err(|e| {
        tracing::error!(error=?e, "failed to commit transaction");
    })?;

    let document_ids_with_owner: Vec<(String, String)> = document_ids
        .into_iter()
        .map(|id| (id, user_id.to_string()))
        .collect();

    if let Err(e) = sqs_client
        .bulk_enqueue_document_delete_with_owner(document_ids_with_owner)
        .await
    {
        tracing::error!(error=?e, "failed to enqueue document delete");
    }

    Ok(())
}
