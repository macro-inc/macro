//! The use cases end to end, over in-memory ports.

pub(crate) mod fakes;

use bytes::Bytes;
use chrono::Duration;

use self::fakes::Shared;
use super::{ContractsService, NewPacket};
use crate::domain::lifecycle::fixtures::{
    AVERY, MSA, ORDER_FORM, SARAH, SARAH_TITLE, SENT_AT, acme_fields, acme_input, at, signing,
    text, typed,
};
use crate::domain::models::{
    AdoptedSignature, ClientTrace, DocumentSource, EventType, Packet, PacketDocument, PacketError,
    PacketStatus, SigningInput,
};
use crate::domain::ports::{ContractsError, DocumentUpload, MailKind};
use crate::domain::status::packet_status;
use crate::domain::views::SessionMode;

const AVERY_USER: &str = "macro|avery.lee@macro.example";
const OTHER_USER: &str = "macro|someone.else@macro.example";
const SARAH_EMAIL: &str = "sarah.chen@acme.example";
const DANA_EMAIL: &str = "dana.whitfield@acme.example";

fn pdf(body: &str) -> Bytes {
    Bytes::from(format!("%PDF-1.7\n{body}"))
}

fn upload(name: &str, page_count: u32) -> DocumentUpload {
    DocumentUpload {
        name: name.to_owned(),
        bytes: pdf(name),
        page_count,
        source: DocumentSource::Upload,
        converted_from: None,
    }
}

async fn import(service: &ContractsService, user: &str) -> Vec<PacketDocument> {
    vec![
        service
            .import_document(user, upload("Order Form", 2))
            .await
            .unwrap(),
        service
            .import_document(user, upload("Master Services Agreement", 14))
            .await
            .unwrap(),
    ]
}

/// The Acme draft, made through the service, with its fields placed.
async fn draft(service: &ContractsService) -> Packet {
    let workspace = service.workspace(AVERY_USER).await.unwrap();
    let documents = import(service, AVERY_USER).await;
    let input = acme_input();
    let draft = service
        .create_draft(
            AVERY_USER,
            NewPacket {
                title: input.title,
                documents: documents.iter().map(|document| document.id).collect(),
                recipients: input.recipients,
                signing_order: input.signing_order,
                database_ids: vec![workspace.databases[0].id],
                company: None,
                expiration_days: Some(30),
                reminder_days: Some(3),
            },
        )
        .await
        .unwrap();

    // The fixture's fields name its own documents; point them at the stored ones.
    let fields = acme_fields()
        .into_iter()
        .map(|mut field| {
            field.document_id = if field.document_id == ORDER_FORM {
                documents[0].id
            } else {
                assert_eq!(field.document_id, MSA);
                documents[1].id
            };
            field
        })
        .collect();
    service
        .save_fields(AVERY_USER, draft.id, fields)
        .await
        .unwrap()
}

async fn sent(shared: &Shared) -> (ContractsService, Packet) {
    let service = shared.service();
    let draft = draft(&service).await;
    let sent = service.send(AVERY_USER, draft.id).await.unwrap();
    service.deliver_mail(50).await.unwrap();
    (service, sent)
}

fn sarah_signs() -> SigningInput {
    signing([(SARAH_TITLE, text("VP, Operations"))])
}

fn avery_signs() -> SigningInput {
    SigningInput {
        signature: typed("Avery Lee"),
        initials: typed("AL"),
        values: Default::default(),
    }
}

async fn sign_with(service: &ContractsService, link: &str, input: SigningInput) -> Packet {
    service
        .record_view(link, ClientTrace::default())
        .await
        .unwrap();
    service.accept_disclosure(link).await.unwrap();
    service
        .sign(link, input, ClientTrace::default())
        .await
        .unwrap()
        .packet
}

