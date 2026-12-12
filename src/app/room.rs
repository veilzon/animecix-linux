//! Uygulama seviyesinde birlikte izleme odası.
//!
//! Oda, gömülü oynatıcıdan bağımsızdır: oyuncu kapanınca oda yaşamaya
//! devam eder. Oynatıcı yalnızca snapshot verir ve senkron eylemi tüketir.

use std::rc::Rc;

use crate::watch_party::audio::AudioEngine;
use crate::watch_party::chat::ChatLog;
use crate::watch_party::types::{ContentKind, PeerInfo, Role, RoomContent, SyncAction};
use crate::watch_party::{Event, Invite, PlaybackSnapshot, SessionHandle};

#[derive(Default)]
pub struct RoomService {
    pub handle: Option<Rc<SessionHandle>>,
    pub guest: bool,
    pub me: Option<PeerInfo>,
    pub host: Option<PeerInfo>,
    pub peers: Vec<PeerInfo>,
    pub invite: Option<Invite>,
    pub content: RoomContent,
    pub status: String,
    pub active: bool,
    pub unread: bool,
    pub invite_shown: bool,
    pub mic_error: Option<String>,
    pub chat: ChatLog,
    audio: Option<AudioEngine>,
    ptt: bool,
    pending_sync: Option<SyncAction>,
    /// Misafirde host'un "durdur" sinyali bekliyor.
    stop_requested: bool,
}

impl RoomService {
    pub fn create(&mut self, name: &str) {
        eprintln!("[WATCHPARTY] oda kuruluyor: {name}");
        self.leave();
        let handle = Rc::new(SessionHandle::start());
        handle.create(name);
        self.handle = Some(handle.clone());
        self.guest = false;
        self.active = true;
        self.status = "Oda kuruluyor…".to_string();
        self.start_audio(&handle);
    }

    pub fn join(&mut self, invite: Invite, name: &str) {
        eprintln!("[WATCHPARTY] odaya katılınıyor: {name}");
        self.leave();
        let handle = Rc::new(SessionHandle::start());
        handle.join(invite.clone(), name);
        self.handle = Some(handle.clone());
        self.guest = true;
        self.active = true;
        self.invite = Some(invite);
        self.status = "Odaya katılınıyor…".to_string();
        self.start_audio(&handle);
    }

    pub fn leave(&mut self) {
        if let Some(handle) = self.handle.take() {
            handle.leave();
        }
        self.guest = false;
        self.me = None;
        self.host = None;
        self.peers.clear();
        self.invite = None;
        self.content = RoomContent::default();
        self.status.clear();
        self.active = false;
        self.unread = false;
        self.invite_shown = false;
        self.mic_error = None;
        self.pending_sync = None;
        self.ptt = false;
        self.stop_requested = false;
        self.drop_audio();
        self.chat = ChatLog::default();
    }

    pub fn is_active(&self) -> bool {
        self.active
    }

    pub fn is_guest(&self) -> bool {
        self.guest
    }

    pub fn is_host(&self) -> bool {
        self.active && !self.guest
    }

    pub fn count(&self) -> usize {
        if self.active {
            (self.peers.len() + 1).min(crate::watch_party::types::MAX_PEERS)
        } else {
            0
        }
    }

    /// Discord party bilgisi: oda kimliği + [kişi, 4].
    pub fn discord_party(&self) -> Option<(String, [u32; 2])> {
        if !self.active {
            return None;
        }
        let id = self.invite.as_ref()?.room.clone();
        Some((
            id,
            [
                self.count() as u32,
                crate::watch_party::types::MAX_PEERS as u32,
            ],
        ))
    }

    /// Host için Discord join secret; oda doluysa veya host değilse yok.
    pub fn discord_join_secret(&self) -> Option<String> {
        if !self.is_host() || self.count() >= crate::watch_party::types::MAX_PEERS {
            return None;
        }
        let invite = self.invite.as_ref()?;
        match invite.encode_discord() {
            Ok(secret) => Some(secret),
            Err(e) => {
                eprintln!("[WATCHPARTY] Discord join secret üretilemedi: {e}");
                None
            }
        }
    }

    pub fn mic_ok(&self) -> bool {
        self.audio.is_some()
    }

    pub fn ptt_active(&self) -> bool {
        self.ptt
    }

