//! The entity every window reads the agents and agent servers of a hub from.

use std::collections::HashMap;
use std::sync::Arc;
use std::time::Duration;

use gpui::{Context, EventEmitter, Task};
use nocterm_ai::agents::AgentLaunch;
use nocterm_hub_agents_model::{
    HubAgent, HubAgentDirectory, HubAgentsError, HubChange, HubChanges, HubServer, HubServers,
    ServerId, ServerRemoval,
};
use nocterm_hubs_model::HubId;

use crate::access::{self, AgentAccessError, AgentTarget};
use crate::installed::Deps;

const FIRST_RETRY: Duration = Duration::from_secs(2);
const MAX_RETRY: Duration = Duration::from_secs(60);

/// What changed for the views.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum HubAgentsEvent {
    /// The agents or agent servers of the hub changed.
    Changed(HubId),
    /// The hub's chats changed: a history that lists them reads them again.
    ChatsChanged(HubId),
    /// An updated catalog is available on this device.
    ChatCatalogPublished(HubId),
}

#[derive(Default)]
enum Listing {
    /// A scheduled backoff is also idle, so an explicit request can replace it.
    #[default]
    Idle,
    Queued,
    Reading {
        again: bool,
        servers_changed: bool,
    },
}

/// The lists of one tracked hub.
#[derive(Default)]
struct Entry {
    agents: Vec<HubAgent>,
    servers: Vec<HubServer>,
    /// Why the last listing failed, while it does.
    problem: Option<HubAgentsError>,
    /// How long the next listing after a failed one waits; none while listings succeed.
    retry: Option<Duration>,
    listing: Listing,
    _listing: Option<Task<()>>,
    _follow: Option<Task<()>>,
}

/// The agents and agent servers of every tracked hub.
pub struct HubAgents {
    deps: Deps,
    hubs: HashMap<HubId, Entry>,
}

impl EventEmitter<HubAgentsEvent> for HubAgents {}

impl HubAgents {
    pub(crate) fn new(deps: Deps) -> Self {
        Self {
            deps,
            hubs: HashMap::new(),
        }
    }

    /// Starts keeping the lists of `hub`. Tracking twice is harmless.
    pub fn track(&mut self, hub: &HubId, cx: &mut Context<Self>) {
        if self.hubs.contains_key(hub) {
            return;
        }
        let follow = follow_changes(self.deps.changes.clone(), hub.clone(), cx);
        self.hubs.insert(
            hub.clone(),
            Entry {
                _follow: Some(follow),
                ..Entry::default()
            },
        );
        self.refresh(hub, cx);
    }

    /// Forgets `hub`: its lists are dropped and its chats are no longer followed.
    pub fn untrack(&mut self, hub: &HubId, cx: &mut Context<Self>) {
        if self.hubs.remove(hub).is_some() {
            cx.emit(HubAgentsEvent::Changed(hub.clone()));
            cx.notify();
        }
    }

    /// Lists the agents and agent servers of `hub` again.
    pub fn refresh(&mut self, hub: &HubId, cx: &mut Context<Self>) {
        let Some(entry) = self.hubs.get_mut(hub) else {
            return;
        };
        match &mut entry.listing {
            Listing::Queued => return,
            Listing::Reading { again, .. } => {
                *again = true;
                return;
            }
            Listing::Idle => entry.listing = Listing::Queued,
        }
        let hub_id = hub.clone();
        entry._listing = Some(cx.spawn(async move |this, cx| {
            let Ok(Some((agents, servers))) = this.update(cx, |this, _| {
                let entry = this.hubs.get_mut(&hub_id)?;
                entry.listing = Listing::Reading {
                    again: false,
                    servers_changed: false,
                };
                Some((
                    this.deps.directory.agents(&hub_id),
                    this.deps.servers.servers(&hub_id),
                ))
            }) else {
                return;
            };
            let (agents, servers) = futures::join!(agents, servers);
            this.update(cx, |this, cx| this.listed(&hub_id, agents, servers, cx))
                .ok();
        }));
    }

