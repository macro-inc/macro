//! In-memory stand-ins for the service's ports. The store keeps the same
//! promises the Postgres one does: a change is all or nothing, a packet can
//! only take documents that are its owner's and free, and a claimed message
//! is put off until its next try.

use std::collections::{BTreeMap, HashMap, HashSet};
use std::sync::{Arc, Mutex, MutexGuard};

use async_trait::async_trait;
use bytes::Bytes;
use chrono::{DateTime, Duration, Utc};
use rootcause::Report;
use uuid::Uuid;

use crate::domain::models::{ContractDatabase, DocumentId, Packet, PacketId};
use crate::domain::ports::{
    Accounts, Allow, Change, Clock, ContractsError, Decide, DecideMerge, Delivery, DocumentFiles,
    MailMessage, Mailer, PacketStore, QueuedMail, Reach, Sender, StoredDocument, StoredToken,
};
use crate::domain::service::ContractsService;

/// A message waiting in the fake outbox.
#[derive(Debug, Clone)]
pub(crate) struct Queued {
    pub(crate) id: Uuid,
    pub(crate) packet: PacketId,
    pub(crate) message: MailMessage,
    pub(crate) attempts: u16,
    pub(crate) next_attempt_at: DateTime<Utc>,
}

/// Everything the fakes hold, shared so a test can look inside.
#[derive(Debug, Default)]
pub(crate) struct World {
    pub(crate) now: Option<DateTime<Utc>>,
    pub(crate) packets: BTreeMap<PacketId, (String, Packet, Option<DateTime<Utc>>)>,
    pub(crate) changed_at: HashMap<PacketId, DateTime<Utc>>,
    pub(crate) databases: Vec<(String, ContractDatabase)>,
    pub(crate) documents: HashMap<DocumentId, (String, StoredDocument, DateTime<Utc>)>,
    pub(crate) tokens: HashMap<[u8; 32], StoredToken>,
    pub(crate) outbox: Vec<Queued>,
    pub(crate) files: HashMap<String, Bytes>,
    pub(crate) sent: Vec<MailMessage>,
    pub(crate) suppressed: HashSet<String>,
    pub(crate) mail_fails: bool,
    pub(crate) disabled: HashSet<String>,
    pub(crate) mail_allowance: Option<u32>,
}

/// A handle on the shared world.
#[derive(Debug, Clone, Default)]
pub(crate) struct Shared(Arc<Mutex<World>>);

impl Shared {
    pub(crate) fn at(now: DateTime<Utc>) -> Self {
        let shared = Self::default();
        shared.world().now = Some(now);
        shared
    }

    pub(crate) fn world(&self) -> MutexGuard<'_, World> {
        self.0
            .lock()
            .expect("no test panics while holding the world")
    }

    pub(crate) fn now(&self) -> DateTime<Utc> {
        self.world().now.expect("the test set the time")
    }

    pub(crate) fn advance(&self, by: Duration) {
        let mut world = self.world();
        let now = world.now.expect("the test set the time");
        world.now = Some(now + by);
    }

    /// A service over fakes that all share this world.
    pub(crate) fn service(&self) -> ContractsService {
        ContractsService::new(
            Arc::new(self.clone()),
            Arc::new(self.clone()),
            Arc::new(self.clone()),
            Arc::new(self.clone()),
            Arc::new(self.clone()),
        )
    }

    /// The link secrets mailed to this address, oldest first.
    pub(crate) fn links_sent_to(&self, email: &str) -> Vec<String> {
        self.world()
            .sent
            .iter()
            .filter(|message| message.to_email == email)
            .filter_map(|message| message.link.as_ref())
            .map(|secret| secret.expose().to_owned())
            .collect()
    }
}

fn reaches(reach: &Reach, owner: &str) -> bool {
    match reach {
        Reach::Owner(user) => user == owner,
        Reach::Any => true,
    }
}

