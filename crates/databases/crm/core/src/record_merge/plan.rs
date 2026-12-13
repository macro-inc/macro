//! The merge's rules, independent of storage: which values stay, what a
//! teammate's sharing rule becomes, who blocks a merge, and the revision that
//! binds a commit to the review.

use std::collections::{BTreeMap, HashMap};

use properties_types::service::property_value::PropertyValue;
use sha2::{Digest, Sha256};
use uuid::Uuid;

use super::{
    DroppedLinkedin, DroppedRole, DroppedValue, FieldConflict, LinkedinConflict, MAX_MERGE_SOURCES,
    MergeBlock, MergeError, MergePreview, MergeRecordType, MergeTargets, OtherCompanyPerson,
    PeopleGroupBlock, PeopleMergeChoice, RoleConflict, SameAddressPerson, SharingRulesChoice,
};
use crate::email_rules::{EmailInclusionRule, EmailRuleDefinitionError, EmailRuleSet};
use crate::generic_email_domains::{is_generic_email_domain, is_personal_email_domain};

/// Who can see a property's values on a record.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ValueVisibility {
    /// A team or system property: anyone who sees the record sees it.
    Team,
    /// A teammate's own property, which the merging admin may not see.
    Private,
}

/// One record's value for one property, as the merge finds it.
#[derive(Debug, Clone, PartialEq)]
pub struct RecordValue {
    /// The record holding the value.
    pub record_id: Uuid,
    /// The property definition.
    pub property_id: Uuid,
    /// The property's name, for the review.
    pub property_name: String,
    /// Who can see the property.
    pub visibility: ValueVisibility,
    /// The stored value.
    pub value: PropertyValue,
}

/// A value the merge drops, for the merge log.
#[derive(Debug, Clone, PartialEq)]
pub struct DroppedRecordValue {
    /// The record merged away that held it.
    pub record_id: Uuid,
    /// The property definition.
    pub property_id: Uuid,
    /// Who could see it.
    pub visibility: ValueVisibility,
    /// The value.
    pub value: PropertyValue,
}

/// How the merge settles the records' own values.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct ValuePlan {
    /// Values the record that stays takes from a record merged away, because
    /// it has none: `(from record, property)`.
    pub moved: Vec<(Uuid, Uuid)>,
    /// Values dropped because another value was kept.
    pub dropped: Vec<DroppedRecordValue>,
    /// The team-visible differences the review shows, in property order.
    pub conflicts: Vec<FieldConflict>,
}

/// The value of the record that stays wins. Where it has none, the first
/// record merged away (by id) that has one gives it; equal values collapse.
/// Every other differing value is dropped: it goes to the merge log, and to
/// the review only when the team can see the property.
pub fn plan_values(targets: &MergeTargets, values: &[RecordValue]) -> ValuePlan {
    let mut by_property: BTreeMap<Uuid, Vec<&RecordValue>> = BTreeMap::new();
    for value in values {
        if value.record_id == targets.survivor() || targets.sources().contains(&value.record_id) {
            by_property
                .entry(value.property_id)
                .or_default()
                .push(value);
        }
    }

    let mut plan = ValuePlan::default();
    for (property_id, mut held) in by_property {
        // The survivor first, then sources in id order.
        held.sort_by_key(|value| (value.record_id != targets.survivor(), value.record_id));
        let kept = held[0];
        if kept.record_id != targets.survivor() {
            plan.moved.push((kept.record_id, property_id));
        }

        let dropped: Vec<&RecordValue> = held[1..]
            .iter()
            .copied()
            .filter(|value| value.value != kept.value)
            .collect();
        if dropped.is_empty() {
            continue;
        }
        plan.dropped
            .extend(dropped.iter().map(|value| DroppedRecordValue {
                record_id: value.record_id,
                property_id,
                visibility: value.visibility,
                value: value.value.clone(),
            }));
        if kept.visibility == ValueVisibility::Team {
            plan.conflicts.push(FieldConflict {
                property_id,
                property_name: kept.property_name.clone(),
                kept: kept.value.clone(),
                dropped: dropped
                    .iter()
                    .map(|value| DroppedValue {
                        record_id: value.record_id,
                        value: value.value.clone(),
                    })
                    .collect(),
            });
        }
    }
    plan
}