    fn listed(
        &mut self,
        hub: &HubId,
        agents: Result<Vec<HubAgent>, HubAgentsError>,
        servers: Result<Vec<HubServer>, HubAgentsError>,
        cx: &mut Context<Self>,
    ) {
        let Some(entry) = self.hubs.get_mut(hub) else {
            return;
        };
        let Listing::Reading {
            again,
            servers_changed,
        } = std::mem::take(&mut entry.listing)
        else {
            return;
        };
        let mut changed = entry.problem.is_some();
        let mut problem = None;
        match agents {
            Ok(agents) if agents == entry.agents => {}
            Ok(agents) => {
                entry.agents = agents;
                changed = true;
            }
            Err(error) => problem = Some(error),
        }
        if !servers_changed {
            match servers {
                Ok(servers) if servers == entry.servers => {}
                Ok(servers) => {
                    entry.servers = servers;
                    changed = true;
                }
                Err(error) => problem = problem.or(Some(error)),
            }
        }
        if let Some(error) = &problem {
            tracing::debug!(%error, hub = %hub, "the hub's agents could not be listed");
            // A hub that is still connecting answers soon: the lists are read again then.
            let delay = entry
                .retry
                .map_or(FIRST_RETRY, |delay| (delay * 2).min(MAX_RETRY));
            entry.retry = Some(delay);
            let hub_id = hub.clone();
            entry._listing = Some(cx.spawn(async move |this, cx| {
                cx.background_executor().timer(delay).await;
                this.update(cx, |this, cx| this.refresh(&hub_id, cx)).ok();
            }));
        } else {
            entry.retry = None;
            entry._listing = None;
        }
        let read_again = again && problem.is_none();
        changed |= problem.is_some();
        entry.problem = problem;
        if changed {
            cx.emit(HubAgentsEvent::Changed(hub.clone()));
            cx.notify();
        }
        if read_again {
            self.refresh(hub, cx);
        }
    }

    /// The agents of `hub`, as last listed.
    pub fn agents(&self, hub: &HubId) -> &[HubAgent] {
        self.hubs.get(hub).map_or(&[], |entry| &entry.agents)
    }

    /// The servers connected to the agents of `hub`, as last listed.
    pub fn servers(&self, hub: &HubId) -> &[HubServer] {
        self.hubs.get(hub).map_or(&[], |entry| &entry.servers)
    }

    /// Why the last listing of `hub` failed, while it does.
    pub fn problem(&self, hub: &HubId) -> Option<&HubAgentsError> {
        self.hubs.get(hub)?.problem.as_ref()
    }

    /// The record of `target` among the agent servers of `hub`, as last listed.
    pub fn server_of(&self, hub: &HubId, target: &AgentTarget) -> Option<&HubServer> {
        self.servers(hub)
            .iter()
            .find(|server| server.is(&target.host, target.port, &target.user))
    }

    /// Whether a session to the saved connection `connection` is open, so the agent key's line
    /// can be written through it now.
    pub fn session_open(&self, connection: &str) -> bool {
        self.deps.hosts.access(connection).is_ok()
    }

    /// Lets the agents of `hub` work on `target`: the agent key's line is written through the
    /// session the user opened and the server is recorded on the hub, then in the list.
    pub fn grant_access(
        &mut self,
        hub: &HubId,
        target: AgentTarget,
        cx: &mut Context<Self>,
    ) -> Task<Result<(), AgentAccessError>> {
        let work = cx.background_executor().spawn(access::grant(
            self.deps.servers.clone(),
            self.deps.hosts.clone(),
            hub.clone(),
            target,
        ));
        let hub = hub.clone();
        cx.spawn(async move |this, cx| {
            let server = work.await?;
            this.update(cx, |this, cx| this.recorded(&hub, Some(server), None, cx))
                .ok();
            Ok(())
        })
    }

