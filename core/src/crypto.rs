//! تشفير الرسائل بين جهاز المدير والموظف (XChaCha20-Poly1305).
//! من لا يملك المفتاح لا يقرأ ولا يزوّر.

use base64::engine::general_purpose::STANDARD as B64;
use base64::Engine;
use chacha20poly1305::aead::{Aead, KeyInit};
use chacha20poly1305::{XChaCha20Poly1305, XNonce};
use serde::{Deserialize, Serialize};

use crate::ops::random_bytes;

#[derive(Serialize, Deserialize, Debug)]
pub struct Wire {
    /// معرّف الجهاز المرسِل (غير مشفّر، لمعرفة المفتاح)
    pub d: String,
    pub n: String,
    pub c: String,
}

pub fn new_key() -> String {
    B64.encode(random_bytes::<32>())
}

fn cipher(key_b64: &str) -> Result<XChaCha20Poly1305, String> {
    let key = B64.decode(key_b64).map_err(|_| "مفتاح غير صالح")?;
    if key.len() != 32 {
        return Err("مفتاح غير صالح".into());
    }
    Ok(XChaCha20Poly1305::new_from_slice(&key).map_err(|_| "مفتاح غير صالح")?)
}

pub fn seal(key_b64: &str, device: &str, plain: &[u8]) -> Result<String, String> {
    let c = cipher(key_b64)?;
    let nonce = random_bytes::<24>();
    let ct = c.encrypt(XNonce::from_slice(&nonce), plain).map_err(|_| "تعذر التشفير")?;
    let w = Wire { d: device.to_string(), n: B64.encode(nonce), c: B64.encode(ct) };
    Ok(serde_json::to_string(&w).unwrap())
}

pub fn open(key_b64: &str, w: &Wire) -> Result<Vec<u8>, String> {
    let c = cipher(key_b64)?;
    let nonce = B64.decode(&w.n).map_err(|_| "رسالة تالفة")?;
    if nonce.len() != 24 {
        return Err("رسالة تالفة".into());
    }
    let ct = B64.decode(&w.c).map_err(|_| "رسالة تالفة")?;
    c.decrypt(XNonce::from_slice(&nonce), ct.as_ref()).map_err(|_| "مفتاح خاطئ أو رسالة معدّلة".into())
}

/// تشفير ملف بمفتاح 32 بايت: الرقم العشوائي ثم المحتوى
pub fn seal_raw(key: &[u8; 32], plain: &[u8]) -> Result<Vec<u8>, String> {
    let nonce = random_bytes::<24>();
    let mut out = nonce.to_vec();
    out.extend(XChaCha20Poly1305::new(key.into()).encrypt(XNonce::from_slice(&nonce), plain).map_err(|_| "تعذر التشفير")?);
    Ok(out)
}

pub fn open_raw(key: &[u8; 32], data: &[u8]) -> Result<Vec<u8>, String> {
    let (nonce, ct) = data.split_at_checked(24).ok_or("ملف تالف")?;
    XChaCha20Poly1305::new(key.into()).decrypt(XNonce::from_slice(nonce), ct).map_err(|_| "مفتاح خاطئ أو ملف معدّل".into())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn roundtrip_and_tamper() {
        let k = new_key();
        let s = seal(&k, "dev1", b"hello").unwrap();
        let w: Wire = serde_json::from_str(&s).unwrap();
        assert_eq!(open(&k, &w).unwrap(), b"hello");
        assert!(open(&new_key(), &w).is_err());
        let mut bad: Wire = serde_json::from_str(&s).unwrap();
        bad.c = B64.encode(b"xxxxxxxxxxxxxxxxxxxxxxx");
        assert!(open(&k, &bad).is_err());
    }
}