/// A teammate's sharing rule set after the merge, or `None` when it names no
/// record merged away. Keeping turns each rule naming one into rules for its
/// domains (companies) or addresses (contacts) as they are now, which match
/// the same mail; stopping removes the rule. The result is canonical: sorted,
/// without duplicates.
pub fn rewrite_sharing_rules(
    rules: &EmailRuleSet,
    record_type: MergeRecordType,
    merged: &HashMap<Uuid, Vec<String>>,
    choice: SharingRulesChoice,
) -> Result<Option<EmailRuleSet>, MergeError> {
    let names_merged = |rule: &EmailInclusionRule| match (record_type, rule) {
        (MergeRecordType::Company, EmailInclusionRule::Company { company_id }) => {
            merged.get(company_id)
        }
        (MergeRecordType::Contact, EmailInclusionRule::Contact { contact_id }) => {
            merged.get(contact_id)
        }
        _ => None,
    };
    if !rules
        .include
        .iter()
        .any(|rule| names_merged(rule).is_some())
    {
        return Ok(None);
    }

    let mut include = Vec::with_capacity(rules.include.len());
    for rule in &rules.include {
        match names_merged(rule) {
            None => include.push(rule.clone()),
            Some(_) if choice == SharingRulesChoice::Stop => {}
            Some(identifiers) => {
                include.extend(identifiers.iter().map(|identifier| match record_type {
                    MergeRecordType::Company => EmailInclusionRule::Domain {
                        domain: identifier.clone(),
                    },
                    MergeRecordType::Contact => EmailInclusionRule::Address {
                        address: identifier.clone(),
                    },
                }))
            }
        }
    }
    include.sort();
    include.dedup();

    let rewritten = EmailRuleSet {
        schema_version: rules.schema_version,
        include,
    };
    match rewritten.validate_shape() {
        Ok(()) => Ok(Some(rewritten)),
        Err(EmailRuleDefinitionError::TooManyRules | EmailRuleDefinitionError::TooLarge) => {
            Err(MergeError::SharingRulesTooLarge)
        }
        Err(error) => Err(MergeError::Invalid(error.to_string())),
    }
}

/// A person filed under one of the merged records, with every address they
/// hold.
#[derive(Debug, Clone)]
pub struct FiledPerson {
    /// Contact id.
    pub contact_id: Uuid,
    /// Contact name, when it has one.
    pub name: Option<String>,
    /// The record it is filed under.
    pub record_id: Uuid,
    /// Whether the contact is archived.
    pub archived: bool,
    /// Every address it holds, lowercased.
    pub addresses: Vec<String>,
}

/// People under different records holding one address block the merge: it
/// would file two people with one address under the record that stays. People
/// are merged only when the commit names them (`people_merges`), so every one
/// of them is listed, archived ones too.
pub fn same_address_block(people: &[FiledPerson]) -> Option<MergeBlock> {
    let mut holders: BTreeMap<&str, Vec<&FiledPerson>> = BTreeMap::new();
    for person in people {
        for address in &person.addresses {
            holders.entry(address.as_str()).or_default().push(person);
        }
    }

    let mut blocking = Vec::new();
    for (address, held) in holders {
        let first = held[0].record_id;
        if held.iter().all(|person| person.record_id == first) {
            continue;
        }
        blocking.extend(held.into_iter().map(|person| SameAddressPerson {
            address: address.to_string(),
            contact_id: person.contact_id,
            name: person.name.clone(),
            record_id: person.record_id,
            archived: person.archived,
        }));
    }
    (!blocking.is_empty()).then_some(MergeBlock::SameAddressPeople { people: blocking })
}

/// People under different records linked by the addresses they share. Merging
/// the records files them under one record, so each group becomes one person.
#[derive(Debug, Clone)]
pub struct SameAddressGroup {
    /// The addresses held under more than one record, sorted.
    pub addresses: Vec<String>,
    /// The people, in id order.
    pub people: Vec<FiledPerson>,
}

