//! Turn a source-neutral CRM inventory into decided plan rows: what each
//! object becomes in Macro CRM, what it links to, and what it loses. Each
//! source converts its own read into a [`CrmInventory`] first, computing
//! ledger keys, record URLs and source-specific losses there.

use std::collections::{HashMap, HashSet};

use models_databases::MAX_OPTION_LABEL_LEN;

use super::{
    ActivityDeal, ActivityPlan, ActivityRecord, CrmActivityKind, CrmKinds, CrmMeta, CrmObject,
    DealPlan, NoteLine, PlanSummary,
};
use crate::domain::models::{
    CrmLoss, ImportEntity, ImportKind, ImportSource, ImportStatus, NotionAlreadyImported,
    NotionDecision, NotionPlanItem,
};
use crate::domain::ports::{CrmImportWriter, CrmTeam, DealOutcome, PlanRow, Result};

/// Longest title kept for a row: CRM display names are capped at 200 characters.
const TITLE_CHARS: usize = 200;

/// Everything a CRM import plans from, in no source's terms.
#[derive(Debug, Clone, Default, PartialEq)]
pub(in crate::domain::service) struct CrmInventory {
    /// Deal pipelines in display order.
    pub pipelines: Vec<CrmPipeline>,
    /// Companies.
    pub companies: Vec<CrmCompany>,
    /// Contacts.
    pub contacts: Vec<CrmContact>,
    /// Deals.
    pub deals: Vec<CrmDeal>,
    /// Logged emails, notes and meetings.
    pub activities: Vec<CrmActivity>,
    /// Each source owner's login email, by owner id.
    pub owners: HashMap<String, Option<String>>,
    /// The currency of deals that name none.
    pub default_currency: Option<String>,
    /// Source-defined properties or attributes, as `object.name`.
    pub custom_properties: Vec<String>,
    /// What the read skipped, with a reason; ids only.
    pub warnings: Vec<String>,
    /// Said once per plan: what this source's import never reads.
    pub not_imported: &'static str,
}

/// A deal pipeline.
#[derive(Debug, Clone, PartialEq)]
pub(in crate::domain::service) struct CrmPipeline {
    /// Ledger key.
    pub key: String,
    /// Display label.
    pub label: String,
    /// Live stages in display order.
    pub stages: Vec<CrmStage>,
}

/// One stage of a pipeline.
#[derive(Debug, Clone, PartialEq)]
pub(in crate::domain::service) struct CrmStage {
    /// The source's stage id, as deals name it.
    pub id: String,
    /// Display label.
    pub label: String,
    /// What reaching it means for a deal.
    pub outcome: DealOutcome,
}

/// A link from a contact or deal to a company.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(in crate::domain::service) struct CrmCompanyLink {
    /// The company's ledger key.
    pub company: String,
    /// The source's primary link (one per record at most).
    pub primary: bool,
}

/// A company.
#[derive(Debug, Clone, PartialEq)]
pub(in crate::domain::service) struct CrmCompany {
    /// Ledger key.
    pub key: String,
    /// Title when it has neither name nor domain (`Company 123`).
    pub fallback: String,
    /// Its page in the source.
    pub url: Option<String>,
    /// Name.
    pub name: Option<String>,
    /// The domain to key it by, before CRM's rules.
    pub domain: Option<String>,
    /// Its owner in the source.
    pub owner: Option<String>,
    /// What the source conversion already found lost.
    pub losses: Vec<CrmLoss>,
}

/// A contact.
#[derive(Debug, Clone, PartialEq)]
pub(in crate::domain::service) struct CrmContact {
    /// Ledger key.
    pub key: String,
    /// Title when it has neither name nor address.
    pub fallback: String,
    /// Its page in the source.
    pub url: Option<String>,
    /// Full name.
    pub name: Option<String>,
    /// Addresses, primary first, as the source writes them.
    pub emails: Vec<String>,
    /// Companies it is linked to.
    pub companies: Vec<CrmCompanyLink>,
}

