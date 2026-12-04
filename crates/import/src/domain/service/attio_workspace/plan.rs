//! An Attio workspace as the shared CRM inventory: ledger keys
//! `{workspace_id}:{object}:{record_id}`, record links (Attio's `web_url`), one "Attio deals"
//! pipeline from the deal stages, and what only Attio records can lose.

use std::collections::HashSet;

use import_attio::domain::{DealOwner, Inventory, Object, RecordId, Stage, StageId};

use crate::domain::models::CrmLoss;
use crate::domain::ports::DealOutcome;
use crate::domain::service::crm_workspace::plan::{
    CrmCompany, CrmCompanyLink, CrmContact, CrmDeal, CrmInventory, CrmPipeline, CrmStage,
};

/// Said once per plan: what an Attio import never reads.
const NOT_IMPORTED: &str = "Notes, tasks, comments, lists, emails, calls, meetings, custom objects and custom attribute values stay in Attio, as do standard fields beyond names, domains, email addresses, company links and a deal's value, stage and owner: phone numbers, locations, select values such as categories, and the rest.";
/// The one pipeline Attio's deal stages become.
const PIPELINE: &str = "Attio deals";
/// The stage titles, as lowercase words, that end a deal won: Attio's
/// default "Won 🎉", and the "Closed won" many CRMs name it.
const WON_STAGES: [&[&str]; 2] = [&["won"], &["closed", "won"]];
/// Attio's default open deal stages, as lowercase words: an open outcome for
/// them needs no note.
const DEFAULT_OPEN_STAGES: [&[&str]; 2] = [&["lead"], &["in", "progress"]];
/// The stage titles, as lowercase words, that end a deal lost: Attio's
/// default "Lost", and the "Closed lost" many CRMs name it.
const LOST_STAGES: [&[&str]; 2] = [&["lost"], &["closed", "lost"]];

/// The ledger key of an Attio object, unique across workspaces.
pub(in crate::domain::service) fn key(workspace: uuid::Uuid, object: &str, id: &str) -> String {
    format!("{workspace}:{object}:{id}")
}

fn record_key(inventory: &Inventory, object: Object, id: &RecordId) -> String {
    key(inventory.workspace.id, object.slug(), &id.to_string())
}

fn pipeline_key(inventory: &Inventory) -> String {
    key(inventory.workspace.id, "pipeline", Object::Deals.slug())
}

/// A stage's outcome from its title alone. Attio's confetti is a display
/// preference any stage can turn on, so it never decides the outcome.
fn stage_outcome(stage: &Stage) -> DealOutcome {
    let words = title_words(&stage.title);
    if WON_STAGES.iter().any(|won| words == *won) {
        DealOutcome::Won
    } else if LOST_STAGES.iter().any(|lost| words == *lost) {
        DealOutcome::Lost
    } else {
        DealOutcome::Open
    }
}

/// A warning for a live stage whose deals import as open by inference: one
/// whose confetti suggests a win its title does not name, or a custom title
/// (not Won, Lost or one of Attio's default open stages) that holds deals and
/// may end deals in the team's workflow ("Contract signed").
fn ambiguous_stage(stage: &Stage, holds_deals: bool) -> Option<String> {
    if stage.archived || stage_outcome(stage) != DealOutcome::Open {
        return None;
    }
    if stage.celebration_enabled {
        return Some(format!(
            "Attio deal stage \"{}\" shows confetti but is not named Won, so its deals are imported as open.",
            stage.title
        ));
    }
    let words = title_words(&stage.title);
    (holds_deals && !DEFAULT_OPEN_STAGES.iter().any(|open| words == *open)).then(|| {
        format!(
            "Attio deal stage \"{}\" is not named Won or Lost, so its deals are imported as open.",
            stage.title
        )
    })
}

/// A warning for deals whose stage Attio's stage list (archived stages
/// included) does not have: they are imported without a stage.
fn unlisted_stages(deals: usize) -> Option<String> {
    match deals {
        0 => None,
        1 => Some("1 Attio deal is in a stage missing from Attio's stage list, so it is imported without a stage.".to_owned()),
        deals => Some(format!(
            "{deals} Attio deals are in stages missing from Attio's stage list, so they are imported without a stage."
        )),
    }
}

/// A title's words, lowercased, ignoring spacing and symbols such as emoji
/// ("Closed Lost", "Won 🎉").
fn title_words(title: &str) -> Vec<String> {
    title
        .to_lowercase()
        .split(|c: char| !c.is_alphanumeric())
        .filter(|word| !word.is_empty())
        .map(str::to_owned)
        .collect()
}

fn company_link(inventory: &Inventory, company: Option<&RecordId>) -> Vec<CrmCompanyLink> {
    company
        .map(|company| CrmCompanyLink {
            company: record_key(inventory, Object::Companies, company),
            primary: true,
        })
        .into_iter()
        .collect()
}