#[tokio::test]
async fn a_packet_goes_from_draft_to_complete_through_mailed_links() {
    let shared = Shared::at(at(SENT_AT));
    let (service, packet) = sent(&shared).await;

    // Sarah signs first, so only she is written to, with her own link.
    let sent_mail: Vec<_> = shared
        .world()
        .sent
        .iter()
        .map(|message| (message.to_email.clone(), message.kind.clone()))
        .collect();
    assert_eq!(sent_mail, [(SARAH_EMAIL.to_owned(), MailKind::Invitation)]);
    let sarah_link = shared.links_sent_to(SARAH_EMAIL).remove(0);

    let session = service.session(&sarah_link).await.unwrap();
    assert_eq!(session.mode, SessionMode::Sign);
    assert_eq!(session.recipient_id, SARAH);

    shared.advance(Duration::hours(22));
    let trace = ClientTrace {
        user_agent: Some("Mozilla/5.0".to_owned()),
        ip_address: Some("203.0.113.9".to_owned()),
    };
    service
        .record_view(&sarah_link, trace.clone())
        .await
        .unwrap();
    service.accept_disclosure(&sarah_link).await.unwrap();
    service
        .sign(&sarah_link, sarah_signs(), trace)
        .await
        .unwrap();

    let stored = service.packet(AVERY_USER, packet.id).await.unwrap().packet;
    assert_eq!(
        packet_status(&stored, shared.now()),
        PacketStatus::PartiallySigned
    );
    let sarah = stored.recipient(SARAH).unwrap();
    assert_eq!(sarah.ip_address.as_deref(), Some("203.0.113.9"));
    assert_eq!(sarah.user_agent.as_deref(), Some("Mozilla/5.0"));

    // Her link is spent, and the sender, who countersigns, asks for their own.
    assert!(matches!(
        service.session(&sarah_link).await,
        Err(ContractsError::LinkUnavailable)
    ));
    let avery_link = service
        .signing_link(AVERY_USER, packet.id, AVERY)
        .await
        .unwrap();
    let done = sign_with(&service, avery_link.expose(), avery_signs()).await;
    assert_eq!(packet_status(&done, shared.now()), PacketStatus::Signed);

    // Everyone who is not the sender gets a link to the signed packet, and
    // the sender is told.
    service.deliver_mail(50).await.unwrap();
    let completed: Vec<_> = shared
        .world()
        .sent
        .iter()
        .filter(|message| {
            matches!(
                message.kind,
                MailKind::Completed | MailKind::CompletedForSender
            )
        })
        .map(|message| (message.to_email.clone(), message.link.is_some()))
        .collect();
    assert_eq!(
        completed,
        [
            (SARAH_EMAIL.to_owned(), true),
            (DANA_EMAIL.to_owned(), true),
            ("avery.lee@macro.example".to_owned(), false),
        ]
    );

    let dana_link = shared.links_sent_to(DANA_EMAIL).remove(0);
    let view = service.session(&dana_link).await.unwrap();
    assert_eq!(view.mode, SessionMode::View);
    assert!(
        view.packet
            .events
            .iter()
            .any(|event| event.kind == EventType::Completed)
    );
    let order_form = view.packet.documents[0].id;
    assert_eq!(
        service
            .session_document(&dana_link, order_form)
            .await
            .unwrap(),
        pdf("Order Form")
    );
    // A link to read is not a link to sign.
    assert!(matches!(
        service.accept_disclosure(&dana_link).await,
        Err(ContractsError::LinkUnavailable)
    ));
    assert!(service.verify_log(AVERY_USER, packet.id).await.unwrap());
}

#[tokio::test]
async fn a_signer_sees_the_documents_but_not_other_people() {
    let shared = Shared::at(at(SENT_AT));
    let (service, _) = sent(&shared).await;
    let link = shared.links_sent_to(SARAH_EMAIL).remove(0);

    let session = service.session(&link).await.unwrap();

    let others: Vec<_> = session
        .packet
        .recipients
        .iter()
        .filter(|recipient| recipient.id != SARAH)
        .collect();
    assert_eq!(others.len(), 2);
    assert!(others.iter().all(|recipient| recipient.email.is_empty()));
    assert!(others.iter().all(|recipient| recipient.access.is_none()));
    assert!(session.packet.events.is_empty());
    assert!(session.packet.database_ids.is_empty());
    assert!(session.packet.owner.id.is_empty());
    assert_eq!(session.packet.owner.name, "Avery Lee");

    let msa = session.packet.documents[1].id;
    assert_eq!(
        service.session_document(&link, msa).await.unwrap(),
        pdf("Master Services Agreement")
    );
}

