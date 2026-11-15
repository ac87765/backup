//! Passkey PRF 密钥派生与 MK 包裹（add-passkey design D1/D2）。
//!
//! - 固定 PRF 输入盐：`SHA-256("bk/v1/passkey-prf-salt")`（32 字节）
//! - 派生包裹密钥：`HKDF-SHA256(ikm = prf_output, salt = credential_id, info = "bk/v1/passkey-wrap")`
//! - 包裹 MK：`AEAD(passkey_wrap_key, MK, aad = "bk/v1/mk-passkey|" ‖ credential_id)`

use sha2::{Digest, Sha256};
use zeroize::Zeroizing;

use crate::{
    aad, aead,
    domain::{HKDF_INFO_PASSKEY_WRAP, PASSKEY_PRF_SALT_DOMAIN},
    error::CryptoError,
    kdf::hkdf_expand,
    keys::{KEY_LEN, MasterKey, PasskeyPrfOutput, PasskeyWrapKey},
};

/// 计算 WebAuthn `prf.eval.first` 使用的固定 32 字节域分离盐：
/// `SHA-256("bk/v1/passkey-prf-salt")`。
#[must_use]
pub fn passkey_prf_salt() -> [u8; KEY_LEN] {
    let digest = Sha256::digest(PASSKEY_PRF_SALT_DOMAIN);
    digest.into()
}

/// 从认证器返回的 32 字节 PRF 输出与凭证 ID 派生 `PasskeyWrapKey`。
pub fn derive_passkey_wrap_key(
    prf_output: &PasskeyPrfOutput,
    credential_id: &[u8],
) -> Result<PasskeyWrapKey, CryptoError> {
    if credential_id.is_empty() {
        return Err(CryptoError::InvalidPasskeyCredentialId);
    }
    let bytes = hkdf_expand(
        prf_output.as_bytes(),
        Some(credential_id),
        HKDF_INFO_PASSKEY_WRAP,
    )?;
    Ok(PasskeyWrapKey::from_bytes(bytes))
}

/// 用 Passkey 包裹密钥包裹 MK。
pub fn wrap_mk_with_passkey(
    key: &PasskeyWrapKey,
    credential_id: &[u8],
    master_key: &MasterKey,
) -> Result<Vec<u8>, CryptoError> {
    if credential_id.is_empty() {
        return Err(CryptoError::InvalidPasskeyCredentialId);
    }
    let aad = aad::master_key_passkey(credential_id);
    aead::seal_random(key.as_bytes(), &aad, master_key.as_bytes())
}