impl SameAddressGroup {
    /// The group's contacts, sorted.
    pub fn contact_ids(&self) -> Vec<Uuid> {
        self.people.iter().map(|person| person.contact_id).collect()
    }

    /// The domains of every address anyone in the group holds.
    pub fn domains(&self) -> impl Iterator<Item = &str> {
        self.people
            .iter()
            .flat_map(|person| person.addresses.iter())
            .filter_map(|address| address.rsplit_once('@').map(|(_, domain)| domain))
    }
}

/// The people `same_address_block` lists, in groups: everyone holding an
/// address someone under another record holds joins that address's group,
/// and groups with a person in common are one. Someone sharing an address
/// only with people under their own record is in no group. Groups are ordered
/// by their first person's id.
pub fn same_address_groups(people: &[FiledPerson]) -> Vec<SameAddressGroup> {
    fn root(parent: &mut [usize], mut at: usize) -> usize {
        while parent[at] != at {
            parent[at] = parent[parent[at]];
            at = parent[at];
        }
        at
    }

    let mut holders: BTreeMap<&str, Vec<usize>> = BTreeMap::new();
    for (index, person) in people.iter().enumerate() {
        for address in &person.addresses {
            holders.entry(address.as_str()).or_default().push(index);
        }
    }
    let mut parent: Vec<usize> = (0..people.len()).collect();
    let mut shared: Vec<(&str, usize)> = Vec::new();
    for (address, held) in &holders {
        let Some((&first, rest)) = held.split_first() else {
            continue;
        };
        if rest
            .iter()
            .all(|&other| people[other].record_id == people[first].record_id)
        {
            continue;
        }
        shared.push((address, first));
        for &other in rest {
            let (a, b) = (root(&mut parent, first), root(&mut parent, other));
            parent[a] = b;
        }
    }

    let mut grouped: BTreeMap<usize, (Vec<String>, Vec<usize>)> = BTreeMap::new();
    for (address, holder) in &shared {
        let group = root(&mut parent, *holder);
        grouped
            .entry(group)
            .or_default()
            .0
            .push((*address).to_string());
    }
    for (address, _) in &shared {
        for &index in holders.get(address).into_iter().flatten() {
            let group = root(&mut parent, index);
            let members = &mut grouped.entry(group).or_default().1;
            if !members.contains(&index) {
                members.push(index);
            }
        }
    }

    let mut groups: Vec<SameAddressGroup> = grouped
        .into_values()
        .map(|(mut addresses, members)| {
            addresses.sort();
            addresses.dedup();
            let mut people: Vec<FiledPerson> = members
                .into_iter()
                .map(|index| people[index].clone())
                .collect();
            people.sort_by_key(|person| person.contact_id);
            SameAddressGroup { addresses, people }
        })
        .collect();
    groups.sort_by_key(|group| group.people.first().map(|person| person.contact_id));
    groups
}

/// Whom a group keeps: the person chosen, when the group holds them; else the
/// first person not archived under the earliest record in `records` (the
/// record that stays first), by id; else the group's first person.
pub fn group_keep(group: &SameAddressGroup, records: &[Uuid], chosen: &[Uuid]) -> Uuid {
    if let Some(person) = group
        .people
        .iter()
        .find(|person| chosen.contains(&person.contact_id))
    {
        return person.contact_id;
    }
    let place = |record: Uuid| {
        records
            .iter()
            .position(|candidate| *candidate == record)
            .unwrap_or(records.len())
    };
    group
        .people
        .iter()
        .min_by_key(|person| (person.archived, place(person.record_id), person.contact_id))
        .map_or(Uuid::nil(), |person| person.contact_id)
}

/// Why a group can't be merged as a people merge: one of its people is
/// archived, which a people merge refuses, or it holds more people than one
/// merge takes.
pub fn group_block(group: &SameAddressGroup) -> Option<PeopleGroupBlock> {
    let archived: Vec<Uuid> = group
        .people
        .iter()
        .filter(|person| person.archived)
        .map(|person| person.contact_id)
        .collect();
    if !archived.is_empty() {
        return Some(PeopleGroupBlock::ArchivedPeople {
            contact_ids: archived,
        });
    }
    let most = MAX_MERGE_SOURCES + 1;
    (group.people.len() > most).then(|| PeopleGroupBlock::TooManyPeople {
        people: u32::try_from(group.people.len()).unwrap_or(u32::MAX),
        max: u32::try_from(most).unwrap_or(u32::MAX),
    })
}