#[tokio::test]
async fn voiding_ends_every_link_and_tells_who_was_asked() {
    let shared = Shared::at(at(SENT_AT));
    let (service, packet) = sent(&shared).await;
    let link = shared.links_sent_to(SARAH_EMAIL).remove(0);

    service
        .void(AVERY_USER, packet.id, "Terms changed".to_owned())
        .await
        .unwrap();
    service.deliver_mail(50).await.unwrap();

    assert!(matches!(
        service.session(&link).await,
        Err(ContractsError::LinkUnavailable)
    ));
    assert!(matches!(
        service
            .sign(&link, sarah_signs(), ClientTrace::default())
            .await,
        Err(ContractsError::LinkUnavailable)
    ));
    let world = shared.world();
    let told: Vec<_> = world
        .sent
        .iter()
        .filter(|message| matches!(message.kind, MailKind::Voided { .. }))
        .map(|message| message.to_email.as_str())
        .collect();
    // Avery and Dana were never asked to sign, so only Sarah hears of it.
    assert_eq!(told, [SARAH_EMAIL]);
}

#[tokio::test]
async fn replacing_a_document_ends_the_old_link_and_mails_a_new_one() {
    let shared = Shared::at(at(SENT_AT));
    let (service, packet) = sent(&shared).await;
    let old_link = shared.links_sent_to(SARAH_EMAIL).remove(0);
    let replacement = service
        .import_document(AVERY_USER, upload("Order Form v2", 2))
        .await
        .unwrap();

    let replaced = service
        .replace_document(
            AVERY_USER,
            packet.id,
            packet.documents[0].id,
            replacement.id,
        )
        .await
        .unwrap();
    service.deliver_mail(50).await.unwrap();

    assert_eq!(replaced.documents[0].sha256, replacement.sha256);
    assert!(matches!(
        service.session(&old_link).await,
        Err(ContractsError::LinkUnavailable)
    ));
    let links = shared.links_sent_to(SARAH_EMAIL);
    assert_eq!(links.len(), 2);
    assert!(service.session(&links[1]).await.is_ok());
    assert_eq!(shared.world().sent[1].kind, MailKind::Revised);
    // The document that was replaced is no longer the packet's to serve.
    assert!(matches!(
        service
            .session_document(&links[1], packet.documents[0].id)
            .await,
        Err(ContractsError::NotFound)
    ));
}

#[tokio::test]
async fn a_declined_packet_tells_the_sender_and_takes_no_more_signatures() {
    let shared = Shared::at(at(SENT_AT));
    let (service, packet) = sent(&shared).await;
    let link = shared.links_sent_to(SARAH_EMAIL).remove(0);

    service
        .decline(&link, "Wrong entity".to_owned())
        .await
        .unwrap();
    service.deliver_mail(50).await.unwrap();

    let stored = service.packet(AVERY_USER, packet.id).await.unwrap().packet;
    assert_eq!(packet_status(&stored, shared.now()), PacketStatus::Declined);
    let world = shared.world();
    let last = world.sent.last().unwrap();
    assert_eq!(last.to_email, "avery.lee@macro.example");
    assert_eq!(
        last.kind,
        MailKind::Declined {
            by: "Sarah Chen".to_owned(),
            reason: "Wrong entity".to_owned(),
        }
    );
}