/// A deal.
#[derive(Debug, Clone, PartialEq)]
pub(in crate::domain::service) struct CrmDeal {
    /// Ledger key.
    pub key: String,
    /// Title when it has no name.
    pub fallback: String,
    /// Its page in the source.
    pub url: Option<String>,
    /// Name.
    pub name: Option<String>,
    /// Its pipeline's ledger key.
    pub pipeline: Option<String>,
    /// Its stage's id in that pipeline.
    pub stage: Option<String>,
    /// Its outcome when its stage is not one of the pipeline's options (an
    /// archived stage whose title still says Won or Lost).
    pub unstaged_outcome: DealOutcome,
    /// Amount.
    pub amount: Option<f64>,
    /// ISO 4217 code.
    pub currency: Option<String>,
    /// Expected or actual close, as the source sends it (ISO 8601).
    pub close_date: Option<String>,
    /// Companies it is linked to.
    pub companies: Vec<CrmCompanyLink>,
    /// Its owner in the source.
    pub owner: Option<String>,
    /// What the source conversion already found lost.
    pub losses: Vec<CrmLoss>,
}

/// A logged email, note or meeting.
#[derive(Debug, Clone, PartialEq)]
pub(in crate::domain::service) struct CrmActivity {
    /// Ledger key.
    pub key: String,
    /// What it is.
    pub kind: CrmActivityKind,
    /// Where it comes from, for the note (`HubSpot email 9001, portal 2481`).
    pub source: String,
    /// An email's subject or a meeting's title.
    pub subject: Option<String>,
    /// Its body as text.
    pub body: Option<String>,
    /// A meeting's internal notes as text.
    pub internal_notes: Option<String>,
    /// Further facts the note lists (From, To, Start, Location).
    pub lines: Vec<NoteLine>,
    /// When it happened.
    pub occurred: Option<chrono::DateTime<chrono::Utc>>,
    /// Who logged it, in the source.
    pub owner: Option<String>,
    /// Files attached to it, which are not read.
    pub attachments: u32,
    /// Ledger keys of the contacts it is filed under.
    pub contacts: Vec<String>,
    /// Ledger keys of the companies it is filed under.
    pub companies: Vec<String>,
    /// Ledger keys of the deals it is filed under.
    pub deals: Vec<String>,
}

/// Longest body or internal notes a note keeps, in characters: what HubSpot
/// itself allows a note.
pub(in crate::domain::service) const NOTE_BODY_CHARS: usize = 65_536;
/// Longest stretch of a note's first line used to name it.
const NOTE_NAME_CHARS: usize = 80;

fn title(value: &str) -> String {
    value.trim().chars().take(TITLE_CHARS).collect()
}

/// `label` followed by `suffix`, shortened to fit a select option.
fn fit(label: &str, suffix: &str) -> String {
    let room = MAX_OPTION_LABEL_LEN - suffix.chars().count();
    let base: String = label.chars().take(room).collect();
    format!("{}{suffix}", base.trim_end())
}

/// The company a contact or deal is filed under: its primary, else its first
/// link, among companies the plan holds; and whether it linked to others,
/// counting companies outside the plan, whose link is lost too.
fn company_of<'a>(links: &'a [CrmCompanyLink], planned: &HashSet<&str>) -> (Option<&'a str>, bool) {
    let known: Vec<&CrmCompanyLink> = links
        .iter()
        .filter(|link| planned.contains(link.company.as_str()))
        .collect();
    let chosen = known
        .iter()
        .find(|link| link.primary)
        .or(known.first())
        .map(|link| link.company.as_str());
    let linked: HashSet<&str> = links.iter().map(|link| link.company.as_str()).collect();
    (chosen, linked.len() > 1)
}

fn plan_item(decision: NotionDecision, reason: Option<&str>) -> NotionPlanItem {
    NotionPlanItem {
        decision: Some(decision),
        reason: reason.map(str::to_owned),
        path: Vec::new(),
        rows: None,
        sample_titles: Vec::new(),
        task_fields: None,
        // CRM records belong to the team: every member with CRM access sees them.
        shared: true,
        shared_reason: None,
        shareable: false,
        already_imported: None,
        dependency_of: Vec::new(),
        inline_on: Vec::new(),
    }
}

fn row(
    kind: ImportKind,
    foreign_id: String,
    parent: Option<String>,
    meta: CrmMeta,
) -> Result<PlanRow> {
    Ok(PlanRow {
        kind,
        foreign_id,
        parent_foreign_id: parent,
        metadata: serde_json::to_value(meta)?,
    })
}

