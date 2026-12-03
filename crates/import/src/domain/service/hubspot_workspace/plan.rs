//! A HubSpot portal as the shared CRM inventory: ledger keys, record URLs,
//! domains from websites, and what only HubSpot records can lose.

use import_hubspot::domain::{
    Activity, ActivityBody, ActivityDetail, CompanyLink, Inventory, ObjectType, RecordId, Stage,
};

use crate::domain::models::CrmLoss;
use crate::domain::ports::DealOutcome;
use crate::domain::service::crm_workspace::plan::{
    CrmActivity, CrmCompany, CrmCompanyLink, CrmContact, CrmDeal, CrmInventory, CrmPipeline,
    CrmStage,
};
use crate::domain::service::crm_workspace::{CrmActivityKind, NoteLine};

/// Said once per plan: what a HubSpot import never reads.
const NOT_IMPORTED: &str = "Notes, emails, calls, meetings, tasks, tickets, line items, custom objects, attachments and custom property values stay in HubSpot.";
/// The same, for a plan that reads logged emails, notes and meetings.
const NOT_IMPORTED_BESIDE_ACTIVITIES: &str = "Calls, tasks, tickets, line items, custom objects, attachments and custom property values stay in HubSpot. Logged emails, notes and meetings become CRM notes.";
/// The host HubSpot serves most portals from, when the portal names none.
const DEFAULT_UI_DOMAIN: &str = "app.hubspot.com";

/// The ledger key of a HubSpot object, unique across portals.
pub(in crate::domain::service) fn key(portal: u64, kind: &str, id: &str) -> String {
    format!("{portal}:{kind}:{id}")
}

fn record_key(portal: u64, object: ObjectType, id: &RecordId) -> String {
    key(portal, object.as_ref(), id.as_str())
}

/// The record's page in HubSpot.
fn record_url(inventory: &Inventory, object: ObjectType, id: &RecordId) -> String {
    let host = inventory
        .portal
        .ui_domain
        .as_deref()
        .filter(|host| {
            host.bytes()
                .all(|b| b.is_ascii_alphanumeric() || b == b'.' || b == b'-')
        })
        .unwrap_or(DEFAULT_UI_DOMAIN);
    format!(
        "https://{host}/contacts/{}/record/{}/{}",
        inventory.portal.id,
        object.type_id(),
        id.as_str()
    )
}

/// The host of a website URL, as a domain candidate.
fn website_host(website: &str) -> Option<&str> {
    let rest = website.split_once("://").map_or(website, |(_, rest)| rest);
    let host = rest.split(['/', '?', '#']).next()?;
    let host = host.rsplit_once('@').map_or(host, |(_, host)| host);
    let host = host.split(':').next()?;
    let host = host.strip_prefix("www.").unwrap_or(host);
    (!host.is_empty()).then_some(host)
}

fn stage_outcome(stage: &Stage) -> DealOutcome {
    match (stage.closed, stage.probability) {
        (false, _) => DealOutcome::Open,
        (true, Some(probability)) if probability >= 1.0 => DealOutcome::Won,
        (true, _) => DealOutcome::Lost,
    }
}

fn links(portal: u64, links: &[CompanyLink]) -> Vec<CrmCompanyLink> {
    links
        .iter()
        .map(|link| CrmCompanyLink {
            company: record_key(portal, ObjectType::Company, &link.company),
            primary: link.primary,
        })
        .collect()
}

/// A HubSpot timestamp (ISO 8601) as a moment.
fn moment(value: Option<&str>) -> Option<chrono::DateTime<chrono::Utc>> {
    chrono::DateTime::parse_from_rfc3339(value?)
        .ok()
        .map(|moment| moment.to_utc())
}

/// Plain text as markdown that reads the same: each line is its own
/// paragraph, since markdown joins single line breaks, and the characters
/// markdown would act on are escaped.
pub(super) fn plain_text(text: &str) -> String {
    let lines: Vec<String> = text
        .lines()
        .map(str::trim)
        .filter(|line| !line.is_empty())
        .map(escaped)
        .collect();
    lines.join("\n\n")
}