#[tokio::test]
async fn nobody_else_reaches_a_senders_packets_or_documents() {
    let shared = Shared::at(at(SENT_AT));
    let (service, packet) = sent(&shared).await;
    let document = packet.documents[0].id;

    assert!(matches!(
        service.packet(OTHER_USER, packet.id).await,
        Err(ContractsError::NotFound)
    ));
    assert!(matches!(
        service
            .void(OTHER_USER, packet.id, "mine now".to_owned())
            .await,
        Err(ContractsError::NotFound)
    ));
    assert!(matches!(
        service.signing_link(OTHER_USER, packet.id, SARAH).await,
        Err(ContractsError::NotFound)
    ));
    assert!(matches!(
        service.document(OTHER_USER, document).await,
        Err(ContractsError::NotFound)
    ));
    assert!(
        service
            .packets(OTHER_USER, None)
            .await
            .unwrap()
            .packets
            .is_empty()
    );

    // Nor can they put someone else's stored document in a packet of their own.
    let workspace = service.workspace(OTHER_USER).await.unwrap();
    let input = acme_input();
    let stolen = service
        .create_draft(
            OTHER_USER,
            NewPacket {
                title: input.title,
                documents: vec![document],
                recipients: input.recipients,
                signing_order: input.signing_order,
                database_ids: vec![workspace.databases[0].id],
                company: None,
                expiration_days: None,
                reminder_days: None,
            },
        )
        .await;
    assert!(matches!(stolen, Err(ContractsError::NotFound)));
}

#[tokio::test]
async fn contracts_does_not_exist_for_a_user_it_is_off_for() {
    let shared = Shared::at(at(SENT_AT));
    let (service, packet) = sent(&shared).await;
    shared.world().disabled.insert(AVERY_USER.to_owned());

    assert!(matches!(
        service.workspace(AVERY_USER).await,
        Err(ContractsError::NotFound)
    ));
    assert!(matches!(
        service.send(AVERY_USER, packet.id).await,
        Err(ContractsError::NotFound)
    ));
    // A signer already holding a link is not the sender; the link still works.
    let link = shared.links_sent_to(SARAH_EMAIL).remove(0);
    assert!(service.session(&link).await.is_ok());
}

#[tokio::test]
async fn a_malformed_or_unknown_link_opens_nothing() {
    let shared = Shared::at(at(SENT_AT));
    let (service, _) = sent(&shared).await;

    for link in ["", "not-a-link", &"A".repeat(64), &"0".repeat(64)] {
        assert!(matches!(
            service.session(link).await,
            Err(ContractsError::LinkUnavailable)
        ));
    }
}

#[tokio::test]
async fn only_a_pdf_within_the_size_limit_is_stored() {
    let shared = Shared::at(at(SENT_AT));
    let service = shared.service();

    let not_pdf = DocumentUpload {
        bytes: Bytes::from_static(b"PK\x03\x04 a zip, not a pdf"),
        ..upload("Notes", 1)
    };
    assert!(matches!(
        service.import_document(AVERY_USER, not_pdf).await,
        Err(ContractsError::NotPdf)
    ));

    let mut oversized = b"%PDF-1.7\n".to_vec();
    oversized.resize(super::MAX_DOCUMENT_BYTES + 1, b' ');
    let too_large = DocumentUpload {
        bytes: Bytes::from(oversized),
        ..upload("Huge", 1)
    };
    assert!(matches!(
        service.import_document(AVERY_USER, too_large).await,
        Err(ContractsError::TooLarge)
    ));

    let no_pages = upload("Empty", 0);
    assert!(matches!(
        service.import_document(AVERY_USER, no_pages).await,
        Err(ContractsError::Packet(PacketError::Invalid(_)))
    ));
    assert!(shared.world().files.is_empty());
}

#[tokio::test]
async fn a_spent_mail_allowance_refuses_the_send_and_leaves_the_draft() {
    let shared = Shared::at(at(SENT_AT));
    let service = shared.service();
    let draft = draft(&service).await;
    shared.world().mail_allowance = Some(0);

    assert!(matches!(
        service.send(AVERY_USER, draft.id).await,
        Err(ContractsError::RateLimited)
    ));

    let stored = service.packet(AVERY_USER, draft.id).await.unwrap().packet;
    assert_eq!(packet_status(&stored, shared.now()), PacketStatus::Draft);
    assert!(shared.world().outbox.is_empty());
}