/// Whether a commit's people merges are the review's groups: one each,
/// merging exactly its people into one of them.
pub fn people_merges_match(groups: &[SameAddressGroup], choices: &[PeopleMergeChoice]) -> bool {
    if groups.len() != choices.len()
        || choices
            .iter()
            .any(|choice| choice.targets.record_type() != MergeRecordType::Contact)
    {
        return false;
    }
    let mut wanted: Vec<Vec<Uuid>> = groups.iter().map(SameAddressGroup::contact_ids).collect();
    let mut named: Vec<Vec<Uuid>> = choices
        .iter()
        .map(|choice| choice.targets.all_sorted())
        .collect();
    wanted.sort();
    named.sort();
    wanted == named
}

/// A contact as a contact merge finds it, for the company rule.
#[derive(Debug, Clone)]
pub struct MergingContact {
    /// Contact id.
    pub contact_id: Uuid,
    /// Contact name, when it has one.
    pub name: Option<String>,
    /// The company it is filed under, with its name.
    pub company: Option<(Uuid, String)>,
    /// That company's domains, lowercased.
    pub company_domains: Vec<String>,
    /// Every address it holds, lowercased.
    pub addresses: Vec<String>,
    /// Its LinkedIn profile, when it has one.
    pub linkedin_url: Option<String>,
    /// Its role, when it has one.
    pub role: Option<String>,
}

/// The LinkedIn profile the person who stays has after a merge.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct LinkedinPlan {
    /// The profile kept, if anyone had one.
    pub kept: Option<String>,
    /// The merged person it comes from, when the person who stays had none.
    pub moved_from: Option<Uuid>,
    /// The other profiles, for the review.
    pub conflict: Option<LinkedinConflict>,
}

/// The role the person who stays has after a merge.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct RolePlan {
    /// The role kept, if anyone had one.
    pub kept: Option<String>,
    /// The other roles, for the review.
    pub conflict: Option<RoleConflict>,
}

/// One of a person's own fields after a merge: the value kept, the merged
/// person it comes from when the person who stays had none, and the other
/// values with the person each came from.
struct PersonFieldPlan<'a> {
    kept: &'a str,
    moved_from: Option<Uuid>,
    dropped: Vec<(Uuid, &'a str)>,
}

/// [`plan_values`]' rule for a person's own field: the value of the person
/// who stays wins; without one, the first merged person (by id) who has one
/// gives it. Equal values collapse, and every other value is dropped and
/// shown in the review.
fn plan_person_field<'a>(
    survivor: &'a MergingContact,
    sources: &'a [MergingContact],
    field: impl Fn(&'a MergingContact) -> Option<&'a str>,
) -> Option<PersonFieldPlan<'a>> {
    let mut held: Vec<(Uuid, &str)> = sources
        .iter()
        .filter_map(|source| Some((source.contact_id, field(source)?)))
        .collect();
    held.sort_by_key(|(contact_id, _)| *contact_id);
    if let Some(own) = field(survivor) {
        held.insert(0, (survivor.contact_id, own));
    }
    let &(kept_by, kept) = held.first()?;

    Some(PersonFieldPlan {
        kept,
        moved_from: (kept_by != survivor.contact_id).then_some(kept_by),
        dropped: held[1..]
            .iter()
            .filter(|(_, value)| *value != kept)
            .copied()
            .collect(),
    })
}

/// [`plan_person_field`] for a person's LinkedIn profile.
pub fn plan_linkedin(survivor: &MergingContact, sources: &[MergingContact]) -> LinkedinPlan {
    let Some(plan) = plan_person_field(survivor, sources, |person| person.linkedin_url.as_deref())
    else {
        return LinkedinPlan::default();
    };

    let dropped: Vec<DroppedLinkedin> = plan
        .dropped
        .into_iter()
        .map(|(record_id, url)| DroppedLinkedin {
            record_id,
            url: url.to_owned(),
        })
        .collect();
    LinkedinPlan {
        kept: Some(plan.kept.to_owned()),
        moved_from: plan.moved_from,
        conflict: (!dropped.is_empty()).then(|| LinkedinConflict {
            kept: plan.kept.to_owned(),
            dropped,
        }),
    }
}

