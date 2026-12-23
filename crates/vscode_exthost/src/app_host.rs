//! The shared extension host of the Mirai process. The window starts it (when an installed extension has code); the
//! editor reaches the same host through `app_host().linked()` for documents and formatting. Extension tabs in the
//! right panel own an `AppHost` each, so one extension can be open several times.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, OnceLock};

use crate::docs::sync::DocumentSync;
use crate::features::formatting::Formatting;
use crate::features::language::LanguageFeatures;
use crate::features::registry::SharedRegistry;
use crate::main_thread::SharedState;
use crate::supervisor::{Config, HostHandle, State, StartedHook, Supervisor};

/// What other parts of Mirai hold of the running host. Cheap to clone.
#[derive(Clone)]
pub struct Linked {
    pub handle: HostHandle,
    pub docs: DocumentSync,
    pub formatting: Formatting,
    pub language: LanguageFeatures,
    pub registry: SharedRegistry,
    pub shared: SharedState,
    state: Arc<Mutex<State>>,
    /// Bumped each start, so holders can tell a new host from the one they knew.
    pub generation: u64,
}

impl Linked {
    pub fn state(&self) -> State {
        self.state.lock().unwrap().clone()
    }

    pub fn is_running(&self) -> bool {
        matches!(self.state(), State::Running { .. })
    }
}

struct Running {
    /// Owns the host's thread; dropping it stops the host.
    _supervisor: Supervisor,
    linked: Linked,
}

#[derive(Default)]
pub struct AppHost {
    running: Mutex<Option<Running>>,
    generation: Mutex<u64>,
}

/// The process-wide host.
pub fn app_host() -> &'static AppHost {
    static HOST: OnceLock<AppHost> = OnceLock::new();
    HOST.get_or_init(AppHost::default)
}

impl AppHost {
    /// The running host, if one was started.
    pub fn linked(&self) -> Option<Linked> {
        self.running.lock().unwrap().as_ref().map(|running| running.linked.clone())
    }

    /// Starts the host with `config`, stopping one that already runs (a new extension was installed).
    pub fn start(&self, config: Config) -> Linked {
        self.stop();
        let docs_cell: Arc<OnceLock<DocumentSync>> = Arc::new(OnceLock::new());
        let mut supervisor = Supervisor::default();
        supervisor.on_host_started(resend_after_restart(docs_cell.clone()));
        supervisor.start(config);
        let handle = supervisor.handle().expect("a started supervisor has a handle");
        let docs = DocumentSync::new(handle.clone());
        let _ = docs_cell.set(docs.clone());
        let generation = {
            let mut generation = self.generation.lock().unwrap();
            *generation += 1;
            *generation
        };
        let linked = Linked {
            formatting: Formatting::new(handle.clone(), docs.clone()),
            language: LanguageFeatures::new(handle.clone(), docs.clone()),
            handle,
            docs,
            registry: supervisor.registry(),
            shared: supervisor.shared(),
            state: supervisor.state_cell(),
            generation,
        };
        *self.running.lock().unwrap() = Some(Running { _supervisor: supervisor, linked: linked.clone() });
        linked
    }

    /// Stops the host; it waits up to 5 s for it to exit.
    pub fn stop(&self) {
        let running = self.running.lock().unwrap().take();
        drop(running);
    }
}

/// After a crash and restart the editor's documents go in again. The first start has nothing to resend.
fn resend_after_restart(docs: Arc<OnceLock<DocumentSync>>) -> StartedHook {
    let first_start = AtomicBool::new(true);
    Arc::new(move || {
        if first_start.swap(false, Ordering::SeqCst) {
            return;
        }
        if let Some(docs) = docs.get() {
            docs.resend_all();
        }
    })
}
