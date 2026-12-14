use super::*;

impl Pool {
    pub fn warm_count(&self) -> usize {
        self.spares.lock_recovering().count()
    }

    pub fn agent(&self, agent_index: usize) -> Arc<AgentSlot> {
        self.agents.read().unwrap_or_else(|poisoned| poisoned.into_inner())[agent_index].clone()
    }

    pub fn agent_count(&self) -> usize {
        self.agents.read().unwrap_or_else(|poisoned| poisoned.into_inner()).len()
    }

    pub fn all_agents(&self) -> Vec<Arc<AgentSlot>> {
        self.agents.read().unwrap_or_else(|poisoned| poisoned.into_inner()).clone()
    }

    pub fn index_of(&self, agent_id: &str) -> Option<usize> {
        self.agents.read().unwrap_or_else(|poisoned| poisoned.into_inner()).iter().position(|slot| slot.spec.id == agent_id)
    }

    /// Starts the idle manager. Agents themselves start on first use.
    pub fn run(self: &Arc<Self>) {
        let pool = self.clone();
        tokio::spawn(async move { pool.idle_manager().await });
    }

    /// New account while running (settings changed). Returns its index. It starts on first use.
    pub fn add_agent(self: &Arc<Self>, spec: AgentSpec) -> usize {
        let mut agents = self.agents.write().unwrap_or_else(|poisoned| poisoned.into_inner());
        agents.push(new_slot(spec));
        agents.len() - 1
    }
}
