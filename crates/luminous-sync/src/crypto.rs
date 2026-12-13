use crate::error::SyncError;
use crate::ops::{OpId, SyncOp};
use argon2::{Algorithm, Argon2, Params, Version};
use base64::{engine::general_purpose::STANDARD as B64, Engine};
use chacha20poly1305::{
    aead::{Aead, KeyInit, Payload},
    XChaCha20Poly1305, XNonce,
};
use rand::Rng;
use serde::{Deserialize, Serialize};

const CHECK_PLAINTEXT: &[u8] = b"LUMINOUS_SYNC_CHECK_V1";
const DEK_WRAP_AAD: &[u8] = b"luminous-sync-dek-v1";
const CHECK_AAD: &[u8] = b"luminous-sync-check-v1";
const KEY_LEN: usize = 32;
const SALT_LEN: usize = 16;
const NONCE_LEN: usize = 24;

/// Argon2id parameters stored with [`VaultMetadata`] so future builds can
/// unlock older vaults even if default parameters increase.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct KdfParams {
    pub m_cost_kib: u32,
    pub t_cost: u32,
    pub p_cost: u32,
}

impl Default for KdfParams {
    fn default() -> Self {
        Self {
            m_cost_kib: 19_456, // 19 MiB (OWASP minimum for Argon2id)
            t_cost: 2,
            p_cost: 1,
        }
    }
}

/// Public, non-secret metadata stored alongside encrypted sync data so any
/// device with the passphrase can unwrap the data key and verify correctness.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct VaultMetadata {
    pub version: u32,
    pub key_epoch: u32,
    pub salt_b64: String,
    pub kdf_params: KdfParams,
    pub wrapped_dek_b64: String,
    pub wrapped_dek_nonce_b64: String,
    pub check_ciphertext_b64: String,
    pub check_nonce_b64: String,
}

/// An encrypted [`SyncOp`] ready for wire transport or remote storage.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct EncryptedOp {
    pub op_id: OpId,
    pub key_epoch: u32,
    pub nonce_b64: String,
    pub ciphertext_b64: String,
}

/// End-to-end encryption vault using Argon2id key wrapping and XChaCha20-Poly1305.
///
/// The server only sees [`VaultMetadata`] and [`EncryptedOp`] ciphertexts.
/// Wrong passphrases are detected immediately via the encrypted check value.
#[derive(Clone)]
pub struct E2eeVault {
    dek: [u8; KEY_LEN],
    key_epoch: u32,
}

impl Drop for E2eeVault {
    fn drop(&mut self) {
        self.dek.fill(0);
    }
}

impl E2eeVault {
    /// Creates a new vault with a fresh random 256-bit data key, wrapped by `passphrase`.
    pub fn create(passphrase: &str) -> Result<(Self, VaultMetadata), SyncError> {
        Self::create_with_params(passphrase, KdfParams::default(), 1)
    }

    fn create_with_params(
        passphrase: &str,
        kdf_params: KdfParams,
        key_epoch: u32,
    ) -> Result<(Self, VaultMetadata), SyncError> {
        if passphrase.is_empty() {
            return Err(SyncError::InvalidInput(
                "passphrase must not be empty".to_string(),
            ));
        }

        let mut dek = [0u8; KEY_LEN];
        rand::rng().fill_bytes(&mut dek);

        let metadata = build_metadata(passphrase, &dek, kdf_params, key_epoch)?;
        Ok((Self { dek, key_epoch }, metadata))
    }

    /// Unlocks an existing vault using `passphrase` and [`VaultMetadata`].
    ///
    /// Returns [`SyncError::WrongPassphrase`] if key unwrapping or check-value
    /// verification fails.
    pub fn unlock(passphrase: &str, metadata: &VaultMetadata) -> Result<Self, SyncError> {
        let salt = B64
            .decode(&metadata.salt_b64)
            .map_err(|_| SyncError::WrongPassphrase)?;
        let wrapped_dek = B64
            .decode(&metadata.wrapped_dek_b64)
            .map_err(|_| SyncError::WrongPassphrase)?;
        let wrapped_nonce = decode_nonce(&metadata.wrapped_dek_nonce_b64)
            .map_err(|_| SyncError::WrongPassphrase)?;
        let check_ct = B64
            .decode(&metadata.check_ciphertext_b64)
            .map_err(|_| SyncError::WrongPassphrase)?;
        let check_nonce =
            decode_nonce(&metadata.check_nonce_b64).map_err(|_| SyncError::WrongPassphrase)?;

        let kek = derive_kek(passphrase, &salt, &metadata.kdf_params)?;
        let kek_cipher = XChaCha20Poly1305::new((&kek).into());
        let dek_bytes = kek_cipher
            .decrypt(
                &wrapped_nonce,
                Payload {
                    msg: &wrapped_dek,
                    aad: DEK_WRAP_AAD,
                },
            )
            .map_err(|_| SyncError::WrongPassphrase)?;

        let dek: [u8; KEY_LEN] = dek_bytes
            .try_into()
            .map_err(|_| SyncError::WrongPassphrase)?;

        let dek_cipher = XChaCha20Poly1305::new((&dek).into());
        let check_pt = dek_cipher
            .decrypt(
                &check_nonce,
                Payload {
                    msg: &check_ct,
                    aad: CHECK_AAD,
                },
            )
            .map_err(|_| SyncError::WrongPassphrase)?;

        if check_pt != CHECK_PLAINTEXT {
            return Err(SyncError::WrongPassphrase);
        }

        Ok(Self {
            dek,
            key_epoch: metadata.key_epoch,
        })
    }