/// Apply what a change owes, or refuse the whole change.
fn store_owed(
    world: &mut World,
    change: &Change,
    released: &[PacketId],
) -> Result<(), ContractsError> {
    let packet = &change.packet;
    let held: HashSet<DocumentId> = packet
        .documents
        .iter()
        .map(|document| document.id)
        .collect();

    for id in &held {
        let Some((owner, document, _)) = world.documents.get(id) else {
            return Err(ContractsError::NotFound);
        };
        let free = match document.packet {
            None => true,
            Some(holder) => holder == packet.id || released.contains(&holder),
        };
        if *owner != packet.owner.id || !free {
            return Err(ContractsError::NotFound);
        }
    }
    for (_, document, _) in world.documents.values_mut() {
        if held.contains(&document.id) {
            document.packet = Some(packet.id);
        } else if document.packet == Some(packet.id) {
            document.packet = None;
        }
    }

    for token in &change.tokens {
        world.tokens.insert(
            token.hash,
            StoredToken {
                packet: packet.id,
                recipient: token.recipient,
                grant: token.grant,
            },
        );
    }
    let now = world.now.expect("the test set the time");
    world.changed_at.insert(packet.id, now);
    for message in &change.mail {
        world.outbox.push(Queued {
            id: Uuid::now_v7(),
            packet: packet.id,
            message: message.clone(),
            attempts: 0,
            next_attempt_at: now,
        });
    }
    Ok(())
}

fn remove_packet(world: &mut World, id: PacketId) {
    world.packets.remove(&id);
    world.changed_at.remove(&id);
    world.tokens.retain(|_, token| token.packet != id);
    world.outbox.retain(|queued| queued.packet != id);
    for (_, document, _) in world.documents.values_mut() {
        if document.packet == Some(id) {
            document.packet = None;
        }
    }
}

#[async_trait]
impl PacketStore for Shared {
    async fn databases(&self, user: &str) -> Result<Vec<ContractDatabase>, Report> {
        let world = self.world();
        Ok(world
            .databases
            .iter()
            .filter(|(owner, _)| owner == user)
            .map(|(_, database)| database.clone())
            .collect())
    }

    async fn seed_databases(
        &self,
        user: &str,
        starters: &[ContractDatabase],
    ) -> Result<Vec<ContractDatabase>, Report> {
        {
            let mut world = self.world();
            if !world.databases.iter().any(|(owner, _)| owner == user) {
                for starter in starters {
                    world.databases.push((user.to_owned(), starter.clone()));
                }
            }
        }
        self.databases(user).await
    }

    async fn add_database(
        &self,
        user: &str,
        database: &ContractDatabase,
        limit: u32,
    ) -> Result<bool, Report> {
        let mut world = self.world();
        let count = world
            .databases
            .iter()
            .filter(|(owner, _)| owner == user)
            .count();
        if count >= limit as usize {
            return Ok(false);
        }
        world.databases.push((user.to_owned(), database.clone()));
        Ok(true)
    }

    async fn packets(
        &self,
        user: &str,
        before: Option<PacketId>,
        limit: u32,
    ) -> Result<Vec<Packet>, Report> {
        let world = self.world();
        Ok(world
            .packets
            .iter()
            .rev()
            .filter(|(id, (owner, _, _))| {
                owner == user && before.is_none_or(|cursor| **id < cursor)
            })
            .take(limit as usize)
            .map(|(_, (_, packet, _))| packet.clone())
            .collect())
    }

    async fn changed_packets(
        &self,
        user: &str,
        since: DateTime<Utc>,
        limit: u32,
    ) -> Result<Vec<(Packet, DateTime<Utc>)>, Report> {
        let world = self.world();
        let mut changed: Vec<(Packet, DateTime<Utc>)> = world
            .packets
            .iter()
            .filter(|(_, (owner, _, _))| owner == user)
            .filter_map(|(id, (_, packet, _))| {
                let at = *world.changed_at.get(id)?;
                (at > since).then(|| (packet.clone(), at))
            })
            .collect();
        changed.sort_by_key(|(_, at)| *at);
        changed.truncate(limit as usize);
        Ok(changed)
    }

