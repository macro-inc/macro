use super::ConnectionGatewayTransport;
use anyhow::{Context as _, anyhow, ensure};
use connection_gateway_models::{
    BatchSendMessageBody, BatchSendUniqueMessagesBody, MessageReceipt, SendMessageBody,
    SendMessageResponse, UniqueMessage,
};
use entity_kind::Entity;
use reqwest::{Client, Error, RequestBuilder, Response, Url};

/// How long any one call to the connection gateway may take.
///
/// Delivery is best-effort for every caller - the gateway drops frames a
/// consumer cannot take - so a caller gains nothing by waiting indefinitely,
/// and some lose a great deal: an agent session's frame writer holds a
/// one-minute budget per frame and tears the session down when it runs out.
///
/// Every endpoint here pushes one realtime message and returns; the slowest
/// runs a p99 of 81ms in production. This is a backstop against the gateway
/// itself stalling, not a budget anything is expected to spend.
const REQUEST_TIMEOUT: std::time::Duration = std::time::Duration::from_secs(15);

#[derive(Debug)]
pub(super) struct HttpConnectionGatewayTransport {
    url: String,
    client: Client,
}

impl HttpConnectionGatewayTransport {
    pub(super) fn new(internal_auth_key: String, url: String) -> anyhow::Result<Self> {
        let url = Url::parse(&url).context("invalid connection gateway URL")?;
        ensure!(
            matches!(url.scheme(), "http" | "https")
                && url.host().is_some()
                && url.query().is_none()
                && url.fragment().is_none(),
            "connection gateway URL must be an HTTP(S) base without a query or fragment"
        );
        let url = url.as_str().trim_end_matches('/').to_owned();

        let mut auth_key: reqwest::header::HeaderValue = internal_auth_key.parse()?;
        auth_key.set_sensitive(true);
        let mut headers = reqwest::header::HeaderMap::new();
        headers.insert("x-internal-auth-key", auth_key);

        let client = Client::builder()
            .default_headers(headers)
            .timeout(REQUEST_TIMEOUT)
            .build()?;

        Ok(Self { url, client })
    }

    async fn send(request: RequestBuilder) -> anyhow::Result<Response> {
        let mut headers = reqwest::header::HeaderMap::new();
        macro_tower_layers::inject_trace_headers(&mut headers);
        let response = request
            .headers(headers)
            .send()
            .await
            .map_err(Error::without_url)?;

        let status = response.status();
        if !status.is_success() {
            let error = response.error_for_status_ref().err();
            // h2 only refunds the small DATA frame budget for frames the client reads.
            let _ = response.bytes().await;
            return Err(error.map_or_else(
                || anyhow!("unexpected connection gateway HTTP status {status}"),
                |error| error.without_url().into(),
            ));
        }

        Ok(response)
    }

    async fn send_for_receipts(request: RequestBuilder) -> anyhow::Result<Vec<MessageReceipt>> {
        let body: SendMessageResponse = Self::send(request)
            .await?
            .json()
            .await
            .map_err(Error::without_url)?;
        Ok(body.receipts)
    }
}

#[async_trait::async_trait]
impl ConnectionGatewayTransport for HttpConnectionGatewayTransport {
    async fn send_message(
        &self,
        entity: Entity<'_>,
        message_type: String,
        message: serde_json::Value,
    ) -> anyhow::Result<Vec<MessageReceipt>> {
        let body = SendMessageBody {
            message_type,
            message,
        };
        let request = self.client.post(format!(
            "{}/message/send/{}/{}",
            self.url,
            entity.entity_type,
            urlencoding::encode(&entity.entity_id),
        ));
        Self::send_for_receipts(request.json(&body)).await
    }

    async fn batch_send_message(
        &self,
        message_type: String,
        message: serde_json::Value,
        entities: Vec<Entity<'_>>,
    ) -> anyhow::Result<Vec<MessageReceipt>> {
        let body = BatchSendMessageBody {
            message_type,
            message,
            entities,
        };
        let request = self.client.post(format!("{}/message/batch_send", self.url));
        Self::send_for_receipts(request.json(&body)).await
    }

    async fn batch_send_unique_messages(
        &self,
        messages: Vec<UniqueMessage>,
    ) -> anyhow::Result<Vec<MessageReceipt>> {
        let body = BatchSendUniqueMessagesBody { messages };
        let request = self
            .client
            .post(format!("{}/message/batch_send_unique", self.url));
        Self::send_for_receipts(request.json(&body)).await
    }

    async fn broadcast_message(
        &self,
        message_type: String,
        message: serde_json::Value,
    ) -> anyhow::Result<()> {
        let body = SendMessageBody {
            message_type,
            message,
        };
        let request = self.client.post(format!("{}/message/broadcast", self.url));
        Self::send(request.json(&body))
            .await?
            .bytes()
            .await
            .map_err(Error::without_url)?;
        Ok(())
    }

    async fn track_entity_users(&self, entity: Entity<'_>) -> anyhow::Result<Vec<String>> {
        let request = self.client.get(format!(
            "{}/track/{}/{}",
            self.url,
            entity.entity_type,
            urlencoding::encode(&entity.entity_id),
        ));
        Ok(Self::send(request)
            .await?
            .json()
            .await
            .map_err(Error::without_url)?)
    }
}