#[tokio::test]
async fn the_worker_records_expiry_once_and_tells_the_sender() {
    let shared = Shared::at(at(SENT_AT));
    let (service, packet) = sent(&shared).await;
    let link = shared.links_sent_to(SARAH_EMAIL).remove(0);

    shared.advance(Duration::days(31));
    let first = service.run_due(50).await.unwrap();
    let second = service.run_due(50).await.unwrap();
    service.deliver_mail(50).await.unwrap();

    assert_eq!(first.claimed, 1);
    // Once recorded, nothing about the packet is due again.
    assert_eq!(second.claimed, 0);
    let stored = service.packet(AVERY_USER, packet.id).await.unwrap().packet;
    assert_eq!(packet_status(&stored, shared.now()), PacketStatus::Expired);
    let expiries = stored
        .events
        .iter()
        .filter(|event| event.kind == EventType::Expired)
        .count();
    assert_eq!(expiries, 1);
    assert!(matches!(
        service.session(&link).await,
        Err(ContractsError::LinkUnavailable)
    ));
    assert_eq!(shared.world().sent.last().unwrap().kind, MailKind::Expired);
}

#[tokio::test]
async fn the_worker_reminds_on_the_cadence_with_a_working_link() {
    let shared = Shared::at(at(SENT_AT));
    let (service, _) = sent(&shared).await;

    // Two days in, nothing is due.
    shared.advance(Duration::days(2));
    assert_eq!(service.run_due(50).await.unwrap().claimed, 0);

    shared.advance(Duration::days(1) + Duration::minutes(1));
    assert_eq!(service.run_due(50).await.unwrap().done, 1);
    // The same round again finds nothing new to remind of.
    assert_eq!(service.run_due(50).await.unwrap().claimed, 0);
    service.deliver_mail(50).await.unwrap();

    let links = shared.links_sent_to(SARAH_EMAIL);
    assert_eq!(links.len(), 2);
    assert_eq!(shared.world().sent[1].kind, MailKind::Reminder);
    // The reminder's link and the first invitation's both still work.
    assert!(service.session(&links[0]).await.is_ok());
    assert!(service.session(&links[1]).await.is_ok());
}

#[tokio::test]
async fn mail_that_cannot_be_sent_is_retried_then_given_up_on() {
    let shared = Shared::at(at(SENT_AT));
    let service = shared.service();
    let draft = draft(&service).await;
    shared.world().mail_fails = true;
    service.send(AVERY_USER, draft.id).await.unwrap();

    let first = service.deliver_mail(50).await.unwrap();
    assert_eq!((first.claimed, first.done, first.failed), (1, 0, 1));
    // The failed message waits for its next try instead of being hammered.
    assert_eq!(service.deliver_mail(50).await.unwrap().claimed, 0);

    // It recovers when the mail service does.
    shared.advance(Duration::minutes(2));
    shared.world().mail_fails = false;
    assert_eq!(service.deliver_mail(50).await.unwrap().done, 1);
    assert!(shared.world().outbox.is_empty());
    assert_eq!(shared.links_sent_to(SARAH_EMAIL).len(), 1);

    // A message that never goes through is dropped after its last try.
    shared.world().mail_fails = true;
    service.remind(AVERY_USER, draft.id).await.unwrap();
    for _ in 0..12 {
        service.deliver_mail(50).await.unwrap();
        shared.advance(Duration::hours(7));
    }
    assert!(shared.world().outbox.is_empty());
    assert_eq!(shared.links_sent_to(SARAH_EMAIL).len(), 1);
    // The sender can see the reminder never arrived.
    let stored = service.packet(AVERY_USER, draft.id).await.unwrap().packet;
    let undelivered: Vec<_> = stored
        .events
        .iter()
        .filter(|event| event.kind == EventType::MailUndelivered)
        .map(|event| event.recipient_id)
        .collect();
    assert_eq!(undelivered, [Some(SARAH)]);
}

