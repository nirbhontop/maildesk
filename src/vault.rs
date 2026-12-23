use crate::model::{Account, AuthMethod, OAuthProvider};
use aes_gcm::aead::{Aead, KeyInit, Payload};
use aes_gcm::{Aes256Gcm, Nonce};
use argon2::{Algorithm, Argon2, Params, Version};
use base64::{engine::general_purpose::STANDARD, Engine};
use rand::RngCore;
use serde::{Deserialize, Serialize};
use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};
use zeroize::Zeroizing;

const VAULT_VERSION: u32 = 1;
const KDF_NAME: &str = "argon2id";
const AAD: &[u8] = b"maildesk-vault-v1";
const SALT_LEN: usize = 16;
const NONCE_LEN: usize = 12;
const KEY_LEN: usize = 32;

// Argon2id parameters: 64 MiB memory, 3 passes, 1 lane.
const ARGON_MEM_KIB: u32 = 64 * 1024;
const ARGON_ITERS: u32 = 3;

#[derive(Clone, Default, Serialize, Deserialize)]
pub struct OAuthClient {
    pub client_id: String,
    #[serde(default)]
    pub client_secret: String,
}

#[derive(Clone, Default, Serialize, Deserialize)]
pub struct OAuthClients {
    pub google: OAuthClient,
    pub microsoft: OAuthClient,
}

impl OAuthClients {
    pub fn get(&self, provider: OAuthProvider) -> &OAuthClient {
        match provider {
            OAuthProvider::Google => &self.google,
            OAuthProvider::Microsoft => &self.microsoft,
        }
    }

    pub fn get_mut(&mut self, provider: OAuthProvider) -> &mut OAuthClient {
        match provider {
            OAuthProvider::Google => &mut self.google,
            OAuthProvider::Microsoft => &mut self.microsoft,
        }
    }
}

#[derive(Clone, Default, Serialize, Deserialize)]
pub struct VaultData {
    #[serde(default)]
    pub accounts: Vec<Account>,
    #[serde(default)]
    pub oauth: OAuthClients,
}

#[derive(Serialize, Deserialize)]
struct VaultEnvelope {
    version: u32,
    kdf: String,
    salt: String,
    nonce: String,
    ciphertext: String,
}

/// The unlocked local vault. Secrets exist only in memory while unlocked and
/// on disk inside the encrypted envelope.
pub struct Vault {
    path: PathBuf,
    salt: [u8; SALT_LEN],
    key: Zeroizing<[u8; KEY_LEN]>,
    data: VaultData,
}

impl Vault {
    pub fn default_path() -> PathBuf {
        if let Ok(dir) = std::env::var("MAILDESK_DATA_DIR") {
            if !dir.trim().is_empty() {
                return PathBuf::from(dir).join("vault.json");
            }
        }
        directories::BaseDirs::new()
            .map(|base| base.data_dir().join("Maildesk").join("vault.json"))
            .unwrap_or_else(|| PathBuf::from("maildesk-vault.json"))
    }

    pub fn exists(path: &Path) -> bool {
        path.is_file()
    }

    pub fn create(path: &Path, master_password: &str) -> Result<Self, String> {
        validate_new_password(master_password)?;
        if path.exists() {
            return Err("A vault already exists at this location.".to_string());
        }
        let salt = random_bytes::<SALT_LEN>();
        let key = derive_key(master_password, &salt)?;
        let vault = Self {
            path: path.to_path_buf(),
            salt,
            key,
            data: VaultData::default(),
        };
        vault.save()?;
        Ok(vault)
    }

    pub fn open(path: &Path, master_password: &str) -> Result<Self, String> {
        let raw = fs::read_to_string(path).map_err(|e| format!("Could not read the vault: {e}"))?;
        let envelope: VaultEnvelope =
            serde_json::from_str(&raw).map_err(|_| "The vault file is damaged.".to_string())?;
        if envelope.version != VAULT_VERSION {
            return Err("This vault was made by a newer version of Maildesk.".to_string());
        }
        if envelope.kdf != KDF_NAME {
            return Err("Unsupported vault encryption.".to_string());
        }
        let salt_vec = STANDARD
            .decode(envelope.salt.as_bytes())
            .map_err(|_| "The vault file is damaged.".to_string())?;
        let nonce_vec = STANDARD
            .decode(envelope.nonce.as_bytes())
            .map_err(|_| "The vault file is damaged.".to_string())?;
        let ciphertext = STANDARD
            .decode(envelope.ciphertext.as_bytes())
            .map_err(|_| "The vault file is damaged.".to_string())?;
        if salt_vec.len() != SALT_LEN || nonce_vec.len() != NONCE_LEN {
            return Err("The vault file is damaged.".to_string());
        }
        let mut salt = [0u8; SALT_LEN];
        salt.copy_from_slice(&salt_vec);
        let key = derive_key(master_password, &salt)?;
        let plaintext = decrypt(&key[..], &nonce_vec, &ciphertext)
            .map_err(|_| "Wrong master password, or the vault file is damaged.".to_string())?;
        let data: VaultData = serde_json::from_slice(&plaintext)
            .map_err(|_| "The vault file is damaged.".to_string())?;
        Ok(Self {
            path: path.to_path_buf(),
            salt,
            key,
            data,
        })
    }

