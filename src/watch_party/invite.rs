use std::time::{SystemTime, UNIX_EPOCH};

use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use base64::Engine;
use ring::rand::{SecureRandom, SystemRandom};
use serde::{Deserialize, Serialize};

pub const INVITE_VERSION: u8 = 1;
pub const INVITE_TTL_MS: u64 = 10 * 60 * 1000;

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Invite {
    pub version: u8,
    pub room: String,
    pub host_addr: String,
    pub host_name: String,
    pub room_key: [u8; 32],
    pub created_ms: u64,
    pub expires_ms: u64,
}

impl Invite {
    pub fn new(host_addr: impl Into<String>, host_name: impl Into<String>) -> Result<Self, String> {
        let now = now_ms();
        let mut key = [0u8; 32];
        SystemRandom::new()
            .fill(&mut key)
            .map_err(|_| "oda anahtarı üretilemedi".to_string())?;
        let mut room_bytes = [0u8; 8];
        SystemRandom::new()
            .fill(&mut room_bytes)
            .map_err(|_| "oda kimliği üretilemedi".to_string())?;
        Ok(Self {
            version: INVITE_VERSION,
            room: room_bytes.iter().map(|b| format!("{b:02x}")).collect(),
            host_addr: host_addr.into(),
            host_name: host_name.into(),
            room_key: key,
            created_ms: now,
            expires_ms: now.saturating_add(INVITE_TTL_MS),
        })
    }

    pub fn encode(&self) -> String {
        let body = serde_json::to_vec(self).unwrap_or_default();
        URL_SAFE_NO_PAD.encode(body)
    }

    /// Discord presence join secret'ı en fazla 128 karakter olabilir.
    /// Bu yüzden JSON yerine kısa bir binary format kullanılır:
    /// marker + sürüm + 8 bayt oda + adres + 32 bayt oda anahtarı.
    pub fn encode_discord(&self) -> Result<String, String> {
        let room = room_bytes(&self.room)?;
        let addr = self.host_addr.as_bytes();
        if addr.is_empty() || addr.len() > 120 {
            return Err("oda adresi Discord daveti için çok uzun".to_string());
        }
        let mut raw = Vec::with_capacity(1 + 1 + 8 + 1 + addr.len() + 32);
        raw.push(0xd1);
        raw.push(self.version);
        raw.extend_from_slice(&room);
        raw.push(addr.len() as u8);
        raw.extend_from_slice(addr);
        raw.extend_from_slice(&self.room_key);
        let encoded = URL_SAFE_NO_PAD.encode(raw);
        if encoded.len() > 128 {
            return Err("Discord daveti 128 karakteri aşıyor".to_string());
        }
        Ok(encoded)
    }

    pub fn decode(input: &str) -> Result<Self, String> {
        let raw = URL_SAFE_NO_PAD
            .decode(input.trim())
            .map_err(|_| "davet kodu okunamadı".to_string())?;
        if raw.first() == Some(&0xd1) {
            return Self::decode_discord(&raw);
        }
        let invite: Self =
            serde_json::from_slice(&raw).map_err(|_| "davet kodu geçersiz".to_string())?;
        if invite.version != INVITE_VERSION {
            return Err(format!("desteklenmeyen davet sürümü: {}", invite.version));
        }
        if invite.room.is_empty() || invite.host_addr.is_empty() {
            return Err("davet kodu eksik".to_string());
        }
        Ok(invite)
    }

    fn decode_discord(raw: &[u8]) -> Result<Self, String> {
        if raw.len() < 11 {
            return Err("Discord daveti eksik".to_string());
        }
        let version = raw[1];
        if version != INVITE_VERSION {
            return Err(format!("desteklenmeyen davet sürümü: {version}"));
        }
        let room = room_hex(&raw[2..10]);
        let addr_len = raw[10] as usize;
        let addr_end = 11 + addr_len;
        if addr_len == 0 || raw.len() < addr_end + 32 {
            return Err("Discord daveti eksik".to_string());
        }
        let host_addr = std::str::from_utf8(&raw[11..addr_end])
            .map_err(|_| "Discord daveti adresi geçersiz".to_string())?
            .to_string();
        let mut room_key = [0u8; 32];
        room_key.copy_from_slice(&raw[addr_end..addr_end + 32]);
        Ok(Self {
            version,
            room,
            host_addr,
            host_name: String::new(),
            room_key,
            created_ms: now_ms(),
            // Discord secret'ı yalnızca oda açıkken yayınlanır; presence
            // kaldırıldığında yeni katılım da pratikte imkânsız olur.
            expires_ms: u64::MAX,
        })
    }

    pub fn is_expired(&self, now: u64) -> bool {
        now >= self.expires_ms
    }
}

fn room_bytes(room: &str) -> Result<[u8; 8], String> {
    if room.len() != 16 {
        return Err("oda kimliği geçersiz".to_string());
    }
    let mut out = [0u8; 8];
    for (i, byte) in out.iter_mut().enumerate() {
        *byte = u8::from_str_radix(&room[i * 2..i * 2 + 2], 16)
            .map_err(|_| "oda kimliği geçersiz".to_string())?;
    }
    Ok(out)
}

fn room_hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

pub fn now_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn invite_roundtrip() {
        let invite = Invite::new("100.64.0.1:47820", "host").unwrap();
        let encoded = invite.encode();
        let back = Invite::decode(&encoded).unwrap();
        assert_eq!(back, invite);
        assert_eq!(back.room.len(), 16);
        assert!(back.room_key.iter().any(|b| *b != 0));
    }

    #[test]
    fn invite_expires() {
        let invite = Invite::new("127.0.0.1:1", "host").unwrap();
        assert!(!invite.is_expired(invite.created_ms));
        assert!(invite.is_expired(invite.expires_ms));
    }

    #[test]
    fn bad_invite_is_rejected() {
        assert!(Invite::decode("bozuk").is_err());
    }

    #[test]
    fn discord_secret_fits_limit_and_roundtrips() {
        let invite = Invite::new("[200:1234:5678:9abc:def0:1111:2222:3333]:47820", "host").unwrap();
        let secret = invite.encode_discord().expect("compact invite");
        assert!(
            secret.len() <= 128,
            "Discord join secret çok uzun: {}",
            secret.len()
        );
        let back = Invite::decode(&secret).expect("compact decode");
        assert_eq!(back.version, invite.version);
        assert_eq!(back.room, invite.room);
        assert_eq!(back.host_addr, invite.host_addr);
        assert_eq!(back.room_key, invite.room_key);
        assert!(!back.is_expired(crate::watch_party::invite::now_ms()));
    }

    #[test]
    fn json_invite_still_decodes() {
        let invite = Invite::new("100.64.0.1:47820", "host").unwrap();
        let code = invite.encode();
        let back = Invite::decode(&code).expect("json decode");
        assert_eq!(back.room, invite.room);
        assert_eq!(back.host_name, "host");
        assert_eq!(back.room_key, invite.room_key);
    }
}