/// The workspace in the shared CRM inventory's terms.
pub(in crate::domain::service) fn inventory(inventory: &Inventory) -> CrmInventory {
    let archived: HashSet<&StageId> = inventory
        .stages
        .iter()
        .filter(|stage| stage.archived)
        .map(|stage| &stage.id)
        .collect();
    let listed: HashSet<&StageId> = inventory.stages.iter().map(|stage| &stage.id).collect();
    let with_deals: HashSet<&StageId> = inventory
        .deals
        .iter()
        .filter_map(|deal| deal.stage.as_ref())
        .collect();
    let unlisted = inventory
        .deals
        .iter()
        .filter(|deal| {
            deal.stage
                .as_ref()
                .is_some_and(|stage| !listed.contains(stage))
        })
        .count();
    // Deals off in the workspace: no stages and no deals, so no pipeline.
    let pipelines = (!inventory.stages.is_empty() || !inventory.deals.is_empty())
        .then(|| CrmPipeline {
            key: pipeline_key(inventory),
            label: PIPELINE.to_owned(),
            stages: inventory
                .stages
                .iter()
                .filter(|stage| !stage.archived)
                .map(|stage| CrmStage {
                    id: stage.id.0.to_string(),
                    label: stage.title.clone(),
                    outcome: stage_outcome(stage),
                })
                .collect(),
        })
        .into_iter()
        .collect();
    CrmInventory {
        pipelines,
        activities: Vec::new(),
        companies: inventory
            .companies
            .iter()
            .map(|company| CrmCompany {
                key: record_key(inventory, Object::Companies, &company.id),
                fallback: format!("Company {}", company.id),
                url: company.url.clone(),
                name: company.name.clone(),
                domain: company.domains.first().cloned(),
                owner: None,
                losses: if company.domains.len() > 1 {
                    vec![CrmLoss::AdditionalDomains]
                } else {
                    Vec::new()
                },
            })
            .collect(),
        contacts: inventory
            .people
            .iter()
            .map(|person| CrmContact {
                key: record_key(inventory, Object::People, &person.id),
                fallback: format!("Person {}", person.id),
                url: person.url.clone(),
                name: person
                    .full_name
                    .as_deref()
                    .map(str::trim)
                    .filter(|name| !name.is_empty())
                    .map(str::to_owned)
                    .or_else(|| {
                        Some(
                            [person.first_name.as_deref(), person.last_name.as_deref()]
                                .into_iter()
                                .flatten()
                                .map(str::trim)
                                .filter(|part| !part.is_empty())
                                .collect::<Vec<_>>()
                                .join(" "),
                        )
                    }),
                emails: person.emails.clone(),
                companies: company_link(inventory, person.company.as_ref()),
            })
            .collect(),
        deals: inventory
            .deals
            .iter()
            .map(|deal| {
                let mut losses = Vec::new();
                if !deal.people.is_empty() {
                    losses.push(CrmLoss::DealPeople);
                }
                if deal.owner == Some(DealOwner::NotAMember) {
                    losses.push(CrmLoss::OwnerNotMember);
                }
                if deal
                    .stage
                    .as_ref()
                    .is_some_and(|stage| archived.contains(stage))
                {
                    losses.push(CrmLoss::ArchivedStage);
                }
                CrmDeal {
                    key: record_key(inventory, Object::Deals, &deal.id),
                    fallback: format!("Deal {}", deal.id),
                    url: deal.url.clone(),
                    name: deal.name.clone(),
                    pipeline: Some(pipeline_key(inventory)),
                    stage: deal
                        .stage
                        .filter(|stage| listed.contains(stage))
                        .map(|stage| stage.0.to_string()),
                    unstaged_outcome: deal
                        .stage
                        .as_ref()
                        .and_then(|id| inventory.stages.iter().find(|stage| &stage.id == id))
                        .map_or(DealOutcome::Open, stage_outcome),
                    amount: deal.value.as_ref().map(|value| value.amount),
                    currency: deal.value.as_ref().and_then(|value| value.currency.clone()),
                    close_date: None,
                    companies: company_link(inventory, deal.company.as_ref()),
                    owner: match deal.owner {
                        Some(DealOwner::Member(owner)) => Some(owner.0.to_string()),
                        Some(DealOwner::NotAMember) | None => None,
                    },
                    losses,
                }
            })
            .collect(),
        owners: inventory
            .members
            .iter()
            .map(|member| (member.id.0.to_string(), Some(member.email.clone())))
            .collect(),
        default_currency: None,
        custom_properties: inventory
            .custom_attributes
            .iter()
            .flat_map(|custom| {
                custom
                    .slugs
                    .iter()
                    .map(move |slug| format!("{}.{slug}", custom.object.slug()))
            })
            .collect(),
        warnings: inventory
            .warnings
            .iter()
            .cloned()
            .chain(
                inventory
                    .stages
                    .iter()
                    .filter_map(|stage| ambiguous_stage(stage, with_deals.contains(&stage.id))),
            )
            .chain(unlisted_stages(unlisted))
            .collect(),
        not_imported: NOT_IMPORTED,
    }
}