#[tokio::test]
async fn a_suppressed_address_is_never_written_to() {
    let shared = Shared::at(at(SENT_AT));
    let service = shared.service();
    let draft = draft(&service).await;
    shared.world().suppressed.insert(SARAH_EMAIL.to_owned());

    service.send(AVERY_USER, draft.id).await.unwrap();
    let round = service.deliver_mail(50).await.unwrap();

    assert_eq!(round.done, 1);
    assert!(shared.world().sent.is_empty());
    assert!(shared.world().outbox.is_empty());
    let stored = service.packet(AVERY_USER, draft.id).await.unwrap().packet;
    assert!(
        stored
            .events
            .iter()
            .any(|event| event.kind == EventType::MailUndelivered)
    );
}

#[tokio::test]
async fn documents_nothing_kept_are_deleted_after_a_day() {
    let shared = Shared::at(at(SENT_AT));
    let (service, packet) = sent(&shared).await;
    let stray = service
        .import_document(AVERY_USER, upload("Never used", 1))
        .await
        .unwrap();

    // Within the day a packet may still take it.
    shared.advance(Duration::hours(23));
    assert_eq!(service.clean_documents(50).await.unwrap().claimed, 0);

    shared.advance(Duration::hours(2));
    let round = service.clean_documents(50).await.unwrap();

    assert_eq!((round.claimed, round.done), (1, 1));
    assert!(matches!(
        service.document(AVERY_USER, stray.id).await,
        Err(ContractsError::NotFound)
    ));
    // The packet's own documents are untouched.
    assert_eq!(shared.world().files.len(), 2);
    assert!(
        service
            .document(AVERY_USER, packet.documents[0].id)
            .await
            .is_ok()
    );
}

#[tokio::test]
async fn merging_moves_the_documents_and_ends_the_sources_links() {
    let shared = Shared::at(at(SENT_AT));
    let (service, source) = sent(&shared).await;
    let source_link = shared.links_sent_to(SARAH_EMAIL).remove(0);
    let target = draft(&service).await;

    let merged = service
        .merge(AVERY_USER, target.id, source.id)
        .await
        .unwrap();

    assert_eq!(merged.documents.len(), 2);
    assert_eq!(merged.merged.len(), 1);
    assert!(matches!(
        service.packet(AVERY_USER, source.id).await,
        Err(ContractsError::NotFound)
    ));
    assert!(matches!(
        service.session(&source_link).await,
        Err(ContractsError::LinkUnavailable)
    ));
    // Both packets held the same two PDFs: the target keeps its own copies,
    // and the source's are left for the worker to delete.
    for document in &merged.documents {
        assert!(service.document(AVERY_USER, document.id).await.is_ok());
    }
    shared.advance(Duration::hours(25));
    assert_eq!(service.clean_documents(50).await.unwrap().done, 2);
    assert_eq!(shared.world().files.len(), 2);
}

#[tokio::test]
async fn a_list_leaves_signature_images_out_and_a_read_has_them() {
    let shared = Shared::at(at(SENT_AT));
    let (service, packet) = sent(&shared).await;
    let link = shared.links_sent_to(SARAH_EMAIL).remove(0);
    let drawn = AdoptedSignature::Drawn {
        data_url: "data:image/png;base64,iVBORw0KGgo=".to_owned(),
    };
    let input = SigningInput {
        signature: drawn.clone(),
        ..sarah_signs()
    };
    sign_with(&service, &link, input).await;

    let listed = service.packets(AVERY_USER, None).await.unwrap();
    let whole = service.packet(AVERY_USER, packet.id).await.unwrap();

    assert!(listed.packets[0].marks_elided);
    assert_eq!(
        listed.packets[0].packet.recipient(SARAH).unwrap().signature,
        Some(AdoptedSignature::Drawn {
            data_url: String::new()
        })
    );
    assert!(!whole.marks_elided);
    assert_eq!(
        whole.packet.recipient(SARAH).unwrap().signature,
        Some(drawn)
    );
}