/// 用 Passkey 包裹密钥解包 MK。
pub fn unwrap_mk_with_passkey(
    key: &PasskeyWrapKey,
    credential_id: &[u8],
    wrapped: &[u8],
) -> Result<MasterKey, CryptoError> {
    if credential_id.is_empty() {
        return Err(CryptoError::InvalidPasskeyCredentialId);
    }
    let aad = aad::master_key_passkey(credential_id);
    let plaintext = Zeroizing::new(aead::open(key.as_bytes(), &aad, wrapped)?);
    MasterKey::try_from(plaintext.as_slice())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::aead::NONCE_LEN;
    use crate::encoding::{decode_hex, encode_hex};

    #[test]
    fn prf_salt_is_deterministic_sha256() {
        let s1 = passkey_prf_salt();
        let s2 = passkey_prf_salt();
        assert_eq!(s1, s2);
        assert_eq!(s1.len(), 32);
        // SHA-256("bk/v1/passkey-prf-salt")
        let expected = Sha256::digest(b"bk/v1/passkey-prf-salt");
        assert_eq!(s1, expected.as_slice());
    }

    #[test]
    fn empty_credential_id_is_rejected() {
        let prf = PasskeyPrfOutput::from_bytes([0x11u8; KEY_LEN]);
        assert_eq!(
            derive_passkey_wrap_key(&prf, b""),
            Err(CryptoError::InvalidPasskeyCredentialId)
        );
        let wrap = PasskeyWrapKey::from_bytes([0x22u8; KEY_LEN]);
        let mk = MasterKey::from_bytes([0x33u8; KEY_LEN]);
        assert_eq!(
            wrap_mk_with_passkey(&wrap, b"", &mk),
            Err(CryptoError::InvalidPasskeyCredentialId)
        );
        assert_eq!(
            unwrap_mk_with_passkey(&wrap, b"", &[0u8; 73]),
            Err(CryptoError::InvalidPasskeyCredentialId)
        );
    }

    #[test]
    fn passkey_wrap_unwrap_roundtrip() {
        let prf = PasskeyPrfOutput::from_bytes([0x42u8; KEY_LEN]);
        let cred_id = b"cred-id-001";
        let mk = MasterKey::generate().unwrap();

        let wrap_key = derive_passkey_wrap_key(&prf, cred_id).unwrap();
        let wrapped = wrap_mk_with_passkey(&wrap_key, cred_id, &mk).unwrap();
        assert_eq!(wrapped.len(), crate::aead::FRAME_OVERHEAD + KEY_LEN);

        let unwrapped = unwrap_mk_with_passkey(&wrap_key, cred_id, &wrapped).unwrap();
        assert_eq!(unwrapped.as_bytes(), mk.as_bytes());
    }

    #[test]
    fn wrong_credential_id_cannot_unwrap() {
        let prf = PasskeyPrfOutput::from_bytes([0x42u8; KEY_LEN]);
        let cred_a = b"cred-a";
        let cred_b = b"cred-b";
        let mk = MasterKey::generate().unwrap();

        let wrap_a = derive_passkey_wrap_key(&prf, cred_a).unwrap();
        let wrap_b = derive_passkey_wrap_key(&prf, cred_b).unwrap();
        assert_ne!(wrap_a.as_bytes(), wrap_b.as_bytes());

        let wrapped = wrap_mk_with_passkey(&wrap_a, cred_a, &mk).unwrap();
        // 即使强行使用 wrap_a，更换 credential_id 后 AAD 不匹配也必须失败。
        assert_eq!(
            unwrap_mk_with_passkey(&wrap_a, cred_b, &wrapped),
            Err(CryptoError::AuthenticationFailed)
        );
        assert_eq!(
            unwrap_mk_with_passkey(&wrap_b, cred_b, &wrapped),
            Err(CryptoError::AuthenticationFailed)
        );
    }

    #[test]
    fn wrong_prf_output_and_tampered_ciphertext_fail() {
        let prf_a = PasskeyPrfOutput::from_bytes([0x11u8; KEY_LEN]);
        let prf_b = PasskeyPrfOutput::from_bytes([0x22u8; KEY_LEN]);
        let cred_id = b"cred-tamper";
        let mk = MasterKey::generate().unwrap();

        let wrap_a = derive_passkey_wrap_key(&prf_a, cred_id).unwrap();
        let wrap_b = derive_passkey_wrap_key(&prf_b, cred_id).unwrap();
        let mut wrapped = wrap_mk_with_passkey(&wrap_a, cred_id, &mk).unwrap();

        assert_eq!(
            unwrap_mk_with_passkey(&wrap_b, cred_id, &wrapped),
            Err(CryptoError::AuthenticationFailed)
        );

        let last = wrapped.len() - 1;
        wrapped[last] ^= 0x01;
        assert_eq!(
            unwrap_mk_with_passkey(&wrap_a, cred_id, &wrapped),
            Err(CryptoError::AuthenticationFailed)
        );
    }

    #[test]
    fn fixed_passkey_test_vector() {
        let prf = PasskeyPrfOutput::from_bytes([0x55u8; KEY_LEN]);
        let cred_id = decode_hex("0102030405060708090a0b0c0d0e0f10").unwrap();
        let nonce = [0x99u8; NONCE_LEN];
        let mk = MasterKey::from_bytes([0xaau8; KEY_LEN]);

        let wrap_key = derive_passkey_wrap_key(&prf, &cred_id).unwrap();
        let aad = aad::master_key_passkey(&cred_id);
        let frame =
            aead::seal_with_nonce(wrap_key.as_bytes(), &nonce, &aad, mk.as_bytes()).unwrap();

        assert_eq!(
            encode_hex(wrap_key.as_bytes()),
            "609b26450c29e1a55fe3129695e9c41ee7b88480a6152f89851a6055c502ea8d"
        );
        assert_eq!(frame.len(), crate::aead::FRAME_OVERHEAD + KEY_LEN);
        assert_eq!(frame[0], crate::CIPHERTEXT_FORMAT_VERSION);
        let unwrapped = unwrap_mk_with_passkey(&wrap_key, &cred_id, &frame).unwrap();
        assert_eq!(unwrapped.as_bytes(), mk.as_bytes());
    }
}
