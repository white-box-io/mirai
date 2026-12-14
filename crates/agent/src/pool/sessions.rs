use super::*;

impl Pool {
    /// Open a session on this agent. Shared OpenCode accounts only see (and start on) their own models.
    pub async fn new_session(self: &Arc<Self>, agent_index: usize, cwd: &str) -> Result<(Arc<AcpConnection>, SessionInfo)> {
        self.new_session_as(agent_index, cwd, &crate::mcp_router::MiraiCaller::default()).await
    }

    /// `caller`: the hub thread the session is for; its Mirai links carry the thread id.
    pub async fn new_session_as(self: &Arc<Self>, agent_index: usize, cwd: &str, caller: &crate::mcp_router::MiraiCaller) -> Result<(Arc<AcpConnection>, SessionInfo)> {
        let is_warm = self.is_warm(agent_index);
        if is_warm && caller.parentless {
            if let Some(handed_over) = self.hand_over_spare(agent_index, cwd, caller).await {
                return Ok(handed_over);
            }
        }
        let created = self.create_session(agent_index, cwd, caller).await;
        if is_warm {
            self.prepare_spare(agent_index);
        }
        created
    }

    /// The agent's spare session for this folder, when there is one in a process that still runs.
    pub(super) async fn hand_over_spare(self: &Arc<Self>, agent_index: usize, cwd: &str, caller: &crate::mcp_router::MiraiCaller) -> Option<(Arc<AcpConnection>, SessionInfo)> {
        let started = Instant::now();
        let spare = self.spares.lock_recovering().take(agent_index, cwd, Instant::now())?;
        let connection = self.wake(agent_index).await.ok()?;
        if connection.pid != spare.pid {
            return None;
        }
        if let Some(thread_id) = &caller.thread_id {
            paths::scope::alias_thread(&spare.placeholder, thread_id);
        }
        crate::timing::log("spare_handed_over", started, caller.thread_id.as_deref().unwrap_or("-"), &self.agent(agent_index).spec.id);
        self.prepare_spare(agent_index);
        Some((connection, spare.info))
    }

    pub(super) async fn create_session(self: &Arc<Self>, agent_index: usize, cwd: &str, caller: &crate::mcp_router::MiraiCaller) -> Result<(Arc<AcpConnection>, SessionInfo)> {
        let _opening = OpeningSession::start(self.agent(agent_index));
        let connection = self.wake(agent_index).await?;
        let mut info = connection.new_session_as(cwd, caller).await?;
        self.routes.lock_recovering().insert(info.session_id.clone(), agent_index);
        if self.shared_group_of(agent_index).is_some() {
            let spec = &self.agent(agent_index).spec;
            let prefix = shared_opencode::model_prefix(spec);
            // Hide the other accounts' copies and the built-in opencode/ ones; keep own models
            // and providers from the global OpenCode config (e.g. kaggle/…).
            info.models.retain(|(id, _)| id.starts_with(&prefix) || !id.starts_with("opencode"));
            let own_model = info.current_model.as_ref().is_some_and(|model| model.starts_with(&prefix));
            if !own_model {
                let model = shared_opencode::default_model(spec);
                connection.set_model(&info.session_id, &model, info.model_config_id.as_deref()).await?;
                info.current_model = Some(model);
            }
        }
        Ok((connection, info))
    }

    /// A throwaway session for one plain-text question: no Mirai links, no library servers, no thread.
    pub async fn new_quiet_session(self: &Arc<Self>, agent_index: usize, cwd: &str) -> Result<(Arc<AcpConnection>, SessionInfo)> {
        let _opening = OpeningSession::start(self.agent(agent_index));
        let connection = self.wake(agent_index).await?;
        let info = connection.new_session_with_servers(cwd, serde_json::json!([]), &crate::mcp_router::MiraiCaller::default()).await?;
        self.routes.lock_recovering().insert(info.session_id.clone(), agent_index);
        Ok((connection, info))
    }

    /// Model, effort and mode lists for an agent whose `session/load` sent none: the spare's lists when there is
    /// one, else one quiet throwaway session (no spare is prepared for it, and its route is dropped at once).
    pub async fn borrow_session_lists(self: &Arc<Self>, agent_index: usize, cwd: &str) -> Option<SessionInfo> {
        if let Some(info) = self.spares.lock_recovering().peek_info(agent_index) {
            return Some(info);
        }
        let (_, info) = self.new_quiet_session(agent_index, cwd).await.ok()?;
        self.forget_session(&info.session_id);
        Some(info)
    }

    /// Reopens a stored session (`session/load`); its replayed history arrives as session updates.
    pub async fn load_session(self: &Arc<Self>, agent_index: usize, cwd: &str, session_id: &str, caller: &crate::mcp_router::MiraiCaller) -> Result<(Arc<AcpConnection>, SessionInfo)> {
        let _opening = OpeningSession::start(self.agent(agent_index));
        let connection = self.wake(agent_index).await?;
        // Routed before loading, so the replay reaches the right agent's events.
        self.routes.lock_recovering().insert(session_id.to_string(), agent_index);
        match connection.load_session(session_id, cwd, caller).await {
            Ok(info) => Ok((connection, info)),
            Err(load_error) => {
                self.forget_session(session_id);
                drop(_opening);
                let (connection, mut info) = self.create_session(agent_index, cwd, caller).await?;
                info.resume_fallback = Some(format!("could not resume the old session ({load_error}); started a new one"));
                Ok((connection, info))
            }
        }
    }
}
