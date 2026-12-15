//! Remote access widget state, management, and address classification.

use std::net::IpAddr;
use std::sync::Arc;

use lunar_app::auth::{Permission, Role, UserStore, allows};
use lunar_app::session::Session;
use lunar_remote::{ClientInfo, RemoteConfig, RemoteError, RemoteServer};

use crate::i18n::{self, Key, Lang};

/// Represents an accessible remote URL endpoint.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RemoteAddress {
    pub label: String,
    pub url: String,
}

/// Checks whether the given actor has administrative authority to toggle remote access.
pub fn can_toggle(actor: Option<&(String, Role)>) -> bool {
    actor
        .map(|(_, role)| allows(*role, Permission::AppAdmin))
        .unwrap_or(false)
}

/// Classifies IP addresses into Hotspot or Local Network addresses, filtering out loopbacks.
pub fn classify_addresses(ips: &[IpAddr], port: u16) -> Vec<RemoteAddress> {
    classify_addresses_for(ips, port, i18n::current_lang())
}

/// Classifies IP addresses with labels in an explicit language.
pub fn classify_addresses_for(ips: &[IpAddr], port: u16, lang: Lang) -> Vec<RemoteAddress> {
    let mut hotspot = Vec::new();
    let mut local = Vec::new();

    for &ip in ips {
        if ip.is_loopback() {
            continue;
        }
        match ip {
            IpAddr::V4(v4) => {
                let octets = v4.octets();
                let is_hotspot = octets[0] == 192 && octets[1] == 168 && octets[2] == 137;
                let addr = RemoteAddress {
                    label: if is_hotspot {
                        i18n::t_for(Key::RemoteHotspot, lang).to_string()
                    } else {
                        i18n::t_for(Key::RemoteLocalNetwork, lang).to_string()
                    },
                    url: format!("http://{v4}:{port}"),
                };
                if is_hotspot {
                    if !hotspot.iter().any(|a: &RemoteAddress| a.url == addr.url) {
                        hotspot.push(addr);
                    }
                } else if !local.iter().any(|a: &RemoteAddress| a.url == addr.url) {
                    local.push(addr);
                }
            }
            IpAddr::V6(_) => {
                // Non-loopback IPv4 only per specification
            }
        }
    }

    hotspot.extend(local);
    hotspot
}

/// Controls the lifecycle of the local network WebSocket remote access server.
pub struct RemoteAccess {
    server: Option<RemoteServer>,
    pending_start: Option<tokio::sync::oneshot::Receiver<Result<RemoteServer, RemoteError>>>,
    last_error: Option<String>,
    addresses: Vec<RemoteAddress>,
}

impl Default for RemoteAccess {
    fn default() -> Self {
        Self::new()
    }
}

impl RemoteAccess {
    /// Creates a new inactive remote access manager.
    pub fn new() -> Self {
        Self {
            server: None,
            pending_start: None,
            last_error: None,
            addresses: Vec::new(),
        }
    }

    /// Returns true if the remote server is actively running.
    pub fn is_running(&self) -> bool {
        self.server.is_some()
    }

    /// Returns true if a start operation is currently in flight.
    pub fn is_starting(&self) -> bool {
        self.pending_start.is_some()
    }

    /// Starts the remote access server. Requires administrator privileges and enables mandatory login.
    pub fn start(
        &mut self,
        session: &Arc<Session>,
        users: &Arc<std::sync::Mutex<UserStore>>,
    ) -> Result<(), String> {
        if !can_toggle(session.actor().as_ref()) {
            let err = i18n::t(Key::RemoteAdminRequired).to_string();
            self.last_error = Some(err.clone());
            return Err(err);
        }

        {
            let store_guard = users
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner);
            if let Err(err) = session.set_auth_required(true, &store_guard) {
                self.last_error = Some(err.clone());
                return Err(err);
            }
        }

        let Some(handle) = session.runtime_handle() else {
            let err = i18n::t(Key::RemoteNoRuntime).to_string();
            self.last_error = Some(err.clone());
            return Err(err);
        };

        let (tx, rx) = tokio::sync::oneshot::channel();
        self.pending_start = Some(rx);
        self.last_error = None;

        let session_clone = Arc::clone(session);
        let users_clone = Arc::clone(users);

        tracing::info!("Uzaktan erişim sunucusu başlatılıyor...");
        handle.spawn(async move {
            let res =
                RemoteServer::start(RemoteConfig::default(), session_clone, users_clone).await;
            let _ = tx.send(res);
        });

