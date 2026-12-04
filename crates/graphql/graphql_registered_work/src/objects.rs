use std::convert::Infallible;
use std::marker::PhantomData;

use async_graphql::{ID, Object, Union};
use graphql_soup::{GraphqlSoupAgentSession, SoupEntityEdges};
use {
    agent_session_core::work_registration::WorkRegistration,
    agent_session_core::work_registration::WorkRegistrationId,
};

/// A removed registration of an agent session as an account's work. Never
/// returned. Remove after 2027-01-05.
pub struct GraphqlRegisteredWork<E: SoupEntityEdges>(Infallible, PhantomData<fn() -> E>);

impl<E: SoupEntityEdges> GraphqlRegisteredWork<E> {
    /// Any resolver's value: the type has no values, so none ever runs.
    fn never<T>(&self) -> T {
        match self.0 {}
    }
}

/// A removed registration of an agent session as an account's work. Never
/// returned. Remove after 2027-01-05.
#[Object(name = "GraphqlRegisteredWork")]
impl<E: SoupEntityEdges> GraphqlRegisteredWork<E> {
    /// The registration.
    async fn id(&self) -> ID {
        self.never()
    }

    /// The account whose work this is.
    async fn account_id(&self) -> ID {
        self.never()
    }

    /// When the account registered it, in RFC 3339.
    async fn registered_at(&self) -> String {
        self.never()
    }

    /// The session registered.
    async fn session(&self) -> GraphqlSoupAgentSession<E> {
        self.never()
    }
}

/// A removed registration to show. Never returned. Remove after 2027-01-05.
pub struct GraphqlRegisteredWorkUpsert<E: SoupEntityEdges>(Infallible, PhantomData<fn() -> E>);

impl<E: SoupEntityEdges> GraphqlRegisteredWorkUpsert<E> {
    /// Any resolver's value: the type has no values, so none ever runs.
    fn never<T>(&self) -> T {
        match self.0 {}
    }
}

/// A removed registration to show. Never returned. Remove after 2027-01-05.
#[Object(name = "GraphqlRegisteredWorkUpsert")]
impl<E: SoupEntityEdges> GraphqlRegisteredWorkUpsert<E> {
    /// The registration.
    async fn entry(&self) -> GraphqlRegisteredWork<E> {
        self.never()
    }
}

/// A removed registration to stop showing. Never returned. Remove after
/// 2027-01-05.
pub struct GraphqlRegisteredWorkRemove(Infallible);

impl GraphqlRegisteredWorkRemove {
    /// Any resolver's value: the type has no values, so none ever runs.
    fn never<T>(&self) -> T {
        match self.0 {}
    }
}

/// A removed registration to stop showing. Never returned. Remove after
/// 2027-01-05.
#[Object(name = "GraphqlRegisteredWorkRemove")]
impl GraphqlRegisteredWorkRemove {
    /// The registration to stop showing.
    async fn id(&self) -> ID {
        self.never()
    }
}

/// A removed request to refetch registered work. Never returned. Remove after
/// 2027-01-05.
pub struct GraphqlRegisteredWorkInvalidate(Infallible);

impl GraphqlRegisteredWorkInvalidate {
    /// Any resolver's value: the type has no values, so none ever runs.
    fn never<T>(&self) -> T {
        match self.0 {}
    }
}

/// A removed request to refetch registered work. Never returned. Remove after
/// 2027-01-05.
#[Object(name = "GraphqlRegisteredWorkInvalidate")]
impl GraphqlRegisteredWorkInvalidate {
    /// Always true.
    async fn refresh(&self) -> bool {
        self.never()
    }
}

/// One change to the registered work of the subscribed accounts. Never
/// returned. Remove after 2027-01-05.
#[derive(Union)]
#[graphql(name = "GraphqlRegisteredWorkPatch")]
pub enum GraphqlRegisteredWorkPatch<E: SoupEntityEdges> {
    /// A registration to show.
    Upsert(GraphqlRegisteredWorkUpsert<E>),
    /// A registration to stop showing.
    Remove(GraphqlRegisteredWorkRemove),
    /// The list must be refetched.
    Invalidate(GraphqlRegisteredWorkInvalidate),
}