    pub fn poll(&mut self) -> Vec<Event> {
        let mut out = Vec::new();
        let Some(handle) = self.handle.clone() else {
            return out;
        };
        while let Some(event) = handle.try_recv() {
            match &event {
                Event::Me(me) => {
                    self.me = Some(me.clone());
                    if me.role == Role::Host {
                        self.host = Some(me.clone());
                    }
                    self.status = if self.guest {
                        "Oynatmayı host yönetiyor".to_string()
                    } else {
                        "Oynatmayı sen yönetiyorsun".to_string()
                    };
                }
                Event::Joined { host, peers, .. } => {
                    self.host = Some(host.clone());
                    self.peers = peers.clone();
                    self.status = format!("Oynatmayı {} yönetiyor", host.name);
                }
                Event::Peers(peers) => {
                    self.peers = peers.clone();
                    if self.is_host() && self.content.kind != ContentKind::Idle {
                        if let Some(handle) = self.handle.as_ref() {
                            handle.content(self.content.clone());
                        }
                    }
                }
                Event::Invite(invite) => {
                    self.invite = Some(invite.clone());
                }
                Event::Chat(msg) => {
                    self.chat.push(msg.clone());
                    self.unread = true;
                }
                Event::Content(content) => {
                    if content.updated_ms >= self.content.updated_ms {
                        let was_watching = self.content.kind == ContentKind::Watching;
                        if self.guest && was_watching && content.kind != ContentKind::Watching {
                            self.stop_requested = true;
                        }
                        self.content = content.clone();
                    }
                }
                Event::Sync(action) => {
                    self.pending_sync = Some(action.clone());
                }
                Event::Error(e) => {
                    self.status = format!("Bağlanılamadı: {e}");
                    self.active = false;
                    self.drop_audio();
                }
                Event::Closed => {
                    self.status = "Oda kapandı".to_string();
                    self.active = false;
                    self.drop_audio();
                }
                Event::Voice(voice) => {
                    if let Some(audio) = self.audio.as_ref() {
                        audio.play(&voice.samples);
                    }
                }
                _ => {}
            }
            out.push(event);
        }
        out
    }

    pub fn snapshot(&mut self, snapshot: PlaybackSnapshot) {
        if !self.active {
            return;
        }
        if let Some(handle) = self.handle.as_ref() {
            handle.snapshot(snapshot);
        }
    }

    /// Misafir oynatıcısının uygulayacağı en son senkron kararı.
    pub fn take_sync(&mut self) -> Option<SyncAction> {
        if !self.guest {
            return None;
        }
        self.pending_sync
            .take()
            .filter(|action| !matches!(action, SyncAction::None))
    }

    /// Host oynatmayı durdurduysa bir kez true döner.
    pub fn take_stop_request(&mut self) -> bool {
        std::mem::take(&mut self.stop_requested)
    }

    pub fn chat(&mut self, text: &str) {
        if let Some(handle) = self.handle.as_ref() {
            handle.chat(text);
        }
    }

    /// Host'un sayfa/başlık/bölüm durumunu yayınlar.
    pub fn publish_content(&mut self, content: RoomContent) {
        if !self.is_host() || self.content == content {
            return;
        }
        self.content = content.clone();
        if let Some(handle) = self.handle.as_ref() {
            handle.content(content);
        }
    }

    pub fn set_ptt(&mut self, held: bool) -> Result<(), String> {
        if !self.active {
            return Err("Oda aktif değil".to_string());
        }
        let Some(audio) = self.audio.as_ref() else {
            return Err("Mikrofon açılamadı".to_string());
        };
        self.ptt = held;
        if let Some(handle) = self.handle.as_ref() {
            handle.ptt(held);
        }
        audio.set_ptt(held);
        Ok(())
    }

    fn start_audio(&mut self, handle: &Rc<SessionHandle>) {
        match AudioEngine::start(handle.command_sender()) {
            Ok(engine) => self.audio = Some(engine),
            Err(e) => {
                eprintln!("[WATCHPARTY] ses motoru açılamadı: {e}");
                self.mic_error = Some(e);
            }
        }
    }

