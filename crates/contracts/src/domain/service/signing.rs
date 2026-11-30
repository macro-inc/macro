//! What the holder of a signing link does.

use bytes::Bytes;
use chrono::{DateTime, Utc};

use super::{ContractsService, internal};
use crate::domain::lifecycle;
use crate::domain::models::{
    ClientTrace, DocumentId, Packet, PacketStatus, RecipientId, SigningInput,
};
use crate::domain::ports::{ContractsError, Reach, SigningSecret, StoredToken, TokenGrant};
use crate::domain::status;
use crate::domain::views::{self, SessionMode, SigningSession};

impl ContractsService {
    /// What a link opens for its holder.
    #[tracing::instrument(name = "contracts.signing.session", skip_all, fields(packet_id = tracing::field::Empty), err)]
    pub async fn session(&self, secret: &str) -> Result<SigningSession, ContractsError> {
        let token = self.token(secret).await?;
        tracing::Span::current().record("packet_id", tracing::field::display(token.packet.0));
        let packet = self
            .store
            .packet(&Reach::Any, token.packet)
            .await
            .map_err(internal)?
            .ok_or(ContractsError::LinkUnavailable)?;
        session_of(&packet, &token, self.clock.now())
    }

    /// The bytes of one of the packet's documents, for the holder of a link.
    #[tracing::instrument(name = "contracts.signing.document", skip_all, fields(document_id = %id.0), err)]
    pub async fn session_document(
        &self,
        secret: &str,
        id: DocumentId,
    ) -> Result<Bytes, ContractsError> {
        let token = self.token(secret).await?;
        let packet = self
            .store
            .packet(&Reach::Any, token.packet)
            .await
            .map_err(internal)?
            .ok_or(ContractsError::LinkUnavailable)?;
        session_of(&packet, &token, self.clock.now())?;

        let document = self
            .store
            .packet_document(token.packet, id)
            .await
            .map_err(internal)?
            .ok_or(ContractsError::NotFound)?;
        self.files.read(&document.file_id).await.map_err(internal)
    }

    /// Record that the signer opened the packet.
    #[tracing::instrument(name = "contracts.signing.view", skip_all, err)]
    pub async fn record_view(
        &self,
        secret: &str,
        trace: ClientTrace,
    ) -> Result<(), ContractsError> {
        self.signer_step(secret, move |current, signer, now| {
            Ok(lifecycle::record_view(current, signer, &trace, now)?)
        })
        .await
        .map(|_| ())
    }

    /// Record that the signer agreed to sign electronically.
    #[tracing::instrument(name = "contracts.signing.accept_disclosure", skip_all, err)]
    pub async fn accept_disclosure(&self, secret: &str) -> Result<(), ContractsError> {
        self.signer_step(secret, |current, signer, now| {
            Ok(lifecycle::accept_disclosure(current, signer, now)?)
        })
        .await
        .map(|_| ())
    }

    /// Sign. Returns the packet as the signer may still see it.
    #[tracing::instrument(name = "contracts.signing.sign", skip_all, err)]
    pub async fn sign(
        &self,
        secret: &str,
        input: SigningInput,
        trace: ClientTrace,
    ) -> Result<SigningSession, ContractsError> {
        self.signer_step(secret, move |current, signer, now| {
            Ok(lifecycle::sign_packet(
                current, signer, &input, &trace, now,
            )?)
        })
        .await
    }

    /// Decline to sign.
    #[tracing::instrument(name = "contracts.signing.decline", skip_all, err)]
    pub async fn decline(&self, secret: &str, reason: String) -> Result<(), ContractsError> {
        self.signer_step(secret, move |current, signer, now| {
            Ok(lifecycle::decline_packet(current, signer, &reason, now)?)
        })
        .await
        .map(|_| ())
    }

    /// Apply one step on behalf of the signer a signing link belongs to.
    async fn signer_step<Step>(
        &self,
        secret: &str,
        step: Step,
    ) -> Result<SigningSession, ContractsError>
    where
        Step: FnOnce(&Packet, RecipientId, DateTime<Utc>) -> Result<Packet, ContractsError>
            + Send
            + 'static,
    {
        let token = self.token(secret).await?;
        let packet = self
            .transition(Reach::Any, token.packet, move |current, now| {
                // The link is checked against the packet as locked, so a link
                // that was voided a moment ago cannot act.
                signing_access(current, &token, now)?;
                step(current, token.recipient, now)
            })
            .await
            .map_err(|error| match error {
                // A packet that is gone is the same to a signer as a dead link.
                ContractsError::NotFound => ContractsError::LinkUnavailable,
                other => other,
            })?;

        Ok(SigningSession {
            mode: SessionMode::Sign,
            recipient_id: token.recipient,
            packet: views::for_signer(&packet, token.recipient),
        })
    }

    /// The stored secret a caller presented.
    async fn token(&self, secret: &str) -> Result<StoredToken, ContractsError> {
        let secret = SigningSecret::presented(secret).ok_or(ContractsError::LinkUnavailable)?;
        self.store
            .token(secret.hash())
            .await
            .map_err(internal)?
            .ok_or(ContractsError::LinkUnavailable)
    }
}

/// What a stored secret opens on this packet right now.
fn session_of(
    packet: &Packet,
    token: &StoredToken,
    now: DateTime<Utc>,
) -> Result<SigningSession, ContractsError> {
    match token.grant {
        TokenGrant::Sign { .. } => {
            signing_access(packet, token, now)?;
            Ok(SigningSession {
                mode: SessionMode::Sign,
                recipient_id: token.recipient,
                packet: views::for_signer(packet, token.recipient),
            })
        }
        TokenGrant::View { expires_at } => {
            let complete = status::packet_status(packet, now) == PacketStatus::Signed;
            let party = packet.recipient(token.recipient).is_some();
            if !complete || !party || expires_at <= now {
                return Err(ContractsError::LinkUnavailable);
            }
            Ok(SigningSession {
                mode: SessionMode::View,
                recipient_id: token.recipient,
                packet: views::for_party(packet),
            })
        }
    }
}

/// Refuse a signing secret unless the packet is out for signature and still
/// shows the access the secret was issued for as this recipient's.
fn signing_access(
    packet: &Packet,
    token: &StoredToken,
    now: DateTime<Utc>,
) -> Result<(), ContractsError> {
    let TokenGrant::Sign { access } = token.grant else {
        return Err(ContractsError::LinkUnavailable);
    };
    let current = packet
        .recipient(token.recipient)
        .and_then(|recipient| recipient.access.as_ref())
        .map(|granted| granted.token_id);
    let in_flight = status::is_in_flight(status::packet_status(packet, now));
    if current == Some(access) && in_flight {
        Ok(())
    } else {
        Err(ContractsError::LinkUnavailable)
    }
}