/// `YYYY-MM-DD` from an ISO timestamp.
fn date(value: &str) -> Option<String> {
    let day = value.get(..10)?;
    let bytes = day.as_bytes();
    (bytes.len() == 10
        && bytes[4] == b'-'
        && bytes[7] == b'-'
        && day
            .bytes()
            .enumerate()
            .all(|(i, b)| i == 4 || i == 7 || b.is_ascii_digit()))
    .then(|| day.to_owned())
}

/// Every planned row, parents first: pipelines, companies, contacts, deals.
pub(in crate::domain::service) fn rows(
    inventory: &CrmInventory,
    kinds: CrmKinds,
    team: &CrmTeam,
    crm: &dyn CrmImportWriter,
) -> Result<Vec<PlanRow>> {
    let members: HashMap<&str, &str> = team
        .members
        .iter()
        .map(|member| (member.email.as_str(), member.user_id.as_str()))
        .collect();
    let member_of = |owner: &str| -> Option<String> {
        inventory
            .owners
            .get(owner)
            .cloned()
            .flatten()
            .map(|email| email.to_lowercase())
            .and_then(|email| members.get(email.as_str()).map(|id| (*id).to_owned()))
    };
    let mut named_owners: HashSet<&str> = HashSet::new();
    let mut rows = Vec::new();

    let mut stages_of: HashMap<&str, HashMap<&str, (String, DealOutcome)>> = HashMap::new();
    for pipeline in &inventory.pipelines {
        let mut labels: Vec<String> = Vec::new();
        let mut by_id = HashMap::new();
        for stage in &pipeline.stages {
            // Stage labels name options, which differ without case and hold
            // at most MAX_OPTION_LABEL_LEN characters: a repeated label gets
            // a suffix, and the label is shortened to keep it within the limit.
            let mut label = title(&stage.label);
            if label.is_empty() {
                label = format!("Stage {}", labels.len() + 1);
            }
            let mut unique = fit(&label, "");
            let mut n = 2;
            while labels
                .iter()
                .any(|taken| taken.to_lowercase() == unique.to_lowercase())
            {
                unique = fit(&label, &format!(" ({n})"));
                n += 1;
            }
            by_id.insert(stage.id.as_str(), (unique.clone(), stage.outcome));
            labels.push(unique);
        }
        stages_of.insert(pipeline.key.as_str(), by_id);
        rows.push(row(
            kinds.pipeline,
            pipeline.key.clone(),
            None,
            CrmMeta {
                warnings: Vec::new(),
                title: title(&pipeline.label),
                url: None,
                plan: plan_item(NotionDecision::Copy, None),
                object: CrmObject::Pipeline { stages: labels },
                losses: Vec::new(),
                summary: None,
                team: None,
            },
        )?);
    }

    let planned: HashSet<&str> = inventory
        .companies
        .iter()
        .map(|company| company.key.as_str())
        .collect();
    let mut domains: HashSet<String> = HashSet::new();
    for company in &inventory.companies {
        let mut losses = Vec::new();
        let raw = company.domain.as_deref();
        let domain = raw.and_then(|raw| crm.company_domain(raw));
        // Counted the way CRM matches domains: trimmed, without a trailing
        // dot, case-insensitively.
        if let Some(domain) = &domain
            && !domains.insert(domain.trim().trim_end_matches('.').to_ascii_lowercase())
        {
            losses.push(CrmLoss::MergedCompany);
        }
        if raw.is_some() && domain.is_none() {
            losses.push(CrmLoss::DomainRejected);
        }
        losses.extend(company.losses.iter().copied());
        if let Some(owner) = &company.owner {
            named_owners.insert(owner);
            losses.push(CrmLoss::CompanyOwner);
        }
        let name = company
            .name
            .as_deref()
            .map(title)
            .filter(|name| !name.is_empty())
            .or_else(|| domain.clone())
            .unwrap_or_else(|| company.fallback.clone());
        rows.push(row(
            kinds.company,
            company.key.clone(),
            None,
            CrmMeta {
                warnings: Vec::new(),
                title: name,
                url: company.url.clone(),
                plan: plan_item(NotionDecision::Copy, None),
                object: CrmObject::Company { domain },
                losses,
                summary: None,
                team: None,
            },
        )?);
    }

    let mut primaries: HashSet<String> = HashSet::new();
    for contact in &inventory.contacts {
        let mut losses = Vec::new();
        let mut emails: Vec<String> = Vec::new();
        for email in &contact.emails {
            let email = email.trim().to_lowercase();
            if email.contains('@') && !emails.contains(&email) {
                emails.push(email);
            }
        }
        if let Some(primary) = emails.first()
            && !primaries.insert(primary.clone())
        {
            losses.push(CrmLoss::MergedContact);
        }
        let (company, extra) = company_of(&contact.companies, &planned);
        if extra {
            losses.push(CrmLoss::ExtraCompanyLinks);
        }
        let company = company.map(str::to_owned);
        let name = contact
            .name
            .as_deref()
            .map(title)
            .filter(|name| !name.is_empty())
            .or_else(|| emails.first().cloned())
            .unwrap_or_else(|| contact.fallback.clone());
        rows.push(row(
            kinds.contact,
            contact.key.clone(),
            company.clone(),
            CrmMeta {
                warnings: Vec::new(),
                title: name,
                url: contact.url.clone(),
                plan: plan_item(NotionDecision::Copy, None),
                object: CrmObject::Contact { emails, company },
                losses,
                summary: None,
                team: None,
            },
        )?);
    }

    for deal in &inventory.deals {
        rows.push(deal_row(
            inventory,
            kinds,
            deal,
            &stages_of,
            &planned,
            crm,
            &member_of,
            &mut named_owners,
        )?);
    }

    if let Some(activity_kinds) = kinds.activities {
        // What an activity can be filed under: every planned contact and
        // company, and the deals with their titles and pages.
        let people: HashMap<&str, String> = inventory
            .contacts
            .iter()
            .zip(rows.iter().filter(|row| row.kind == kinds.contact))
            .map(|(contact, row)| Ok((contact.key.as_str(), row_title(row)?)))
            .collect::<Result<_>>()?;
        let companies: HashMap<&str, String> = inventory
            .companies
            .iter()
            .zip(rows.iter().filter(|row| row.kind == kinds.company))
            .map(|(company, row)| Ok((company.key.as_str(), row_title(row)?)))
            .collect::<Result<_>>()?;
        let deals: HashMap<&str, (String, Option<String>)> = inventory
            .deals
            .iter()
            .zip(rows.iter().filter(|row| row.kind == kinds.deal))
            .map(|(deal, row)| Ok((deal.key.as_str(), (row_title(row)?, deal.url.clone()))))
            .collect::<Result<_>>()?;
        for activity in &inventory.activities {
            rows.push(activity_row(
                inventory,
                kinds.source,
                activity_kinds.of(activity.kind),
                activity,
                &people,
                &companies,
                &deals,
            )?);
        }
    }

    let summary = PlanSummary {
        owners: u32::try_from(named_owners.len()).unwrap_or(u32::MAX),
        owners_matched: u32::try_from(
            named_owners
                .iter()
                .filter(|owner| member_of(owner).is_some())
                .count(),
        )
        .unwrap_or(u32::MAX),
        custom_properties: inventory.custom_properties.clone(),
    };
    // Every row carries the team the plan was staged for: the reviewed
    // plan is written into that team's CRM or not at all.
    for row in &mut rows {
        let mut meta: CrmMeta = serde_json::from_value(row.metadata.clone())?;
        meta.team = Some(team.team_id);
        row.metadata = serde_json::to_value(meta)?;
    }
    if let Some(first) = rows.first_mut() {
        let mut meta: CrmMeta = serde_json::from_value(first.metadata.clone())?;
        meta.summary = Some(summary);
        meta.warnings = inventory
            .warnings
            .iter()
            .cloned()
            .chain([inventory.not_imported.to_owned()])
            .collect();
        first.metadata = serde_json::to_value(meta)?;
    }
    Ok(rows)
}