    /// Generates a brand-new 256-bit data key and wraps it with `new_passphrase`.
    ///
    /// Callers must wipe the old cloud copy and re-upload local state encrypted
    /// under the returned [`VaultMetadata`] epoch.
    pub fn reset_passphrase(&mut self, new_passphrase: &str) -> Result<VaultMetadata, SyncError> {
        let next_epoch = self.key_epoch.saturating_add(1);
        let (next_vault, metadata) =
            Self::create_with_params(new_passphrase, KdfParams::default(), next_epoch)?;
        self.dek = next_vault.dek;
        self.key_epoch = next_vault.key_epoch;
        Ok(metadata)
    }

    /// Returns the current key epoch.
    pub fn key_epoch(&self) -> u32 {
        self.key_epoch
    }

    /// Encrypts a [`SyncOp`] with XChaCha20-Poly1305, binding `op.op_id` as AAD.
    pub fn encrypt_op(&self, op: &SyncOp) -> Result<EncryptedOp, SyncError> {
        let plaintext = serde_json::to_vec(op)?;
        let nonce_bytes = random_nonce();
        let cipher = XChaCha20Poly1305::new((&self.dek).into());
        let ciphertext = cipher
            .encrypt(
                &XNonce::from(nonce_bytes),
                Payload {
                    msg: &plaintext,
                    aad: op.op_id.as_str().as_bytes(),
                },
            )
            .map_err(|e| SyncError::EncryptionFailed(e.to_string()))?;

        Ok(EncryptedOp {
            op_id: op.op_id.clone(),
            key_epoch: self.key_epoch,
            nonce_b64: B64.encode(nonce_bytes),
            ciphertext_b64: B64.encode(ciphertext),
        })
    }

    /// Decrypts and authenticates an [`EncryptedOp`].
    pub fn decrypt_op(&self, enc: &EncryptedOp) -> Result<SyncOp, SyncError> {
        if enc.key_epoch != self.key_epoch {
            return Err(SyncError::DecryptionFailed);
        }
        let nonce = decode_nonce(&enc.nonce_b64).map_err(|_| SyncError::DecryptionFailed)?;
        let ciphertext = B64
            .decode(&enc.ciphertext_b64)
            .map_err(|_| SyncError::DecryptionFailed)?;

        let cipher = XChaCha20Poly1305::new((&self.dek).into());
        let plaintext = cipher
            .decrypt(
                &nonce,
                Payload {
                    msg: &ciphertext,
                    aad: enc.op_id.as_str().as_bytes(),
                },
            )
            .map_err(|_| SyncError::DecryptionFailed)?;

        let op: SyncOp = serde_json::from_slice(&plaintext)?;
        if op.op_id != enc.op_id {
            return Err(SyncError::DecryptionFailed);
        }
        Ok(op)
    }
}

fn build_metadata(
    passphrase: &str,
    dek: &[u8; KEY_LEN],
    kdf_params: KdfParams,
    key_epoch: u32,
) -> Result<VaultMetadata, SyncError> {
    let mut salt = [0u8; SALT_LEN];
    rand::rng().fill_bytes(&mut salt);

    let kek = derive_kek(passphrase, &salt, &kdf_params)?;
    let kek_cipher = XChaCha20Poly1305::new((&kek).into());
    let wrap_nonce = random_nonce();
    let wrapped_dek = kek_cipher
        .encrypt(
            &XNonce::from(wrap_nonce),
            Payload {
                msg: dek,
                aad: DEK_WRAP_AAD,
            },
        )
        .map_err(|e| SyncError::EncryptionFailed(e.to_string()))?;

    let dek_cipher = XChaCha20Poly1305::new(dek.into());
    let check_nonce = random_nonce();
    let check_ct = dek_cipher
        .encrypt(
            &XNonce::from(check_nonce),
            Payload {
                msg: CHECK_PLAINTEXT,
                aad: CHECK_AAD,
            },
        )
        .map_err(|e| SyncError::EncryptionFailed(e.to_string()))?;

    Ok(VaultMetadata {
        version: 1,
        key_epoch,
        salt_b64: B64.encode(salt),
        kdf_params,
        wrapped_dek_b64: B64.encode(wrapped_dek),
        wrapped_dek_nonce_b64: B64.encode(wrap_nonce),
        check_ciphertext_b64: B64.encode(check_ct),
        check_nonce_b64: B64.encode(check_nonce),
    })
}