    async fn packet(&self, reach: &Reach, id: PacketId) -> Result<Option<Packet>, Report> {
        let world = self.world();
        Ok(world
            .packets
            .get(&id)
            .filter(|(owner, _, _)| reaches(reach, owner))
            .map(|(_, packet, _)| packet.clone()))
    }

    async fn create(&self, user: &str, change: Change) -> Result<Packet, ContractsError> {
        let mut world = self.world();
        store_owed(&mut world, &change, &[])?;
        world.packets.insert(
            change.packet.id,
            (user.to_owned(), change.packet.clone(), change.due_at),
        );
        Ok(change.packet)
    }

    async fn change(
        &self,
        reach: Reach,
        id: PacketId,
        decide: Decide,
    ) -> Result<Packet, ContractsError> {
        let mut world = self.world();
        let (owner, current) = world
            .packets
            .get(&id)
            .filter(|(owner, _, _)| reaches(&reach, owner))
            .map(|(owner, packet, _)| (owner.clone(), packet.clone()))
            .ok_or(ContractsError::NotFound)?;

        let change = decide(&current)?;
        store_owed(&mut world, &change, &[])?;
        world
            .packets
            .insert(id, (owner, change.packet.clone(), change.due_at));
        Ok(change.packet)
    }

    async fn merge(
        &self,
        user: &str,
        target: PacketId,
        source: PacketId,
        decide: DecideMerge,
    ) -> Result<Packet, ContractsError> {
        let mut world = self.world();
        let owned = |world: &World, id: PacketId| {
            world
                .packets
                .get(&id)
                .filter(|(owner, _, _)| owner == user)
                .map(|(_, packet, _)| packet.clone())
                .ok_or(ContractsError::NotFound)
        };
        let into = owned(&world, target)?;
        let from = owned(&world, source)?;

        let change = decide(&into, &from)?;
        store_owed(&mut world, &change, &[source])?;
        world.packets.insert(
            target,
            (user.to_owned(), change.packet.clone(), change.due_at),
        );
        remove_packet(&mut world, source);
        Ok(change.packet)
    }

    async fn delete(&self, user: &str, id: PacketId, allow: Allow) -> Result<(), ContractsError> {
        let mut world = self.world();
        let current = world
            .packets
            .get(&id)
            .filter(|(owner, _, _)| owner == user)
            .map(|(_, packet, _)| packet.clone())
            .ok_or(ContractsError::NotFound)?;
        allow(&current)?;
        remove_packet(&mut world, id);
        Ok(())
    }

    async fn token(&self, hash: [u8; 32]) -> Result<Option<StoredToken>, Report> {
        Ok(self.world().tokens.get(&hash).copied())
    }

    async fn add_document(&self, user: &str, document: &StoredDocument) -> Result<(), Report> {
        let mut world = self.world();
        let now = world.now.expect("the test set the time");
        world
            .documents
            .insert(document.id, (user.to_owned(), document.clone(), now));
        Ok(())
    }

    async fn documents(
        &self,
        user: &str,
        ids: &[DocumentId],
    ) -> Result<Vec<StoredDocument>, Report> {
        let world = self.world();
        Ok(ids
            .iter()
            .filter_map(|id| world.documents.get(id))
            .filter(|(owner, _, _)| owner == user)
            .map(|(_, document, _)| document.clone())
            .collect())
    }

    async fn packet_document(
        &self,
        packet: PacketId,
        id: DocumentId,
    ) -> Result<Option<StoredDocument>, Report> {
        let world = self.world();
        Ok(world
            .documents
            .get(&id)
            .map(|(_, document, _)| document.clone())
            .filter(|document| document.packet == Some(packet)))
    }

    async fn forget_document(&self, user: &str, id: DocumentId) -> Result<Option<String>, Report> {
        let mut world = self.world();
        let free = world
            .documents
            .get(&id)
            .is_some_and(|(owner, document, _)| owner == user && document.packet.is_none());
        if !free {
            return Ok(None);
        }
        Ok(world
            .documents
            .remove(&id)
            .map(|(_, document, _)| document.file_id))
    }