#[expect(
    clippy::too_many_arguments,
    reason = "the plan's shared indexes, passed by reference"
)]
fn deal_row<'a>(
    inventory: &'a CrmInventory,
    kinds: CrmKinds,
    deal: &'a CrmDeal,
    stages_of: &HashMap<&str, HashMap<&str, (String, DealOutcome)>>,
    planned: &HashSet<&str>,
    crm: &dyn CrmImportWriter,
    member_of: &impl Fn(&str) -> Option<String>,
    named_owners: &mut HashSet<&'a str>,
) -> Result<PlanRow> {
    let mut losses = Vec::new();
    let pipeline = deal
        .pipeline
        .as_deref()
        .filter(|key| stages_of.contains_key(key));
    let (company, extra) = company_of(&deal.companies, planned);
    if extra {
        losses.push(CrmLoss::ExtraCompanyLinks);
    }
    let owner = deal.owner.as_deref().and_then(|owner| {
        named_owners.insert(owner);
        let member = member_of(owner);
        if member.is_none() {
            losses.push(CrmLoss::OwnerNotMember);
        }
        member
    });
    let (stage, outcome) = pipeline
        .and_then(|pipeline| {
            stages_of
                .get(pipeline)?
                .get(deal.stage.as_deref()?)
                .cloned()
        })
        .map_or((None, deal.unstaged_outcome), |(label, outcome)| {
            (Some(label), outcome)
        });
    let currency = deal
        .currency
        .clone()
        .or_else(|| inventory.default_currency.clone())
        .map(|code| code.to_uppercase());
    let supported = currency
        .as_deref()
        .is_some_and(|code| crm.supports_currency(code));
    if deal.amount.is_some() && !supported {
        losses.push(CrmLoss::UnsupportedCurrency);
    }
    let pipeline_key = pipeline.map(str::to_owned);
    let company_key = company.map(str::to_owned);
    let decision = match (&pipeline_key, &company_key) {
        (None, _) => {
            losses.push(CrmLoss::DealWithoutPipeline);
            (
                NotionDecision::Skip,
                Some("Its pipeline is archived or missing."),
            )
        }
        (_, None) => {
            losses.push(CrmLoss::DealWithoutCompany);
            (
                NotionDecision::Skip,
                Some("It has no company, and Macro pipelines track companies."),
            )
        }
        _ => (NotionDecision::Copy, None),
    };
    losses.extend(deal.losses.iter().copied());
    let name = deal
        .name
        .as_deref()
        .map(title)
        .filter(|name| !name.is_empty())
        .unwrap_or_else(|| deal.fallback.clone());
    row(
        kinds.deal,
        deal.key.clone(),
        pipeline_key.clone(),
        CrmMeta {
            warnings: Vec::new(),
            title: name,
            url: deal.url.clone(),
            plan: plan_item(decision.0, decision.1),
            object: CrmObject::Deal(Box::new(DealPlan {
                pipeline: pipeline_key.unwrap_or_default(),
                company: company_key.unwrap_or_default(),
                stage,
                outcome,
                amount: deal.amount.filter(|_| supported),
                currency: currency.filter(|_| supported),
                close_date: deal.close_date.as_deref().and_then(date),
                owner,
            })),
            losses,
            summary: None,
            team: None,
        },
    )
}

