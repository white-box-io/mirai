//! Requests whose arguments are already JSON bytes, and replies taken by request number instead of waited for.

use crate::rpc::{self, Message};
use crate::session::{CallResult, Session};
use crate::proxy_id;

impl Session {
    /// Sends `args_json` (`[a,b,c]`) as the arguments of `proxy.method`; answers the request number.
    pub fn send_raw(&mut self, proxy: &str, method: &str, args_json: &[u8], cancellable: bool) -> u32 {
        if self.trace {
            eprintln!("main> {proxy}.{method} ({} bytes)", args_json.len());
        }
        self.next_req += 1;
        let req = self.next_req;
        self.host.send(rpc::encode_json_request(req, proxy_id(proxy), method, args_json, cancellable));
        req
    }

    /// Like `send_raw`, and the reply is dropped when it arrives.
    pub fn notify_raw(&mut self, proxy: &str, method: &str, args_json: &[u8]) {
        let req = self.send_raw(proxy, method, args_json, false);
        self.unawaited.insert(req);
    }

    pub fn take_result(&mut self, req: u32) -> Option<CallResult> {
        self.results.remove(&req)
    }

    /// Tells the host to cancel `req` and drops its reply.
    pub fn cancel_request(&mut self, req: u32) {
        self.host.send(rpc::encode(&Message::Cancel { req }));
        if self.results.remove(&req).is_none() {
            self.unawaited.insert(req);
        }
    }
}