    fn drop_audio(&mut self) {
        if let Some(audio) = self.audio.take() {
            audio.set_ptt(false);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::watch_party::types::{PlaybackSnapshot, RoomContent};
    use std::time::{Duration, Instant};

    fn pump_until<F>(host: &mut RoomService, guest: &mut RoomService, mut pred: F, label: &str)
    where
        F: FnMut(&RoomService, &RoomService) -> bool,
    {
        let deadline = Instant::now() + Duration::from_secs(20);
        while Instant::now() < deadline {
            let _ = host.poll();
            let _ = guest.poll();
            if pred(host, guest) {
                return;
            }
            std::thread::sleep(Duration::from_millis(10));
        }
        panic!("durum gelmedi: {label}");
    }

    fn wait_invite(room: &mut RoomService) -> Invite {
        let deadline = Instant::now() + Duration::from_secs(20);
        while Instant::now() < deadline {
            let _ = room.poll();
            if let Some(invite) = room.invite.clone() {
                return invite;
            }
            std::thread::sleep(Duration::from_millis(10));
        }
        panic!("davet gelmedi");
    }

    fn snap(position: f64, episode: &str) -> PlaybackSnapshot {
        PlaybackSnapshot {
            position,
            duration: 100.0,
            paused: false,
            buffering: false,
            speed: 1.0,
            episode: episode.into(),
        }
    }

    #[test]
    fn app_room_lobby_content_chat_and_sync() {
        let mut host = RoomService::default();
        host.create("host");
        let invite = wait_invite(&mut host);
        host.chat("geçmiş mesaj");
        host.publish_content(RoomContent::browsing("Ana Sayfa"));
        let mut guest = RoomService::default();

        // Host'un sohbeti işlenene kadar bekle.
        let deadline = Instant::now() + Duration::from_secs(5);
        while host.chat.len() == 0 && Instant::now() < deadline {
            let _ = host.poll();
            std::thread::sleep(Duration::from_millis(10));
        }
        assert_eq!(host.chat.len(), 1);

        guest.join(invite, "guest");
        pump_until(
            &mut host,
            &mut guest,
            |h, g| g.is_active() && g.host.is_some() && h.peers.len() == 1,
            "katılım",
        );
        assert!(host.is_host());
        assert!(guest.is_guest());

        // Yeni misafir, katılmadan önceki sohbeti ve host içerik durumunu alır.
        pump_until(
            &mut host,
            &mut guest,
            |_, g| {
                g.chat.len() == 1
                    && g.content.kind == ContentKind::Browsing
                    && g.content.title_name == "Ana Sayfa"
            },
            "geçmiş ve içerik",
        );

        host.publish_content(RoomContent::watching(7, "Test", "tv", 1, 2, "Bölüm 2"));
        pump_until(
            &mut host,
            &mut guest,
            |_, g| {
                g.content.kind == ContentKind::Watching
                    && g.content.title_id == Some(7)
                    && g.content.season == Some(1)
                    && g.content.episode == Some(2)
            },
            "içerik güncellemesi",
        );

        guest.chat("selam");
        let deadline = Instant::now() + Duration::from_secs(5);
        while host.chat.len() < 2 && Instant::now() < deadline {
            let _ = host.poll();
            let _ = guest.poll();
            std::thread::sleep(Duration::from_millis(10));
        }
        assert_eq!(host.chat.messages().last().unwrap().text, "selam");

        host.snapshot(snap(10.0, "7:1:2"));
        // GuestSync'in host playback'ini işlemesini bekle.
        let deadline = Instant::now() + Duration::from_secs(5);
        let mut saw_playback = false;
        while !saw_playback && Instant::now() < deadline {
            for event in guest.poll() {
                if matches!(event, Event::Playback(_)) {
                    saw_playback = true;
                }
            }
            std::thread::sleep(Duration::from_millis(10));
        }
        assert!(saw_playback);

        guest.snapshot(snap(0.0, "7:1:2"));
        let deadline = Instant::now() + Duration::from_secs(5);
        let mut action = None;
        while action.is_none() && Instant::now() < deadline {
            let _ = guest.poll();
            action = guest.take_sync();
            if action.is_none() {
                std::thread::sleep(Duration::from_millis(10));
            }
        }
        assert!(action.is_some());

        host.leave();
        guest.leave();
    }

    #[test]
    fn guest_stop_request_on_host_stop() {
        let mut host = RoomService::default();
        host.create("host");
        let invite = wait_invite(&mut host);
        let mut guest = RoomService::default();
        guest.join(invite, "guest");
        pump_until(
            &mut host,
            &mut guest,
            |h, g| g.is_active() && g.host.is_some() && h.peers.len() == 1,
            "katılım",
        );

        host.publish_content(RoomContent::watching(7, "Test", "tv", 1, 2, "Bölüm 2"));
        pump_until(
            &mut host,
            &mut guest,
            |_, g| g.content.kind == ContentKind::Watching,
            "izleme içeriği",
        );

        host.publish_content(RoomContent::stopped());
        pump_until(
            &mut host,
            &mut guest,
            |_, g| g.content.kind == ContentKind::Idle && g.stop_requested,
            "durdurma sinyali",
        );
        assert!(guest.take_stop_request());
        assert!(!guest.take_stop_request());

        host.leave();
        guest.leave();
    }

    #[test]
    fn discord_party_and_join_secret_follow_room_state() {
        let invite = Invite::new("100.64.0.1:47820", "host").unwrap();
        let mut room = RoomService::default();
        assert!(room.discord_party().is_none());
        assert!(room.discord_join_secret().is_none());

        room.active = true;
        room.invite = Some(invite.clone());
        let (party_id, size) = room.discord_party().expect("party");
        assert_eq!(party_id, invite.room);
        assert_eq!(size, [1, 4]);

        let secret = room.discord_join_secret().expect("host join secret");
        assert!(secret.len() <= 128, "Discord join secret: {}", secret.len());
        let decoded = Invite::decode(&secret).expect("join secret invite");
        assert_eq!(decoded.room, invite.room);
        assert_eq!(decoded.host_addr, invite.host_addr);
        assert_eq!(decoded.room_key, invite.room_key);
        assert!(!decoded.is_expired(crate::watch_party::invite::now_ms()));

        room.guest = true;
        assert!(room.discord_join_secret().is_none());
        assert_eq!(room.discord_party().map(|(_, size)| size), Some([1, 4]));
    }
}
