use serde::Serialize;
use sha2::{Digest, Sha256};
use std::{
    collections::HashSet,
    time::{Duration, Instant},
};

pub const MAX_CLIENTS: usize = 8;
pub const HEARTBEAT_TIMEOUT: Duration = Duration::from_secs(60);

pub fn secret() -> String {
    format!(
        "{}{}",
        uuid::Uuid::new_v4().simple(),
        uuid::Uuid::new_v4().simple()
    )
}
pub fn digest(value: &str) -> String {
    Sha256::digest(value.as_bytes())
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect()
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct Client {
    pub id: String,
    pub name: String,
    pub online: bool,
}

struct Grant {
    token_digest: String,
    id: String,
    name: String,
    expires: Instant,
    last_seen: Instant,
}

impl Grant {
    fn is_online(&self, now: Instant) -> bool {
        now.saturating_duration_since(self.last_seen) < HEARTBEAT_TIMEOUT
    }

    fn to_client(&self, now: Instant) -> Client {
        Client {
            id: self.id.clone(),
            name: self.name.clone(),
            online: self.is_online(now),
        }
    }
}

#[derive(Debug, PartialEq, Eq)]
pub enum LoginError {
    RateLimited,
    InvalidCode,
    Occupied,
    Unavailable,
}

enum Admission {
    Protected(String),
    Public,
    Closed,
}

pub struct Authorization {
    admission: Admission,
    grants: Vec<Grant>,
    attempts: (Instant, u32),
    next_public_seq: u32,
}

impl Authorization {
    pub fn new(code: Option<&str>) -> Self {
        Self {
            admission: code.map_or(Admission::Public, |code| Admission::Protected(digest(code))),
            grants: Vec::new(),
            attempts: (Instant::now(), 0),
            next_public_seq: 1,
        }
    }
    pub fn is_public(&self) -> bool {
        matches!(self.admission, Admission::Public)
    }
    pub fn connect_public(&mut self, preferred_name: Option<&str>) -> Result<(String, Client), LoginError> {
        if !self.is_public() {
            return Err(LoginError::Unavailable);
        }
        let cleaned = preferred_name
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(|s| s.chars().take(80).collect::<String>());
        let name = match cleaned {
            Some(n) => n,
            None => {
                let seq = self.next_public_seq;
                self.next_public_seq = self.next_public_seq.saturating_add(1);
                format!("Browser #{seq}")
            }
        };
        self.issue(&name)
    }
    pub fn login(&mut self, code: &str, name: &str) -> Result<(String, Client), LoginError> {
        let Admission::Protected(access_digest) = &self.admission else {
            return Err(LoginError::Unavailable);
        };
        if self.attempts.0.elapsed() >= Duration::from_secs(30) {
            self.attempts = (Instant::now(), 0);
        }
        if self.attempts.1 >= 10 {
            return Err(LoginError::RateLimited);
        }
        if digest(code) != *access_digest {
            self.attempts.1 += 1;
            return Err(LoginError::InvalidCode);
        }
        self.issue(name)
    }
    fn issue(&mut self, name: &str) -> Result<(String, Client), LoginError> {
        let now = Instant::now();
        self.prune_at(now);
        // If at capacity, try evicting the oldest offline grant before rejecting.
        if self.grants.len() >= MAX_CLIENTS {
            if let Some(stale_idx) = self.grants.iter().position(|g| !g.is_online(now)) {
                self.grants.remove(stale_idx);
            } else {
                return Err(LoginError::Occupied);
            }
        }
        let token = secret();
        let id = format!("remote-{}", uuid::Uuid::new_v4().simple());
        let name: String = name.trim().chars().take(80).collect();
        let name = if name.is_empty() {
            "Browser".to_string()
        } else {
            name
        };
        let grant = Grant {
            token_digest: digest(&token),
            id,
            name,
            expires: now + Duration::from_secs(8 * 3600),
            last_seen: now,
        };
        let client = grant.to_client(now);
        self.grants.push(grant);
        Ok((token, client))
    }
    fn prune_at(&mut self, now: Instant) {
        self.grants.retain(|g| g.expires > now);
    }
    pub fn prune(&mut self) {
        self.prune_at(Instant::now());
    }
    pub fn client(&mut self, token: &str) -> Option<Client> {
        let now = Instant::now();
        self.prune_at(now);
        let d = digest(token);
        let grant = self.grants.iter_mut().find(|g| g.token_digest == d)?;
        grant.last_seen = now;
        Some(grant.to_client(now))
    }
    pub fn touch(&mut self, id: &str) -> bool {
        let now = Instant::now();
        self.prune_at(now);
        if let Some(grant) = self.grants.iter_mut().find(|g| g.id == id) {
            grant.last_seen = now;
            true
        } else {
            false
        }
    }
    pub fn rename(&mut self, id: &str, name: &str) -> Option<Client> {
        let now = Instant::now();
        self.prune_at(now);
        let cleaned: String = name.trim().chars().take(80).collect();
        if cleaned.is_empty() {
            return None;
        }
        let grant = self.grants.iter_mut().find(|g| g.id == id)?;
        grant.name = cleaned;
        grant.last_seen = now;
        Some(grant.to_client(now))
    }
    pub fn client_by_id(&mut self, id: &str) -> Option<Client> {
        let now = Instant::now();
        self.prune_at(now);
        self.grants.iter().find(|g| g.id == id).map(|g| g.to_client(now))
    }
    pub fn clients(&mut self) -> Vec<Client> {
        let now = Instant::now();
        self.prune_at(now);
        self.grants.iter().map(|g| g.to_client(now)).collect()
    }
    pub fn online_client_ids(&mut self) -> HashSet<String> {
        let now = Instant::now();
        self.prune_at(now);
        self.grants
            .iter()
            .filter(|g| g.is_online(now))
            .map(|g| g.id.clone())
            .collect()
    }
    pub fn revoke(&mut self, id: &str) -> bool {
        let before = self.grants.len();
        self.grants.retain(|g| g.id != id);
        self.grants.len() != before
    }
    pub fn contains(&mut self, id: &str) -> bool {
        self.prune();
        self.grants.iter().any(|g| g.id == id)
    }
    pub fn clear(&mut self) {
        self.grants.clear();
        self.admission = Admission::Closed;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn stopping_invalidates_the_access_code_and_existing_tokens() {
        let mut auth = Authorization::new(Some("old-code"));
        let (token, _) = auth.login("old-code", "browser").unwrap();
        auth.clear();
        assert!(auth.client(&token).is_none());
        assert!(auth.login("old-code", "browser").is_err());
    }

    #[test]
    fn multiple_clients_are_admitted_up_to_capacity_and_evict_stale_grants() {
        let mut auth = Authorization::new(Some("code"));
        let mut tokens = Vec::new();
        for i in 0..MAX_CLIENTS {
            let (token, client) = auth.login("code", &format!("client-{i}")).unwrap();
            assert!(client.online);
            tokens.push((token, client.id));
        }
        assert_eq!(auth.clients().len(), MAX_CLIENTS);
        assert!(matches!(auth.login("code", "overflow"), Err(LoginError::Occupied)));

        // Marking the first client stale allows a new client to take its slot.
        auth.grants[0].last_seen = Instant::now() - HEARTBEAT_TIMEOUT - Duration::from_secs(1);
        let (_, replacement) = auth.login("code", "replacement").unwrap();
        assert_eq!(replacement.name, "replacement");
        assert!(auth.client(&tokens[0].0).is_none());
        assert!(auth.client(&tokens[1].0).is_some());
    }

    #[test]
    fn public_mode_auto_numbers_browsers_and_supports_renaming() {
        let mut auth = Authorization::new(None);
        let (_, c1) = auth.connect_public(None).unwrap();
        let (_, c2) = auth.connect_public(None).unwrap();
        assert_eq!(c1.name, "Browser #1");
        assert_eq!(c2.name, "Browser #2");
        let renamed = auth.rename(&c2.id, "Alice-Mac").unwrap();
        assert_eq!(renamed.name, "Alice-Mac");
        assert!(auth.revoke(&c1.id));
        assert!(!auth.contains(&c1.id));
        assert!(auth.contains(&c2.id));
    }

    #[test]
    fn stopping_closes_public_admission_and_invalidates_the_session() {
        let mut auth = Authorization::new(None);
        let (token, _) = auth.connect_public(None).unwrap();
        auth.clear();
        assert!(!auth.is_public());
        assert!(auth.client(&token).is_none());
        assert!(matches!(auth.connect_public(None), Err(LoginError::Unavailable)));
    }
}