/// [`plan_person_field`] for a person's role.
pub fn plan_role(survivor: &MergingContact, sources: &[MergingContact]) -> RolePlan {
    let Some(plan) = plan_person_field(survivor, sources, |person| person.role.as_deref()) else {
        return RolePlan::default();
    };

    let dropped: Vec<DroppedRole> = plan
        .dropped
        .into_iter()
        .map(|(record_id, role)| DroppedRole {
            record_id,
            role: role.to_owned(),
        })
        .collect();
    RolePlan {
        kept: Some(plan.kept.to_owned()),
        conflict: (!dropped.is_empty()).then(|| RoleConflict {
            kept: plan.kept.to_owned(),
            dropped,
        }),
    }
}

/// The people merged away from another company than the one the contact that
/// stays is filed under: it keeps its company, so they leave theirs.
pub fn leaving_people(
    survivor: &MergingContact,
    sources: &[MergingContact],
) -> Vec<OtherCompanyPerson> {
    let survivor_company = survivor.company.as_ref().map(|(id, _)| *id);
    sources
        .iter()
        .filter_map(|source| {
            let (company_id, company_name) = source.company.as_ref()?;
            (Some(*company_id) != survivor_company).then(|| OtherCompanyPerson {
                contact_id: source.contact_id,
                name: source.name.clone(),
                company_id: *company_id,
                company_name: company_name.clone(),
                label: None,
            })
        })
        .collect()
}

/// Email sync files a work address under the company for its domain unless
/// someone holds it as a further address, or as their primary one under that
/// company, or a manual contact without a company holds it alone. So a
/// contact that stays under a company must not take, as its primary address,
/// a work address on another domain than its company's from someone leaving
/// another company: when it has no address of its own (it then takes its
/// oldest), anyone leaving with such an address blocks the merge; otherwise
/// anyone leaving who holds its primary address does, when sync finds them
/// by it now (as a further address, or as their primary one on their
/// company's domain). The merge marks the contact that stays manual, so one
/// without a company keeps any primary address it takes.
pub fn different_companies_block(
    survivor: &MergingContact,
    sources: &[MergingContact],
) -> Option<MergeBlock> {
    survivor.company.as_ref()?;
    let primary = survivor.addresses.first();
    let domain_of = |address: &str| {
        address
            .rsplit_once('@')
            .map(|(_, domain)| domain.to_owned())
    };
    let is_work = |address: &str| {
        domain_of(address).is_some_and(|domain| {
            !is_personal_email_domain(&domain)
                && !is_generic_email_domain(&domain)
                && !survivor.company_domains.contains(&domain)
        })
    };
    let found_by = |source: &MergingContact, index: usize, address: &str| {
        index > 0
            || domain_of(address).is_some_and(|domain| source.company_domains.contains(&domain))
    };
    let people: Vec<OtherCompanyPerson> = leaving_people(survivor, sources)
        .into_iter()
        .filter(|person| {
            sources
                .iter()
                .filter(|source| source.contact_id == person.contact_id)
                .any(|source| {
                    source.addresses.iter().enumerate().any(|(index, address)| {
                        is_work(address)
                            && primary.is_none_or(|own| {
                                own == address && found_by(source, index, address)
                            })
                    })
                })
        })
        .collect();
    (!people.is_empty()).then_some(MergeBlock::DifferentCompanies { people })
}

/// A record in a merge, with what can tell it from another of the same name,
/// best first: a person's primary address, then their company; a company's
/// primary domain.
#[derive(Debug, Clone, PartialEq)]
pub struct MergedName<'a> {
    /// The record.
    pub id: Uuid,
    /// Its name, as listings show it.
    pub name: &'a str,
    /// What tells it apart, best first.
    pub details: Vec<&'a str>,
}