#[tokio::test]
async fn only_a_draft_can_be_deleted() {
    let shared = Shared::at(at(SENT_AT));
    let (service, packet) = sent(&shared).await;
    let untouched = draft(&service).await;

    assert!(matches!(
        service.delete_draft(AVERY_USER, packet.id).await,
        Err(ContractsError::Packet(PacketError::NotDraft))
    ));
    service
        .delete_draft(AVERY_USER, untouched.id)
        .await
        .unwrap();

    assert!(service.packet(AVERY_USER, packet.id).await.is_ok());
    assert!(matches!(
        service.packet(AVERY_USER, untouched.id).await,
        Err(ContractsError::NotFound)
    ));
}

#[tokio::test]
async fn a_first_visit_seeds_the_starter_databases_once() {
    let shared = Shared::at(at(SENT_AT));
    let service = shared.service();

    let first = service.workspace(AVERY_USER).await.unwrap();
    let again = service.workspace(AVERY_USER).await.unwrap();
    let added = service
        .create_database(AVERY_USER, "  Partnerships ")
        .await
        .unwrap();

    assert_eq!(first.databases.len(), 4);
    assert_eq!(again.databases, first.databases);
    assert_eq!(added.name, "Partnerships");
    assert!(first.databases.iter().all(|each| each.color != added.color));
    assert!(matches!(
        service.create_database(AVERY_USER, "   ").await,
        Err(ContractsError::Packet(PacketError::Invalid(_)))
    ));
}

#[tokio::test]
async fn handing_out_links_counts_against_the_mail_allowance() {
    let shared = Shared::at(at(SENT_AT));
    let (service, packet) = sent(&shared).await;
    shared.world().mail_allowance = Some(1);

    assert!(
        service
            .signing_link(AVERY_USER, packet.id, SARAH)
            .await
            .is_ok()
    );
    assert!(matches!(
        service.signing_link(AVERY_USER, packet.id, SARAH).await,
        Err(ContractsError::RateLimited)
    ));
}

#[tokio::test]
async fn an_open_workspace_reads_only_what_changed() {
    let shared = Shared::at(at(SENT_AT));
    let service = shared.service();
    let quiet = draft(&service).await;
    shared.advance(Duration::minutes(5));
    let opened = service.workspace(AVERY_USER).await.unwrap();

    // Nothing has changed since the workspace was read.
    shared.advance(Duration::minutes(5));
    let nothing = service.changes(AVERY_USER, opened.as_of).await.unwrap();
    assert!(nothing.packets.is_empty());

    let busy = draft(&service).await;
    service.send(AVERY_USER, busy.id).await.unwrap();
    shared.advance(Duration::minutes(5));
    let changes = service.changes(AVERY_USER, nothing.as_of).await.unwrap();

    let changed: Vec<_> = changes.packets.iter().map(|each| each.packet.id).collect();
    assert_eq!(changed, [busy.id]);
    assert!(!changed.contains(&quiet.id));
    // Reading again from where this poll ended finds nothing new.
    let after = service.changes(AVERY_USER, changes.as_of).await.unwrap();
    assert!(after.packets.is_empty());
    // And nobody else's poll sees them.
    assert!(
        service
            .changes(OTHER_USER, opened.as_of)
            .await
            .unwrap()
            .packets
            .is_empty()
    );
}