    /// Stops the agents of `hub` working on `target`. `None` when the hub has no record of it.
    pub fn withdraw_access(
        &mut self,
        hub: &HubId,
        target: &AgentTarget,
        cx: &mut Context<Self>,
    ) -> Task<Result<Option<ServerRemoval>, AgentAccessError>> {
        let Some(server) = self.server_of(hub, target) else {
            return Task::ready(Ok(None));
        };
        let work = cx.background_executor().spawn(access::withdraw(
            self.deps.servers.clone(),
            self.deps.hosts.clone(),
            hub.clone(),
            target.connection.clone(),
            server.id.clone(),
        ));
        let (hub, id) = (hub.clone(), server.id.clone());
        cx.spawn(async move |this, cx| {
            let removal = work.await?;
            this.update(cx, |this, cx| this.recorded(&hub, None, Some(&id), cx))
                .ok();
            Ok(Some(removal))
        })
    }

    /// Applies what the hub answered to a change of its servers: `added` replaces a record of
    /// the same id, `removed` leaves the list.
    fn recorded(
        &mut self,
        hub: &HubId,
        added: Option<HubServer>,
        removed: Option<&ServerId>,
        cx: &mut Context<Self>,
    ) {
        let Some(entry) = self.hubs.get_mut(hub) else {
            return;
        };
        let gone = |server: &HubServer| {
            added.as_ref().is_some_and(|added| added.id == server.id) || removed == Some(&server.id)
        };
        entry.servers.retain(|server| !gone(server));
        entry.servers.extend(added);
        if let Listing::Reading {
            again,
            servers_changed,
        } = &mut entry.listing
        {
            *again = true;
            *servers_changed = true;
        }
        cx.emit(HubAgentsEvent::Changed(hub.clone()));
        cx.notify();
    }

    /// The agents of every tracked hub as agents a chat can start.
    pub fn launches(&self) -> Vec<AgentLaunch> {
        self.hubs
            .iter()
            .flat_map(|(hub, entry)| {
                entry.agents.iter().map(|agent| {
                    AgentLaunch::hub_agent(hub.clone(), agent.id.to_string(), agent.name.clone())
                })
            })
            .collect()
    }

    /// The agents port, for the forms that edit agents and providers.
    pub fn directory(&self) -> &Arc<dyn HubAgentDirectory> {
        &self.deps.directory
    }

    /// The servers port, for the agent key and the server rows.
    pub fn server_port(&self) -> &Arc<dyn HubServers> {
        &self.deps.servers
    }
}

/// Follows what changes on `hub`, re-subscribing with growing delays, until it is untracked:
/// changed chats are announced, changed agents or servers are listed again. Hints sent while
/// no subscription was open are lost, so after a re-subscription everything is read again.
fn follow_changes(
    changes: Arc<dyn HubChanges>,
    hub: HubId,
    cx: &mut Context<HubAgents>,
) -> Task<()> {
    cx.spawn(async move |this, cx| {
        let mut delay = FIRST_RETRY;
        let mut subscribed = false;
        loop {
            if let Ok(mut hints) = changes.watch(&hub).await {
                delay = FIRST_RETRY;
                if std::mem::replace(&mut subscribed, true) {
                    let alive = this.update(cx, |this, cx| {
                        this.refresh(&hub, cx);
                        cx.emit(HubAgentsEvent::ChatsChanged(hub.clone()));
                    });
                    if alive.is_err() {
                        return;
                    }
                }
                while let Ok(Some(change)) = hints.next().await {
                    let alive = this.update(cx, |this, cx| match change {
                        HubChange::Chats => cx.emit(HubAgentsEvent::ChatsChanged(hub.clone())),
                        HubChange::ChatCatalogPublished => {
                            cx.emit(HubAgentsEvent::ChatCatalogPublished(hub.clone()));
                        }
                        HubChange::Agents | HubChange::Servers => this.refresh(&hub, cx),
                    });
                    if alive.is_err() {
                        return;
                    }
                }
            }
            cx.background_executor().timer(delay).await;
            delay = (delay * 2).min(MAX_RETRY);
            if this
                .read_with(cx, |this, _| !this.hubs.contains_key(&hub))
                .unwrap_or(true)
            {
                return;
            }
        }
    })
}
