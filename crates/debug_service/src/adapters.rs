//! Adapter registry: maps a launch configuration type to how to start its adapter.
//!
//! The installer/finder of adapters passes the adapter's main JS path in; Mirai runs it with node.
//! php-debug speaks DAP over stdio; js-debug's dapDebugServer.js listens on a TCP port.

use std::path::Path;

use vscode_debug::dap::AdapterCommand;

/// How Mirai talks to an adapter.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AdapterTransport {
    Stdio,
    Tcp,
}

/// One supported launch configuration type and the adapter main file it needs.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct AdapterSpec {
    pub config_type: &'static str,
    pub adapter: &'static str,
    pub main_js: &'static str,
    pub transport: AdapterTransport,
}

const REGISTRY: &[AdapterSpec] = &[
    AdapterSpec { config_type: "php", adapter: "php-debug", main_js: "phpDebug.js", transport: AdapterTransport::Stdio },
    AdapterSpec { config_type: "node", adapter: "js-debug", main_js: "dapDebugServer.js", transport: AdapterTransport::Tcp },
    AdapterSpec { config_type: "pwa-node", adapter: "js-debug", main_js: "dapDebugServer.js", transport: AdapterTransport::Tcp },
];

pub fn registry() -> &'static [AdapterSpec] {
    REGISTRY
}

pub fn spec_for(config_type: &str) -> Option<&'static AdapterSpec> {
    REGISTRY.iter().find(|spec| spec.config_type == config_type)
}

pub fn is_registered(config_type: &str) -> bool {
    spec_for(config_type).is_some()
}

/// The adapter name whose main JS path a configuration type needs.
pub fn adapter_name(config_type: &str) -> Option<&'static str> {
    spec_for(config_type).map(|spec| spec.adapter)
}

/// The main JS file name a configuration type's adapter is expected to have.
pub fn main_js_file(config_type: &str) -> Option<&'static str> {
    spec_for(config_type).map(|spec| spec.main_js)
}

pub fn transport_for(config_type: &str) -> Option<AdapterTransport> {
    spec_for(config_type).map(|spec| spec.transport)
}

/// Starts the adapter's main JS with node, plus any extra arguments.
pub fn command_for_with_args(config_type: &str, main_js_path: &Path, extra_args: &[String]) -> Result<AdapterCommand, String> {
    build_command(config_type, main_js_path, extra_args, None)
}

pub fn command_for(config_type: &str, main_js_path: &Path) -> Result<AdapterCommand, String> {
    command_for_with_args(config_type, main_js_path, &[])
}

/// `node <main_js> <port> 127.0.0.1`, for a TCP server adapter such as js-debug.
pub fn command_for_tcp(config_type: &str, main_js_path: &Path, port: u16) -> Result<AdapterCommand, String> {
    build_command(config_type, main_js_path, &[], Some(port))
}

fn build_command(config_type: &str, main_js_path: &Path, extra_args: &[String], port: Option<u16>) -> Result<AdapterCommand, String> {
    let spec = spec_for(config_type).ok_or_else(|| format!("Unknown debug adapter type \"{config_type}\"."))?;
    let main = main_js_path.to_string_lossy().into_owned();
    if main.is_empty() {
        return Err(format!("No main JS path for the \"{}\" adapter ({}).", spec.adapter, spec.main_js));
    }
    let mut args = vec![main];
    if spec.transport == AdapterTransport::Tcp && let Some(port) = port {
        args.push(port.to_string());
        args.push("127.0.0.1".to_owned());
    }
    args.extend(extra_args.iter().cloned());
    Ok(AdapterCommand { program: "node".into(), args })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn registry_maps_types_to_node_commands() {
        for (kind, adapter, main, transport) in [
            ("php", "php-debug", "phpDebug.js", AdapterTransport::Stdio),
            ("node", "js-debug", "dapDebugServer.js", AdapterTransport::Tcp),
            ("pwa-node", "js-debug", "dapDebugServer.js", AdapterTransport::Tcp),
        ] {
            assert_eq!(adapter_name(kind), Some(adapter));
            assert_eq!(main_js_file(kind), Some(main));
            assert_eq!(transport_for(kind), Some(transport));
            let main_path = Path::new("/adapters").join(main);
            let command = command_for(kind, &main_path).unwrap();
            assert_eq!(command.program, "node");
            assert_eq!(command.args[0], main_path.to_string_lossy());
        }
        assert_eq!(command_for_with_args("php", Path::new("C:/a/phpDebug.js"), &["--log".into()]).unwrap().args, vec!["C:/a/phpDebug.js", "--log"]);
        assert_eq!(command_for_tcp("node", Path::new("/a/dapDebugServer.js"), 9229).unwrap().args, vec!["/a/dapDebugServer.js", "9229", "127.0.0.1"]);
        assert_eq!(command_for_tcp("pwa-node", Path::new("/a/dapDebugServer.js"), 5000).unwrap().args, vec!["/a/dapDebugServer.js", "5000", "127.0.0.1"]);
        assert!(command_for("unknown", Path::new("x.js")).is_err());
        assert!(command_for("node", Path::new("")).is_err());
    }
}