    pub fn path(&self) -> &Path {
        &self.path
    }

    pub fn data(&self) -> &VaultData {
        &self.data
    }

    pub fn data_mut(&mut self) -> &mut VaultData {
        &mut self.data
    }

    pub fn save(&self) -> Result<(), String> {
        let plaintext =
            Zeroizing::new(serde_json::to_vec(&self.data).map_err(|e| format!("Could not encode the vault: {e}"))?);
        let nonce = random_bytes::<NONCE_LEN>();
        let cipher = Aes256Gcm::new_from_slice(&*self.key)
            .map_err(|_| "Could not initialize encryption.".to_string())?;
        let ciphertext = cipher
            .encrypt(
                Nonce::from_slice(&nonce),
                Payload {
                    msg: plaintext.as_slice(),
                    aad: AAD,
                },
            )
            .map_err(|_| "Could not encrypt the vault.".to_string())?;
        let envelope = VaultEnvelope {
            version: VAULT_VERSION,
            kdf: KDF_NAME.to_string(),
            salt: STANDARD.encode(self.salt),
            nonce: STANDARD.encode(nonce),
            ciphertext: STANDARD.encode(ciphertext),
        };
        let serialized = serde_json::to_vec_pretty(&envelope)
            .map_err(|e| format!("Could not encode the vault: {e}"))?;
        if let Some(parent) = self.path.parent() {
            if !parent.as_os_str().is_empty() {
                fs::create_dir_all(parent)
                    .map_err(|e| format!("Could not create the data folder: {e}"))?;
            }
        }
        let tmp = temp_path_for(&self.path);
        write_private_file(&tmp, &serialized)
            .map_err(|e| format!("Could not write the vault: {e}"))?;
        fs::rename(&tmp, &self.path).map_err(|e| {
            let _ = fs::remove_file(&tmp);
            format!("Could not replace the vault file: {e}")
        })?;
        Ok(())
    }

    pub fn upsert_account(&mut self, account: Account) -> Result<(), String> {
        match self.data.accounts.iter_mut().find(|a| a.id == account.id) {
            Some(existing) => *existing = account,
            None => self.data.accounts.push(account),
        }
        self.save()
    }

    pub fn remove_account(&mut self, account_id: &str) -> Result<(), String> {
        self.data.accounts.retain(|a| a.id != account_id);
        self.save()
    }

    pub fn set_oauth_client(
        &mut self,
        provider: OAuthProvider,
        client: OAuthClient,
    ) -> Result<(), String> {
        *self.data.oauth.get_mut(provider) = client;
        self.save()
    }

    pub fn update_oauth_tokens(
        &mut self,
        account_id: &str,
        access_token: &str,
        refresh_token: Option<&str>,
        expires_at: i64,
    ) -> Result<(), String> {
        if let Some(account) = self.data.accounts.iter_mut().find(|a| a.id == account_id) {
            if let AuthMethod::OAuth {
                access_token: stored_access,
                refresh_token: stored_refresh,
                expires_at: stored_expiry,
                ..
            } = &mut account.auth
            {
                *stored_access = Some(access_token.to_string());
                if let Some(new_refresh) = refresh_token {
                    *stored_refresh = Some(new_refresh.to_string());
                }
                *stored_expiry = expires_at;
            }
        }
        self.save()
    }

    pub fn change_master_password(
        &mut self,
        current_password: &str,
        new_password: &str,
    ) -> Result<(), String> {
        validate_new_password(new_password)?;
        let current_key = derive_key(current_password, &self.salt)?;
        if !constant_time_eq(&*current_key, &*self.key) {
            return Err("The current master password is not correct.".to_string());
        }
        let new_salt = random_bytes::<SALT_LEN>();
        let new_key = derive_key(new_password, &new_salt)?;
        self.salt = new_salt;
        self.key = new_key;
        self.save()
    }
}

pub fn validate_new_password(password: &str) -> Result<(), String> {
    if password.chars().count() < 8 {
        return Err("Use at least 8 characters for the master password.".to_string());
    }
    Ok(())
}

