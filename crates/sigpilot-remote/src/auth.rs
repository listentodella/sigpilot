use serde::Serialize;
use sha2::{Digest, Sha256};
use std::time::{Duration, Instant};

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

#[derive(Clone, Serialize)]
pub struct Client {
    pub id: String,
    pub name: String,
}
struct Grant {
    token_digest: String,
    client: Client,
    expires: Instant,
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
    grant: Option<Grant>,
    attempts: (Instant, u32),
}

impl Authorization {
    pub fn new(code: Option<&str>) -> Self {
        Self {
            admission: code.map_or(Admission::Public, |code| Admission::Protected(digest(code))),
            grant: None,
            attempts: (Instant::now(), 0),
        }
    }
    pub fn is_public(&self) -> bool {
        matches!(self.admission, Admission::Public)
    }
    pub fn connect_public(&mut self) -> Result<(String, Client), LoginError> {
        if !self.is_public() {
            return Err(LoginError::Unavailable);
        }
        self.issue("Anonymous browser")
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
        self.prune();
        if self.grant.is_some() {
            return Err(LoginError::Occupied);
        }
        let token = secret();
        let client = Client {
            id: format!("remote-{}", uuid::Uuid::new_v4().simple()),
            name: name.chars().take(80).collect(),
        };
        self.grant = Some(Grant {
            token_digest: digest(&token),
            client: client.clone(),
            expires: Instant::now() + Duration::from_secs(8 * 3600),
        });
        Ok((token, client))
    }
    fn prune(&mut self) {
        if self.grant.as_ref().is_some_and(|g| g.expires <= Instant::now()) {
            self.grant = None;
        }
    }
    pub fn client(&mut self, token: &str) -> Option<Client> {
        self.prune();
        self.grant.as_ref().filter(|g| g.token_digest == digest(token)).map(|g| g.client.clone())
    }
    pub fn clients(&mut self) -> Vec<Client> {
        self.prune();
        self.grant.iter().map(|g| g.client.clone()).collect()
    }
    pub fn revoke(&mut self, id: &str) {
        if self.contains(id) {
            self.grant = None;
        }
    }
    pub fn contains(&mut self, id: &str) -> bool {
        self.prune();
        self.grant.as_ref().is_some_and(|g| g.client.id == id)
    }
    pub fn clear(&mut self) {
        self.grant = None;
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
    fn an_expired_grant_frees_the_single_slot() {
        let mut auth = Authorization::new(Some("code"));
        let (token, _) = auth.login("code", "first").unwrap();
        assert!(matches!(auth.login("code", "second"), Err(LoginError::Occupied)));
        auth.grant.as_mut().unwrap().expires = Instant::now();
        let (_, next) = auth.login("code", "second").unwrap();
        assert_eq!(next.name, "second");
        assert!(auth.client(&token).is_none());
    }

    #[test]
    fn stopping_closes_public_admission_and_invalidates_the_session() {
        let mut auth = Authorization::new(None);
        let (token, _) = auth.connect_public().unwrap();
        auth.clear();
        assert!(!auth.is_public());
        assert!(auth.client(&token).is_none());
        assert!(matches!(auth.connect_public(), Err(LoginError::Unavailable)));
    }
}