        Ok(())
    }

    /// Stops the remote server if authorized as AppAdmin.
    pub fn stop(&mut self, session: &Session) {
        if !can_toggle(session.actor().as_ref()) {
            self.last_error = Some(i18n::t(Key::RemoteAdminRequired).to_string());
            return;
        }

        self.pending_start = None;
        if let Some(server) = self.server.take() {
            tracing::info!("Uzaktan erişim sunucusu durduruluyor");
            if let Some(handle) = session.runtime_handle() {
                handle.spawn(async move {
                    server.stop().await;
                });
            }
        }
        self.addresses.clear();
    }

    /// Unconditionally stops the running server (for app exit or shutdown).
    pub fn stop_server(&mut self, session: &Session) {
        self.pending_start = None;
        if let Some(server) = self.server.take() {
            tracing::info!("Uzaktan erişim sunucusu durduruluyor");
            if let Some(handle) = session.runtime_handle() {
                handle.spawn(async move {
                    server.stop().await;
                });
            }
        }
        self.addresses.clear();
    }

    /// Collects and classifies non-loopback IPv4 addresses from local network adapters.
    fn collect_addresses(port: u16) -> Vec<RemoteAddress> {
        let mut ips = Vec::new();
        if let Ok(ifaces) = if_addrs::get_if_addrs() {
            for iface in ifaces {
                let ip = iface.addr.ip();
                if let IpAddr::V4(v4) = ip
                    && !v4.is_loopback()
                {
                    ips.push(IpAddr::V4(v4));
                }
            }
        }
        classify_addresses(&ips, port)
    }

    /// Polls pending asynchronous start actions and enforces login requirements every frame.
    pub fn poll(&mut self, session: &Session) {
        if let Some(mut rx) = self.pending_start.take() {
            match rx.try_recv() {
                Ok(Ok(server)) => {
                    if !session.auth_required() {
                        tracing::warn!(
                            "Sunucu başladı ancak kullanıcı girişi kapalı, hemen durduruluyor"
                        );
                        if let Some(handle) = session.runtime_handle() {
                            handle.spawn(async move {
                                server.stop().await;
                            });
                        }
                        self.last_error = Some(i18n::t(Key::RemoteStoppedAuthDisabled).to_string());
                    } else {
                        tracing::info!(
                            "Uzaktan erişim sunucusu başlatıldı: {}",
                            server.local_addr()
                        );
                        let port = server.local_addr().port();
                        self.addresses = Self::collect_addresses(port);
                        self.server = Some(server);
                        self.last_error = None;
                    }
                }
                Ok(Err(err)) => {
                    let msg = i18n::remote_start_failed(&err.to_string());
                    tracing::error!("{msg}");
                    self.last_error = Some(msg);
                }
                Err(tokio::sync::oneshot::error::TryRecvError::Empty) => {
                    self.pending_start = Some(rx);
                }
                Err(tokio::sync::oneshot::error::TryRecvError::Closed) => {
                    let msg = i18n::t(Key::RemoteServerTaskClosed).to_string();
                    tracing::error!("{msg}");
                    self.last_error = Some(msg);
                }
            }
        }

        if self.server.is_some() && !session.auth_required() {
            if let Some(server) = self.server.take() {
                tracing::info!("Kullanıcı girişi kapatıldığı için uzaktan erişim durduruluyor");
                if let Some(handle) = session.runtime_handle() {
                    handle.spawn(async move {
                        server.stop().await;
                    });
                }
            }
            self.addresses.clear();
            self.last_error = Some(i18n::t(Key::RemoteStoppedAuthDisabled).to_string());
        }
    }

    /// Returns the currently active connected client list.
    pub fn clients(&self) -> Vec<ClientInfo> {
        match &self.server {
            Some(s) => s.clients(),
            None => Vec::new(),
        }
    }

    /// Returns the cached reachable network addresses.
    pub fn addresses(&self) -> &[RemoteAddress] {
        &self.addresses
    }

    /// Returns the last error message, if any.
    pub fn last_error(&self) -> Option<&str> {
        self.last_error.as_deref()
    }
}

impl Drop for RemoteAccess {
    fn drop(&mut self) {
        let _ = self.server.take();
        self.pending_start = None;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_can_toggle() {
        assert!(!can_toggle(None));
        assert!(!can_toggle(Some(&("viewer".to_string(), Role::Viewer))));
        assert!(!can_toggle(Some(&(
            "moderator".to_string(),
            Role::Moderator
        ))));
        assert!(can_toggle(Some(&("admin".to_string(), Role::Admin))));
    }

    #[test]
    fn test_classify_addresses() {
        let ips = [
            IpAddr::from([127, 0, 0, 1]),
            IpAddr::from([192, 168, 1, 20]),
            IpAddr::from([192, 168, 137, 1]),
        ];
        let classified = classify_addresses_for(&ips, 8640, Lang::Tr);

        // Loopback is filtered out
        assert_eq!(classified.len(), 2);

        // 192.168.137.1 -> "Hotspot" first
        assert_eq!(classified[0].label, "Hotspot");
        assert_eq!(classified[0].url, "http://192.168.137.1:8640");

        // 192.168.1.20 -> "Yerel ağ"
        assert_eq!(classified[1].label, "Yerel ağ");
        assert_eq!(classified[1].url, "http://192.168.1.20:8640");
    }

    #[test]
    fn test_start_viewer_refused() {
        let nanos = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(0);
        let temp_dir = std::env::temp_dir().join(format!("lunar_remote_start_test_{nanos}"));
        let _ = std::fs::create_dir_all(&temp_dir);
        let store_path = temp_dir.join("users.json");

        let mut store = UserStore::load(store_path).unwrap();
        store
            .create_user("admin", Role::Admin, "admin_pass_123")
            .unwrap();
        store
            .create_user("viewer", Role::Viewer, "viewer_pass_123")
            .unwrap();

        let users = Arc::new(std::sync::Mutex::new(store));
        let session = Arc::new(Session::new(|| {}));

        // auth on
        {
            let store_guard = users.lock().unwrap();
            session.set_auth_required(true, &store_guard).unwrap();
        }

        // viewer logged in
        {
            let mut store_guard = users.lock().unwrap();
            session
                .login(&mut store_guard, "viewer", "viewer_pass_123")
                .unwrap();
        }

        assert_eq!(session.actor().map(|(_, r)| r), Some(Role::Viewer));

        let mut remote = RemoteAccess::new();
        let res = remote.start(&session, &users);

        assert!(res.is_err());
        let err = res.unwrap_err();
        assert!(
            err == "Bu işlem için Yönetici yetkisi gerekir"
                || err == i18n::t_for(Key::RemoteAdminRequired, Lang::En)
        );
        assert!(!remote.is_running());
        assert!(!remote.is_starting());

        let _ = std::fs::remove_dir_all(&temp_dir);
    }
}