/// How a merge's Activity entry names the records it merged in. The entry sits
/// on the record that stays and calls it "this", so a merged-in name that the
/// kept record or another merged-in record shares carries, in parentheses, the
/// first of its details that none of those namesakes has; when none is its
/// own, the name stays as it is.
pub fn merged_record_names(
    survivor: &MergedName<'_>,
    sources: &[MergedName<'_>],
) -> Vec<(Uuid, String)> {
    let records: Vec<&MergedName<'_>> = std::iter::once(survivor).chain(sources).collect();
    sources
        .iter()
        .map(|record| (record.id, told_apart(record, &records)))
        .collect()
}

/// How the review's line saying a merged-in person leaves `company` names
/// them, by the same rule as the records merged in, except that the company
/// never tells them apart: the line names it already.
pub fn leaving_person_name(
    person: &MergedName<'_>,
    company: &str,
    survivor: &MergedName<'_>,
    sources: &[MergedName<'_>],
) -> String {
    let records: Vec<&MergedName<'_>> = std::iter::once(survivor).chain(sources).collect();
    let without_company = MergedName {
        details: person
            .details
            .iter()
            .copied()
            .filter(|detail| *detail != company)
            .collect(),
        ..person.clone()
    };
    told_apart(&without_company, &records)
}

/// How a merge's review names the record that stays, by the same rule as the
/// records merged in: the merged-in records are its namesakes to tell it from.
pub fn kept_record_name(survivor: &MergedName<'_>, sources: &[MergedName<'_>]) -> String {
    let records: Vec<&MergedName<'_>> = std::iter::once(survivor).chain(sources).collect();
    told_apart(survivor, &records)
}

fn told_apart(record: &MergedName<'_>, records: &[&MergedName<'_>]) -> String {
    let same_name = |a: &str, b: &str| a.trim().to_lowercase() == b.trim().to_lowercase();
    let namesakes: Vec<&&MergedName<'_>> = records
        .iter()
        .filter(|other| other.id != record.id && same_name(other.name, record.name))
        .collect();
    let own = record.details.iter().find(|detail| {
        !namesakes.is_empty()
            && namesakes
                .iter()
                .all(|other| !other.details.contains(detail))
    });
    match own {
        Some(detail) => format!("{} ({detail})", record.name),
        None => record.name.to_owned(),
    }
}

/// The preview's revision: a digest of everything the review shows, plus facts
/// it doesn't show that would change what the commit writes (such as which
/// revision of each teammate's sharing rules is active).
pub fn revision(preview: &MergePreview, unshown: &[String]) -> String {
    let mut shown = preview.clone();
    shown.revision = String::new();
    let mut digest = Sha256::new();
    digest.update(serde_json::to_vec(&shown).unwrap_or_default());
    for fact in unshown {
        digest.update([0]);
        digest.update(fact.as_bytes());
    }
    format!("{:x}", digest.finalize())
}

/// The fingerprint of a commit request, stored with the merge so a reused
/// request key can be told from an exact retry. The people merges a company
/// merge names count too; a request without them fingerprints as it always
/// has.
pub fn request_fingerprint(
    targets: &MergeTargets,
    revision: &str,
    choice: SharingRulesChoice,
    people: &[PeopleMergeChoice],
) -> String {
    let sharing = |choice: SharingRulesChoice| match choice {
        SharingRulesChoice::Keep => "keep",
        SharingRulesChoice::Stop => "stop",
    };
    let mut digest = Sha256::new();
    digest.update(targets.record_type().as_str());
    digest.update(targets.survivor().as_bytes());
    for source in targets.sources() {
        digest.update(source.as_bytes());
    }
    digest.update(revision.as_bytes());
    digest.update(sharing(choice));
    let mut people: Vec<&PeopleMergeChoice> = people.iter().collect();
    people.sort_by_key(|merge| merge.targets.survivor());
    for merge in people {
        digest.update("people");
        digest.update(merge.targets.survivor().as_bytes());
        for source in merge.targets.sources() {
            digest.update(source.as_bytes());
        }
        digest.update(sharing(merge.sharing_rules));
    }
    format!("{:x}", digest.finalize())
}