fn derive_kek(passphrase: &str, salt: &[u8], kdf: &KdfParams) -> Result<[u8; KEY_LEN], SyncError> {
    let params = Params::new(kdf.m_cost_kib, kdf.t_cost, kdf.p_cost, Some(KEY_LEN))
        .map_err(|e| SyncError::EncryptionFailed(e.to_string()))?;
    let argon2 = Argon2::new(Algorithm::Argon2id, Version::V0x13, params);
    let mut kek = [0u8; KEY_LEN];
    argon2
        .hash_password_into(passphrase.as_bytes(), salt, &mut kek)
        .map_err(|e| SyncError::EncryptionFailed(e.to_string()))?;
    Ok(kek)
}

fn random_nonce() -> [u8; NONCE_LEN] {
    let mut nonce = [0u8; NONCE_LEN];
    rand::rng().fill_bytes(&mut nonce);
    nonce
}

fn decode_nonce(b64: &str) -> Result<XNonce, ()> {
    let bytes = B64.decode(b64).map_err(|_| ())?;
    let arr: [u8; NONCE_LEN] = bytes.try_into().map_err(|_| ())?;
    Ok(XNonce::from(arr))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::clock::{DeviceId, Hlc};
    use crate::ops::{OpId, SyncPayload};

    fn sample_op() -> SyncOp {
        SyncOp::new(
            OpId::new("op-enc-1"),
            DeviceId::new("dev-a"),
            Hlc::new(42_000, 1, DeviceId::new("dev-a")),
            SyncPayload::SetSongRating {
                sync_key: "aud:deadbeef".to_string(),
                rating: Some(5),
            },
        )
    }

    #[test]
    fn round_trip_encrypt_decrypt_and_unlock() {
        let (vault, meta) = E2eeVault::create("correct-horse-battery-staple").expect("create");
        let op = sample_op();
        let enc = vault.encrypt_op(&op).expect("encrypt");

        let unlocked = E2eeVault::unlock("correct-horse-battery-staple", &meta).expect("unlock");
        let dec = unlocked.decrypt_op(&enc).expect("decrypt");
        assert_eq!(dec, op);
    }

    #[test]
    fn wrong_passphrase_is_detected() {
        let (_vault, meta) = E2eeVault::create("secret-pass").expect("create");
        let err = E2eeVault::unlock("wrong-pass", &meta)
            .err()
            .expect("must fail");
        assert!(matches!(err, SyncError::WrongPassphrase));
    }

    #[test]
    fn tampered_ciphertext_is_rejected() {
        let (vault, _meta) = E2eeVault::create("secret-pass").expect("create");
        let mut enc = vault.encrypt_op(&sample_op()).expect("encrypt");

        let mut bytes = B64.decode(&enc.ciphertext_b64).expect("b64");
        bytes[0] ^= 0xFF;
        enc.ciphertext_b64 = B64.encode(bytes);

        let err = vault.decrypt_op(&enc).expect_err("tamper must fail");
        assert!(matches!(err, SyncError::DecryptionFailed));
    }

    #[test]
    fn passphrase_reset_rotates_key_epoch_and_invalidates_old_ciphertexts() {
        let (mut vault, _old_meta) = E2eeVault::create("old-pass").expect("create");
        let old_enc = vault.encrypt_op(&sample_op()).expect("encrypt");

        let new_meta = vault.reset_passphrase("new-pass").expect("reset");
        assert_eq!(new_meta.key_epoch, 2);

        // Old ciphertext from epoch 1 is rejected under epoch 2.
        assert!(matches!(
            vault.decrypt_op(&old_enc),
            Err(SyncError::DecryptionFailed)
        ));

        // New passphrase unlocks and decrypts new ops.
        let unlocked = E2eeVault::unlock("new-pass", &new_meta).expect("unlock new");
        let new_enc = unlocked.encrypt_op(&sample_op()).expect("encrypt new");
        assert_eq!(unlocked.decrypt_op(&new_enc).expect("decrypt"), sample_op());
    }
}
