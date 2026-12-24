//! The ChatGPT sign-in as kept on disk: one JSON file readable only by the
//! user, written atomically, as OpenAI's guide for local apps describes.

use std::fs::{DirBuilder, OpenOptions};
use std::io::Write;
use std::os::unix::fs::{DirBuilderExt, OpenOptionsExt};
use std::path::PathBuf;

use beerminal_core::ports::AiError;
use serde_json::{json, Value};

/// Permission to use the user's ChatGPT plan for requests.
pub(crate) const PLAN_SCOPE: &str = "chatgpt.tokens.use.direct";

/// What is remembered about this computer's registration and sign-in.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct Record {
    /// Identifies this computer to OpenAI without identifying the user.
    pub host_id: String,
    /// The client OpenAI registered for Beerminal on this computer.
    pub client_id: Option<String>,
    pub subject: Option<String>,
    pub email: Option<String>,
    /// The validated ID token of the last sign-in.
    pub id_token: Option<String>,
    pub access_token: Option<String>,
    pub refresh_token: Option<String>,
    /// When the access token expires, in seconds since 1970.
    pub expires_at: u64,
    /// The scopes granted, separated by spaces.
    pub scopes: String,
}

impl Record {
    pub(crate) fn signed_in(&self) -> bool {
        self.refresh_token.is_some() || self.access_token.is_some()
    }

    pub(crate) fn may_use_plan(&self) -> bool {
        self.scopes.split_whitespace().any(|scope| scope == PLAN_SCOPE)
    }

    /// Forgets the tokens, keeping who signed in so the next sign-in can
    /// suggest the same account.
    pub(crate) fn clear_tokens(&mut self) {
        self.access_token = None;
        self.refresh_token = None;
        self.expires_at = 0;
        self.scopes.clear();
    }

    /// Forgets everything except this computer's identifier.
    pub(crate) fn forget_account(&mut self) {
        *self = Self { host_id: std::mem::take(&mut self.host_id), ..Self::default() };
    }

    fn to_json(&self) -> Value {
        json!({
            "ext_agent_host_id": self.host_id,
            "issuer": "https://auth.openai.com",
            "client_id": self.client_id,
            "subject": self.subject,
            "email": self.email,
            "id_token": self.id_token,
            "access_token": self.access_token,
            "refresh_token": self.refresh_token,
            "expires_at": self.expires_at,
            "scopes": self.scopes,
        })
    }

    fn from_json(value: &Value) -> Option<Self> {
        let text = |name: &str| value[name].as_str().map(str::to_owned);
        Some(Self {
            host_id: text("ext_agent_host_id")?,
            client_id: text("client_id"),
            subject: text("subject"),
            email: text("email"),
            id_token: text("id_token"),
            access_token: text("access_token"),
            refresh_token: text("refresh_token"),
            expires_at: value["expires_at"].as_u64().unwrap_or(0),
            scopes: text("scopes").unwrap_or_default(),
        })
    }
}

/// The file the record lives in.
#[derive(Debug, Clone)]
pub(crate) struct CredentialFile {
    path: Option<PathBuf>,
}

impl CredentialFile {
    /// `None` when there is no home directory: nothing can be kept.
    pub(crate) fn new(path: Option<PathBuf>) -> Self {
        Self { path }
    }

    /// The saved record, if any.
    pub(crate) fn load(&self) -> Option<Record> {
        let text = std::fs::read_to_string(self.path.as_ref()?).ok()?;
        Record::from_json(&serde_json::from_str(&text).ok()?)
    }

    pub(crate) fn save(&self, record: &Record) -> Result<(), AiError> {
        let path = self.path.as_ref().ok_or_else(|| {
            AiError::NotConfigured("no hay carpeta de usuario donde guardar la sesión".to_owned())
        })?;
        let fail = |error: std::io::Error| {
            AiError::NotConfigured(format!("no se pudo guardar la sesión: {error}"))
        };
        if let Some(parent) = path.parent() {
            DirBuilder::new().recursive(true).mode(0o700).create(parent).map_err(fail)?;
        }
        let temporary = path.with_extension("json.tmp");
        // One left by an interrupted save. Created new and private: never
        // written through a link, nor with the permissions of an old file.
        let _ = std::fs::remove_file(&temporary);
        let mut file = OpenOptions::new()
            .write(true)
            .create_new(true)
            .mode(0o600)
            .open(&temporary)
            .map_err(fail)?;
        file.write_all(record.to_json().to_string().as_bytes()).map_err(fail)?;
        file.sync_all().map_err(fail)?;
        std::fs::rename(&temporary, path).map_err(fail)
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]

    use std::os::unix::fs::PermissionsExt;

    use super::*;

    #[test]
    fn a_record_survives_the_file_and_only_its_owner_can_read_it() {
        let dir = std::env::temp_dir().join(format!("beerminal-chatgpt-{}", std::process::id()));
        let file = CredentialFile::new(Some(dir.join("chatgpt.json")));
        assert_eq!(file.load(), None);
        let record = Record {
            host_id: "urn:uuid:1".to_owned(),
            client_id: Some("oaiapp_1".to_owned()),
            refresh_token: Some("r".to_owned()),
            expires_at: 42,
            scopes: format!("openid {PLAN_SCOPE}"),
            ..Record::default()
        };
        file.save(&record).unwrap();
        assert_eq!(file.load(), Some(record.clone()));
        let mode = std::fs::metadata(dir.join("chatgpt.json")).unwrap().permissions().mode();
        assert_eq!(mode & 0o777, 0o600);
        assert!(record.signed_in() && record.may_use_plan());
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn signing_out_keeps_only_the_computer() {
        let mut record = Record {
            host_id: "urn:uuid:1".to_owned(),
            client_id: Some("oaiapp_1".to_owned()),
            email: Some("a@b.c".to_owned()),
            access_token: Some("a".to_owned()),
            ..Record::default()
        };
        record.clear_tokens();
        assert!(!record.signed_in());
        assert_eq!(record.email.as_deref(), Some("a@b.c"), "kept to suggest the account");
        record.forget_account();
        assert_eq!(record, Record { host_id: "urn:uuid:1".to_owned(), ..Record::default() });
    }
}