fn escaped(line: &str) -> String {
    let mut out = String::with_capacity(line.len() + 8);
    for (at, character) in line.chars().enumerate() {
        let acts = matches!(
            character,
            '\\' | '`' | '*' | '_' | '[' | ']' | '(' | ')' | '<' | '>' | '#' | '|' | '~'
        ) || (at == 0 && matches!(character, '-' | '+' | '='));
        if acts {
            out.push('\\');
        }
        out.push(character);
    }
    // "1." or "1)" at the start of a line would start a numbered list.
    let digits = out.bytes().take_while(u8::is_ascii_digit).count();
    if digits > 0 && matches!(out.as_bytes().get(digits), Some(b'.' | b')')) {
        out.insert(digits, '\\');
    }
    out
}

/// An activity body as text: HubSpot keeps notes, meeting descriptions and
/// emails sent from it as HTML. HTML that cannot be converted is no body.
fn body_text(body: &ActivityBody) -> Option<String> {
    match body {
        ActivityBody::Text(text) => Some(plain_text(text)),
        // The conversion puts each block on its own line; a note is
        // markdown, where only a blank line separates paragraphs.
        ActivityBody::Html(html) => {
            let text = email_utils::body_parsed::html_to_linked_plaintext(html)?;
            let blocks: Vec<&str> = text
                .lines()
                .map(str::trim_end)
                .filter(|line| !line.is_empty())
                .collect();
            // "!" before a link would make it an image, which opens its
            // address on sight.
            Some(blocks.join("\n\n").replace("![", "! ["))
        }
    }
}

/// How HubSpot's email direction reads.
fn direction(value: &str) -> &str {
    match value {
        "EMAIL" => "Sent",
        "INCOMING_EMAIL" => "Received",
        "FORWARDED_EMAIL" => "Forwarded",
        other => other,
    }
}

fn line(label: &str, value: impl Into<String>) -> NoteLine {
    NoteLine {
        label: label.to_owned(),
        value: value.into(),
    }
}

/// A HubSpot time as the note states it, or as HubSpot sent it.
fn time(value: &str) -> String {
    moment(Some(value)).map_or_else(
        || value.to_owned(),
        crate::domain::service::crm_workspace::note_time,
    )
}

fn activity(portal: u64, activity: &Activity) -> CrmActivity {
    let (kind, subject, internal_notes, lines) = match &activity.detail {
        ActivityDetail::Email {
            subject,
            direction: sent,
            from,
            to,
        } => {
            let mut lines = Vec::new();
            if let Some(from) = from {
                lines.push(line("From", from));
            }
            if !to.is_empty() {
                lines.push(line("To", to.join(", ")));
            }
            if let Some(sent) = sent {
                lines.push(line("Direction", direction(sent)));
            }
            (CrmActivityKind::Email, subject.clone(), None, lines)
        }
        ActivityDetail::Note => (CrmActivityKind::Note, None, None, Vec::new()),
        ActivityDetail::Meeting {
            title,
            internal_notes,
            start,
            end,
            location,
            outcome,
        } => {
            let mut lines = Vec::new();
            if let Some(start) = start {
                lines.push(line("Start", time(start)));
            }
            if let Some(end) = end {
                lines.push(line("End", time(end)));
            }
            if let Some(location) = location {
                lines.push(line("Location", location));
            }
            if let Some(outcome) = outcome {
                lines.push(line("Outcome", outcome.to_lowercase().replace('_', " ")));
            }
            let internal = internal_notes
                .clone()
                .and_then(|notes| body_text(&ActivityBody::Html(notes)));
            (CrmActivityKind::Meeting, title.clone(), internal, lines)
        }
    };
    let keys = |object: ObjectType, ids: &[RecordId]| {
        ids.iter()
            .map(|id| record_key(portal, object, id))
            .collect()
    };
    CrmActivity {
        key: key(portal, kind.as_ref(), activity.id.as_str()),
        kind,
        source: format!("HubSpot {} {}, portal {portal}", kind.as_ref(), activity.id),
        subject,
        body: activity.body.as_ref().and_then(body_text),
        internal_notes,
        lines,
        occurred: moment(activity.occurred.as_deref()).or(moment(activity.logged.as_deref())),
        owner: activity.owner.as_ref().map(ToString::to_string),
        attachments: activity.attachments,
        contacts: keys(ObjectType::Contact, &activity.contacts),
        companies: keys(ObjectType::Company, &activity.companies),
        deals: keys(ObjectType::Deal, &activity.deals),
    }
}