fn row_title(row: &PlanRow) -> Result<String> {
    Ok(serde_json::from_value::<CrmMeta>(row.metadata.clone())?.title)
}

/// `text` within a note's limit, and whether any of it was left out.
fn within_note(text: &str) -> (String, bool) {
    let text = text.trim();
    let kept: String = text.chars().take(NOTE_BODY_CHARS).collect();
    let shortened = kept.len() < text.len();
    (kept, shortened)
}

/// The plan key's last part, the record's id in its source.
fn source_id(key: &str) -> &str {
    key.rsplit(':').next().unwrap_or(key)
}

/// A body line as a name: a link as its text alone, and no markdown escapes
/// or leading heading or list marks.
fn plain_name(line: &str) -> String {
    let linked =
        lazy_regex::regex_replace_all!(r"\[([^\]]*)\]\([^)]*\)", line, |_, text: &str| text
            .to_owned());
    let unescaped =
        lazy_regex::regex_replace_all!(r"\\([[:punct:]])", &linked, |_, mark: &str| mark
            .to_owned());
    unescaped
        .trim_start_matches(|character| matches!(character, '#' | '*' | ' '))
        .to_owned()
}

fn activity_row(
    inventory: &CrmInventory,
    source: ImportSource,
    kind: ImportKind,
    activity: &CrmActivity,
    people: &HashMap<&str, String>,
    companies: &HashMap<&str, String>,
    deals: &HashMap<&str, (String, Option<String>)>,
) -> Result<PlanRow> {
    let mut losses = Vec::new();
    let mut shortened = false;
    let mut keep = |text: &Option<String>| {
        let (kept, cut) = within_note(text.as_deref()?);
        shortened |= cut;
        (!kept.is_empty()).then_some(kept)
    };
    let body = keep(&activity.body);
    let internal_notes = keep(&activity.internal_notes);
    if body.is_none() {
        losses.push(CrmLoss::ActivityWithoutBody);
    }
    if activity.attachments > 0 {
        losses.push(CrmLoss::ActivityAttachments);
    }

    // A contact or company the plan does not hold (archived, unreadable)
    // cannot be linked: the note names it instead.
    let mut unresolved = Vec::new();
    let mut filed = |keys: &[String], known: &HashMap<&str, String>, what: &str| {
        let mut records = Vec::new();
        for key in keys {
            match known.get(key.as_str()) {
                Some(title) => records.push(ActivityRecord {
                    key: key.clone(),
                    title: title.clone(),
                }),
                None => unresolved.push(format!("{what} {}", source_id(key))),
            }
        }
        records
    };
    let contacts = filed(&activity.contacts, people, "contact");
    let filed_companies = filed(&activity.companies, companies, "company");
    if !unresolved.is_empty() {
        losses.push(CrmLoss::ActivityUnresolvedLinks);
    }
    if shortened {
        losses.push(CrmLoss::ActivityBodyShortened);
    }

    // A deal is kept by name and link: a Macro note is filed under companies
    // and contacts only.
    let deals = activity
        .deals
        .iter()
        .map(|key| match deals.get(key.as_str()) {
            Some((title, url)) => ActivityDeal {
                title: title.clone(),
                url: url.clone(),
            },
            None => ActivityDeal {
                title: format!("Deal {}", source_id(key)),
                url: None,
            },
        })
        .collect();

    // Named for what it was: the subject, else how its body starts.
    let named = activity
        .subject
        .clone()
        .or_else(|| {
            body.as_deref()
                .and_then(|body| body.lines().next())
                .map(plain_name)
        })
        .map(|name| {
            name.trim()
                .chars()
                .take(NOTE_NAME_CHARS)
                .collect::<String>()
        })
        .filter(|name| !name.is_empty());
    // Named for where it came from and what it was.
    let label = format!("{} {}", source.label(), activity.kind.as_ref());
    let name = match named {
        Some(named) => format!("{label}: {named}"),
        None => label,
    };
    row(
        kind,
        activity.key.clone(),
        None,
        CrmMeta {
            warnings: Vec::new(),
            title: title(&name),
            url: None,
            plan: plan_item(NotionDecision::Copy, None),
            object: CrmObject::Activity(Box::new(ActivityPlan {
                kind: activity.kind,
                source: activity.source.clone(),
                occurred: activity.occurred,
                author: activity
                    .owner
                    .as_deref()
                    .and_then(|owner| inventory.owners.get(owner).cloned().flatten()),
                lines: {
                    let mut lines = activity.lines.clone();
                    if shortened {
                        lines.push(NoteLine {
                            label: "Body".into(),
                            value: format!(
                                "shortened to fit; the full text stays in {}",
                                source.label()
                            ),
                        });
                    }
                    lines
                },
                body,
                internal_notes,
                attachments: activity.attachments,
                contacts,
                companies: filed_companies,
                deals,
                unresolved,
            })),
            losses,
            summary: None,
            team: None,
        },
    )
}

/// Point rows a teammate already imported for the team at that copy.
pub(in crate::domain::service) fn link_existing(
    rows: &mut [PlanRow],
    copies: &[ImportEntity],
) -> Result<()> {
    // Indexed once, keeping the first imported copy of each object.
    let mut imported: HashMap<&str, &ImportEntity> = HashMap::new();
    for copy in copies {
        if copy.status == ImportStatus::Imported {
            imported.entry(copy.foreign_id.as_str()).or_insert(copy);
        }
    }
    for row in rows {
        let Some(copy) = imported.get(row.foreign_id.as_str()) else {
            continue;
        };
        let (Some(entity_id), Some(entity_type)) = (&copy.entity_id, &copy.entity_type) else {
            continue;
        };
        let mut meta: CrmMeta = serde_json::from_value(row.metadata.clone())?;
        meta.plan.already_imported = Some(NotionAlreadyImported {
            by: copy.user_id.clone(),
            entity_id: entity_id.clone(),
            entity_type: entity_type.clone(),
        });
        meta.plan.decision = Some(NotionDecision::Copy);
        row.metadata = serde_json::to_value(meta)?;
    }
    Ok(())
}