#[tokio::test]
async fn only_the_senders_own_address_is_treated_as_the_sender() {
    let shared = Shared::at(at(SENT_AT));
    let service = shared.service();
    let workspace = service.workspace(AVERY_USER).await.unwrap();
    let documents = import(&service, AVERY_USER).await;
    let mut input = acme_input();
    // Sarah is marked as the sender and Avery is not; neither mark is believed.
    input.recipients[0].is_sender = true;
    input.recipients[1].is_sender = false;

    let draft = service
        .create_draft(
            AVERY_USER,
            NewPacket {
                title: input.title,
                documents: documents.iter().map(|document| document.id).collect(),
                recipients: input.recipients,
                signing_order: input.signing_order,
                database_ids: vec![workspace.databases[0].id],
                company: None,
                expiration_days: None,
                reminder_days: None,
            },
        )
        .await
        .unwrap();

    assert!(!draft.recipient(SARAH).unwrap().is_sender);
    assert!(draft.recipient(AVERY).unwrap().is_sender);
}

#[tokio::test]
async fn a_link_the_sender_takes_for_someone_else_goes_on_the_record() {
    let shared = Shared::at(at(SENT_AT));
    let (service, packet) = sent(&shared).await;

    let link = service
        .signing_link(AVERY_USER, packet.id, SARAH)
        .await
        .unwrap();

    assert!(service.session(link.expose()).await.is_ok());
    let stored = service.packet(AVERY_USER, packet.id).await.unwrap().packet;
    let issued: Vec<_> = stored
        .events
        .iter()
        .filter(|event| event.kind == EventType::LinkIssued)
        .map(|event| (event.actor.as_str(), event.recipient_id))
        .collect();
    assert_eq!(issued, [("Avery Lee", Some(SARAH))]);
    assert!(service.verify_log(AVERY_USER, packet.id).await.unwrap());
    // Avery's turn has not come, so there is no link to take for them yet.
    assert!(matches!(
        service.signing_link(AVERY_USER, packet.id, AVERY).await,
        Err(ContractsError::Packet(PacketError::NotYourTurn))
    ));
}

#[tokio::test]
async fn the_audit_check_notices_a_signed_value_changed_behind_the_log() {
    let shared = Shared::at(at(SENT_AT));
    let (service, packet) = sent(&shared).await;
    let link = shared.links_sent_to(SARAH_EMAIL).remove(0);
    sign_with(&service, &link, sarah_signs()).await;
    assert!(service.verify_log(AVERY_USER, packet.id).await.unwrap());

    // Someone with access to the stored packet rewrites what Sarah entered
    // and leaves the log alone.
    {
        let mut world = shared.world();
        let (_, stored, _) = world.packets.get_mut(&packet.id).unwrap();
        let title = stored
            .fields
            .iter_mut()
            .find(|field| field.id == SARAH_TITLE)
            .unwrap();
        title.value = Some(text("Chief Executive Officer"));
    }

    assert!(!service.verify_log(AVERY_USER, packet.id).await.unwrap());
}

#[tokio::test]
async fn a_send_the_packet_refuses_costs_no_allowance_and_copies_are_counted() {
    let shared = Shared::at(at(SENT_AT));
    let service = shared.service();
    let workspace = service.workspace(AVERY_USER).await.unwrap();
    let documents = import(&service, AVERY_USER).await;
    let input = acme_input();
    // No fields are placed, so this draft cannot be sent.
    let unplaced = service
        .create_draft(
            AVERY_USER,
            NewPacket {
                title: input.title,
                documents: documents.iter().map(|document| document.id).collect(),
                recipients: input.recipients,
                signing_order: input.signing_order,
                database_ids: vec![workspace.databases[0].id],
                company: None,
                expiration_days: None,
                reminder_days: None,
            },
        )
        .await
        .unwrap();
    shared.world().mail_allowance = Some(2);

    assert!(matches!(
        service.send(AVERY_USER, unplaced.id).await,
        Err(ContractsError::Packet(PacketError::CannotSend))
    ));
    assert_eq!(shared.world().mail_allowance, Some(2));

    // A sendable packet costs one message per other party: Sarah, who signs,
    // and Dana, who gets the signed copy.
    let ready = draft(&service).await;
    service.send(AVERY_USER, ready.id).await.unwrap();
    assert_eq!(shared.world().mail_allowance, Some(0));
}