/// The portal in the shared CRM inventory's terms, with its logged
/// `activities` when the plan read them.
pub(in crate::domain::service) fn inventory(
    inventory: &Inventory,
    activities: Option<&[Activity]>,
) -> CrmInventory {
    let portal = inventory.portal.id;
    CrmInventory {
        pipelines: inventory
            .pipelines
            .iter()
            .map(|pipeline| CrmPipeline {
                key: key(portal, "pipeline", pipeline.id.as_str()),
                label: pipeline.label.clone(),
                stages: pipeline
                    .stages
                    .iter()
                    .map(|stage| CrmStage {
                        id: stage.id.as_str().to_owned(),
                        label: stage.label.clone(),
                        outcome: stage_outcome(stage),
                    })
                    .collect(),
            })
            .collect(),
        companies: inventory
            .companies
            .iter()
            .map(|company| CrmCompany {
                key: record_key(portal, ObjectType::Company, &company.id),
                fallback: format!("Company {}", company.id),
                url: Some(record_url(inventory, ObjectType::Company, &company.id)),
                name: company.name.clone(),
                domain: company
                    .domain
                    .as_deref()
                    .or(company.website.as_deref().and_then(website_host))
                    .map(str::to_owned),
                owner: company.owner.as_ref().map(ToString::to_string),
                losses: if company.additional_domains.is_empty() {
                    Vec::new()
                } else {
                    vec![CrmLoss::AdditionalDomains]
                },
            })
            .collect(),
        contacts: inventory
            .contacts
            .iter()
            .map(|contact| CrmContact {
                key: record_key(portal, ObjectType::Contact, &contact.id),
                fallback: format!("Contact {}", contact.id),
                url: Some(record_url(inventory, ObjectType::Contact, &contact.id)),
                name: Some(
                    [contact.first_name.as_deref(), contact.last_name.as_deref()]
                        .into_iter()
                        .flatten()
                        .map(str::trim)
                        .filter(|part| !part.is_empty())
                        .collect::<Vec<_>>()
                        .join(" "),
                ),
                emails: contact
                    .email
                    .iter()
                    .chain(&contact.additional_emails)
                    .cloned()
                    .collect(),
                companies: links(portal, &contact.companies),
            })
            .collect(),
        deals: inventory
            .deals
            .iter()
            .map(|deal| CrmDeal {
                key: record_key(portal, ObjectType::Deal, &deal.id),
                fallback: format!("Deal {}", deal.id),
                url: Some(record_url(inventory, ObjectType::Deal, &deal.id)),
                name: deal.name.clone(),
                pipeline: deal
                    .pipeline
                    .as_ref()
                    .map(|id| key(portal, "pipeline", id.as_str())),
                stage: deal.stage.as_ref().map(|id| id.as_str().to_owned()),
                unstaged_outcome: DealOutcome::Open,
                amount: deal.amount,
                currency: deal.currency.clone(),
                close_date: deal.close_date.clone(),
                companies: links(portal, &deal.companies),
                owner: deal.owner.as_ref().map(ToString::to_string),
                losses: Vec::new(),
            })
            .collect(),
        owners: inventory
            .owners
            .iter()
            .map(|owner| (owner.id.to_string(), owner.email.clone()))
            .collect(),
        default_currency: inventory.portal.currency.clone(),
        custom_properties: inventory
            .custom_properties
            .iter()
            .flat_map(|custom| {
                custom
                    .names
                    .iter()
                    .map(move |name| format!("{}.{name}", custom.object.plural()))
            })
            .collect(),
        activities: activities
            .unwrap_or_default()
            .iter()
            .map(|one| activity(portal, one))
            .collect(),
        warnings: inventory.warnings.clone(),
        not_imported: match activities {
            Some(_) => NOT_IMPORTED_BESIDE_ACTIVITIES,
            None => NOT_IMPORTED,
        },
    }
}

/// Every planned row of a HubSpot portal.
#[cfg(test)]
pub(in crate::domain::service) fn rows(
    portal: &Inventory,
    team: &crate::domain::ports::CrmTeam,
    crm: &dyn crate::domain::ports::CrmImportWriter,
) -> crate::domain::ports::Result<Vec<crate::domain::ports::PlanRow>> {
    crate::domain::service::crm_workspace::plan::rows(
        &inventory(portal, None),
        crate::domain::service::crm_workspace::CrmKinds::HUBSPOT,
        team,
        crm,
    )
}

#[cfg(test)]
pub(in crate::domain::service) use crate::domain::service::crm_workspace::plan::link_existing;
