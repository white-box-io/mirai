use super::*;

impl Hub {
    pub(crate) fn set_mirai_agent(&mut self, provider: &str, enabled: bool, model: Option<&str>) -> Value {
        if let Err(failure) = agent::settings::set_mirai_agent(provider, enabled, model) {
            return error(format!("{failure:#}"));
        }
        let agent_id = agent::settings::mirai_agent_id(provider);
        if enabled {
            self.start_mirai_agent_slot(&agent_id);
        } else if let Some(agent_index) = self.pool.index_of(&agent_id) {
            self.pool.set_hidden(agent_index, true);
            let pool = self.pool.clone();
            tokio::spawn(async move { pool.stop(agent_index).await });
        }
        json!({ "agent": agent_id, "enabled": enabled })
    }

    fn start_mirai_agent_slot(&mut self, agent_id: &str) {
        match self.pool.index_of(agent_id) {
            Some(agent_index) => self.pool.set_hidden(agent_index, false),
            None => {
                let Ok(specs) = agent::settings::load_agents() else { return };
                if let Some(spec) = specs.into_iter().find(|spec| spec.id == agent_id) {
                    self.pool.add_agent(spec);
                }
            }
        }
    }
}