fn derive_key(password: &str, salt: &[u8]) -> Result<Zeroizing<[u8; KEY_LEN]>, String> {
    let params = Params::new(ARGON_MEM_KIB, ARGON_ITERS, 1, Some(KEY_LEN))
        .map_err(|_| "Could not set up encryption.".to_string())?;
    let argon = Argon2::new(Algorithm::Argon2id, Version::V0x13, params);
    let mut key = Zeroizing::new([0u8; KEY_LEN]);
    argon
        .hash_password_into(password.as_bytes(), salt, &mut key[..])
        .map_err(|_| "Could not derive the encryption key.".to_string())?;
    Ok(key)
}

fn decrypt(key: &[u8], nonce: &[u8], ciphertext: &[u8]) -> Result<Vec<u8>, ()> {
    let cipher = Aes256Gcm::new_from_slice(key).map_err(|_| ())?;
    cipher
        .decrypt(
            Nonce::from_slice(nonce),
            Payload {
                msg: ciphertext,
                aad: AAD,
            },
        )
        .map_err(|_| ())
}

fn random_bytes<const N: usize>() -> [u8; N] {
    let mut bytes = [0u8; N];
    rand::rngs::OsRng.fill_bytes(&mut bytes);
    bytes
}

fn constant_time_eq(a: &[u8], b: &[u8]) -> bool {
    if a.len() != b.len() {
        return false;
    }
    let mut diff = 0u8;
    for (x, y) in a.iter().zip(b.iter()) {
        diff |= x ^ y;
    }
    diff == 0
}

fn temp_path_for(path: &Path) -> PathBuf {
    let mut os = path.as_os_str().to_os_string();
    os.push(".tmp");
    PathBuf::from(os)
}

fn write_private_file(path: &Path, bytes: &[u8]) -> std::io::Result<()> {
    let mut options = fs::OpenOptions::new();
    options.write(true).create(true).truncate(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        options.mode(0o600);
    }
    let mut file = options.open(path)?;
    file.write_all(bytes)?;
    file.sync_all()?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::Provider;

    fn temp_vault_path() -> PathBuf {
        std::env::temp_dir()
            .join(format!("maildesk-vault-test-{}", uuid::Uuid::new_v4()))
            .join("vault.json")
    }

    #[test]
    fn vault_round_trip_and_wrong_password() {
        let path = temp_vault_path();
        let mut vault = Vault::create(&path, "correct horse battery").unwrap();
        let account = Account::from_password(
            "Test User",
            "test@example.com",
            Provider::Custom,
            "app-password-value".to_string(),
            "imap.example.com",
            993,
            crate::model::Security::Tls,
            "smtp.example.com",
            587,
            crate::model::Security::StartTls,
            "",
            false,
        );
        let id = account.id.clone();
        vault.upsert_account(account).unwrap();

        // The file must not contain plaintext secrets or addresses.
        let raw = fs::read_to_string(&path).unwrap();
        assert!(!raw.contains("app-password-value"));
        assert!(!raw.contains("test@example.com"));

        assert!(Vault::open(&path, "wrong password").is_err());
        let reopened = Vault::open(&path, "correct horse battery").unwrap();
        assert_eq!(reopened.data().accounts.len(), 1);
        assert_eq!(reopened.data().accounts[0].id, id);
        match &reopened.data().accounts[0].auth {
            AuthMethod::Password { password } => assert_eq!(password, "app-password-value"),
            _ => panic!("expected password auth"),
        }
        let _ = fs::remove_dir_all(path.parent().unwrap());
    }

    #[test]
    fn vault_change_password_re_encrypts() {
        let path = temp_vault_path();
        let mut vault = Vault::create(&path, "old password 123").unwrap();
        assert!(vault.change_master_password("wrong", "new password 456").is_err());
        vault.change_master_password("old password 123", "new password 456").unwrap();
        assert!(Vault::open(&path, "old password 123").is_err());
        assert!(Vault::open(&path, "new password 456").is_ok());
        let _ = fs::remove_dir_all(path.parent().unwrap());
    }

    #[test]
    fn vault_rejects_tampering() {
        let path = temp_vault_path();
        Vault::create(&path, "password 123").unwrap();
        let mut raw: serde_json::Value =
            serde_json::from_str(&fs::read_to_string(&path).unwrap()).unwrap();
        let ct = raw["ciphertext"].as_str().unwrap().to_string();
        let mut bytes = STANDARD.decode(ct).unwrap();
        bytes[0] ^= 0xff;
        raw["ciphertext"] = serde_json::Value::String(STANDARD.encode(bytes));
        fs::write(&path, serde_json::to_vec(&raw).unwrap()).unwrap();
        assert!(Vault::open(&path, "password 123").is_err());
        let _ = fs::remove_dir_all(path.parent().unwrap());
    }

    #[test]
    fn vault_rejects_short_passwords() {
        let path = temp_vault_path();
        assert!(Vault::create(&path, "short").is_err());
    }
}