    async fn forget_unattached(
        &self,
        before: DateTime<Utc>,
        limit: u32,
    ) -> Result<Vec<String>, Report> {
        let mut world = self.world();
        let stale: Vec<DocumentId> = world
            .documents
            .iter()
            .filter(|(_, (_, document, created))| document.packet.is_none() && *created < before)
            .map(|(id, _)| *id)
            .take(limit as usize)
            .collect();
        Ok(stale
            .into_iter()
            .filter_map(|id| world.documents.remove(&id))
            .map(|(_, document, _)| document.file_id)
            .collect())
    }

    async fn due_packets(&self, now: DateTime<Utc>, limit: u32) -> Result<Vec<PacketId>, Report> {
        let world = self.world();
        Ok(world
            .packets
            .iter()
            .filter(|(_, (_, _, due_at))| due_at.is_some_and(|due| due <= now))
            .map(|(id, _)| *id)
            .take(limit as usize)
            .collect())
    }

    async fn put_off(&self, id: PacketId, until: DateTime<Utc>) -> Result<(), Report> {
        let mut world = self.world();
        if let Some((_, _, due_at)) = world.packets.get_mut(&id)
            && due_at.is_some_and(|due| due < until)
        {
            *due_at = Some(until);
        }
        Ok(())
    }

    async fn claim_mail(&self, limit: u32) -> Result<Vec<QueuedMail>, Report> {
        let mut world = self.world();
        let now = world.now.expect("the test set the time");
        let mut claimed = Vec::new();
        for queued in world
            .outbox
            .iter_mut()
            .filter(|queued| queued.next_attempt_at <= now)
            .take(limit as usize)
        {
            let wait = 2_i64.pow(u32::from(queued.attempts)).min(360);
            queued.attempts += 1;
            queued.next_attempt_at = now + Duration::minutes(wait);
            claimed.push(QueuedMail {
                id: queued.id,
                packet: queued.packet,
                message: queued.message.clone(),
                attempts: queued.attempts,
            });
        }
        Ok(claimed)
    }

    async fn finish_mail(&self, id: Uuid) -> Result<(), Report> {
        self.world().outbox.retain(|queued| queued.id != id);
        Ok(())
    }
}

#[async_trait]
impl DocumentFiles for Shared {
    async fn put(&self, _owner: &str, _name: &str, bytes: Bytes) -> Result<String, Report> {
        let file_id = Uuid::now_v7().to_string();
        self.world().files.insert(file_id.clone(), bytes);
        Ok(file_id)
    }

    async fn read(&self, file_id: &str) -> Result<Bytes, Report> {
        self.world()
            .files
            .get(file_id)
            .cloned()
            .ok_or_else(|| rootcause::report!("no such file").into_dynamic())
    }

    async fn delete(&self, file_id: &str) -> Result<(), Report> {
        self.world().files.remove(file_id);
        Ok(())
    }
}

#[async_trait]
impl Mailer for Shared {
    async fn deliver(&self, message: &MailMessage) -> Result<Delivery, Report> {
        let mut world = self.world();
        if world.mail_fails {
            return Err(rootcause::report!("the mail service is down").into_dynamic());
        }
        if world.suppressed.contains(&message.to_email) {
            return Ok(Delivery::Suppressed);
        }
        world.sent.push(message.clone());
        Ok(Delivery::Sent)
    }
}

#[async_trait]
impl Accounts for Shared {
    async fn enabled(&self, user: &str) -> bool {
        !self.world().disabled.contains(user)
    }

    async fn sender(&self, user: &str) -> Result<Sender, Report> {
        Ok(Sender {
            name: "Avery Lee".to_owned(),
            email: user.trim_start_matches("macro|").to_owned(),
        })
    }

    async fn allow_mail(&self, _user: &str, messages: u32) -> Result<bool, Report> {
        let mut world = self.world();
        match world.mail_allowance {
            None => Ok(true),
            Some(left) if left >= messages => {
                world.mail_allowance = Some(left - messages);
                Ok(true)
            }
            Some(_) => Ok(false),
        }
    }
}

impl Clock for Shared {
    fn now(&self) -> DateTime<Utc> {
        Shared::now(self)
    }
}
