use super::types::{PlaybackSnapshot, PlaybackState, SyncAction};

const HOST_SEEK_THRESHOLD: f64 = 1.0;
const FORCE_SEEK_THRESHOLD: f64 = 0.5;
/// Normal oynatmada yalnızca gerçekten kopmuş bir misafiri yakalar.
/// Seek sonrası yeniden bufferlanma 1-3 sn sürebildiği için eşik 3 sn'den
/// yüksek tutulur; aksi halde her seek bir sonrakini tetikler.
const HARD_DRIFT: f64 = 8.0;
const COOLDOWN_MS: u64 = 1000;
const HEARTBEAT_MS: u64 = 1000;
/// Bir seek uygulandıktan sonra bu süre boyunca yeni seek atılmaz.
const SETTLE_MS: u64 = 4000;
/// Buffer bitince kısa bir nefes: hemen yeniden seek tetiklenmesin.
const BUFFER_SETTLE_MS: u64 = 2000;
/// Bayat state'ten ileriye doğru en fazla bu kadar saniye tahmin edilir.
const MAX_EXTRAPOLATION_MS: i64 = 10_000;
/// Bu kadar büyük kopmada iki örnek beklemeden yakala.
const HARD_DRIFT_IMMEDIATE: f64 = 10.0;
/// Seek yerine küçük hız düzeltmesi kullanılan bant.
const NUDGE_THRESHOLD: f64 = 0.5;
const NUDGE_RATE: f64 = 0.10;

/// Host tarafı: mpv anlık görüntüsünden kanonik durum üretir.
#[derive(Default)]
pub struct HostSync {
    state: Option<PlaybackState>,
    last_emit_ms: u64,
}

impl HostSync {
    pub fn state(&self) -> Option<&PlaybackState> {
        self.state.as_ref()
    }

    /// Değişiklik veya 1 saniyelik heartbeat varsa yeni durum döndürür.
    pub fn on_snapshot(
        &mut self,
        snapshot: &PlaybackSnapshot,
        now_ms: u64,
    ) -> Option<PlaybackState> {
        if snapshot.episode.is_empty() {
            return None;
        }
        let previous = self.state.clone();
        let mut generation = previous.as_ref().map(|s| s.generation).unwrap_or(0);
        let mut changed = previous.is_none();
        let mut force_heartbeat = false;

        if let Some(prev) = &previous {
            let elapsed = now_ms.saturating_sub(prev.host_ms) as f64 / 1000.0;
            let expected = if prev.paused {
                prev.position
            } else {
                prev.position + elapsed * prev.rate
            };
            let seek =
                (snapshot.position - expected).abs() > HOST_SEEK_THRESHOLD && !snapshot.buffering;
            let pause_changed = snapshot.paused != prev.paused;
            if seek || pause_changed || prev.episode != snapshot.episode {
                generation = generation.saturating_add(1);
                changed = true;
            }
            force_heartbeat = now_ms.saturating_sub(self.last_emit_ms) >= HEARTBEAT_MS;
        }

        if !changed && !force_heartbeat {
            return None;
        }

        let state = PlaybackState {
            generation,
            position: snapshot.position,
            paused: snapshot.paused,
            rate: 1.0,
            host_ms: now_ms,
            episode: snapshot.episode.clone(),
        };
        self.last_emit_ms = now_ms;
        self.state = Some(state.clone());
        Some(state)
    }
}

/// Guest tarafı: host durumuna göre mpv'ye uygulanacak kararı üretir.
///
/// Sürekli "canlı" kovalamak yerine host'un seek/pause/play neslinde hizalar;
/// normal oynatmada yalnızca büyük kaymada seek eder. Küçük kaymalar
/// oynatıcının kendi hızında kalır.
#[derive(Default)]
pub struct GuestSync {
    state: Option<PlaybackState>,
    /// host_ms - local_ms. 0 ise saatler aynı varsayılır.
    offset_ms: i64,
    last_paused: Option<bool>,
    last_action_ms: u64,
    last_generation: Option<u64>,
    force_seek: bool,
    /// Seek sonrası yeniden bufferlanmayı bekleme penceresi.
    settle_until_ms: u64,
    /// Hard drift'in kaç ardışık örnekte görüldüğü.
    drift_hits: u8,
    /// En son uygulanan oynatma hızı (None = 1.0).
    last_speed: Option<f64>,
}

impl GuestSync {
    /// Host saati ile yerel saat arasındaki fark (ms).
    pub fn set_offset_ms(&mut self, offset_ms: i64) {
        self.offset_ms = offset_ms;
    }

    pub fn on_state(&mut self, state: PlaybackState) -> Option<SyncAction> {
        // Aynı TCP hattında sıra korunur; yine de eski bir nesil (veya aynı
        // neslin daha eski örneği) yeni durumun üzerine yazmamalı.
        if let Some(prev) = &self.state {
            if state.generation < prev.generation {
                return None;
            }
            if state.generation == prev.generation && state.host_ms < prev.host_ms {
                return None;
            }
        }
        if self.last_generation != Some(state.generation) {
            self.force_seek = true;
            self.last_generation = Some(state.generation);
            self.settle_until_ms = 0;
            self.drift_hits = 0;
        }
        self.state = Some(state);
        None
    }

    /// Host durumundan gelen pause/play değişimini ve sapmayı uygular.
    pub fn action_for(&mut self, snapshot: &PlaybackSnapshot, now_local_ms: u64) -> SyncAction {
        let Some(state) = self.state.clone() else {
            return SyncAction::None;
        };
        if snapshot.episode != state.episode {
            // Bölüm değişimi bir kez hizalansın; her tick'te seek yağmasın.
            if now_local_ms.saturating_sub(self.last_action_ms) < COOLDOWN_MS {
                return SyncAction::None;
            }
            self.last_action_ms = now_local_ms;
            self.settle_until_ms = now_local_ms + SETTLE_MS;
            self.drift_hits = 0;
            return SyncAction::Seek(state.position);
        }

        let host_at_local = state.host_ms as i64 - self.offset_ms;
        let elapsed_ms = (now_local_ms as i64 - host_at_local).clamp(0, MAX_EXTRAPOLATION_MS);
        let elapsed = elapsed_ms as f64 / 1000.0;
        let expected = if state.paused {
            state.position
        } else {
            state.position + elapsed * state.rate
        };
        let drift = snapshot.position - expected;

        // Pause otoritesi host'ta. Misafir load_url ile pause'da başladığı
        // için ilk host durumu "geçiş" değildir; yerel pause farkı varsa
        // mutlaka Play/Pause üretilir. Bu kontrol seek'ten önce gelir ki
        // pause'lu oyuncuya boşuna seek atılmasın.
        let desired_paused = state.paused;
        let had_pause = self.last_paused.is_some();
        let pause_changed = had_pause && self.last_paused != Some(desired_paused);
        let local_mismatch = snapshot.paused != desired_paused;
        self.last_paused = Some(desired_paused);
        if local_mismatch || (had_pause && pause_changed) {
            return if desired_paused {
                SyncAction::Pause
            } else {
                SyncAction::Play
            };
        }

        if snapshot.buffering {
            self.settle_until_ms = self.settle_until_ms.max(now_local_ms + BUFFER_SETTLE_MS);
            self.drift_hits = 0;
            return SyncAction::None;
        }

        // Host seek/pause/play ettiyse bir kez hizala. Aynı nesilde gelen
        // heartbeat'ler sürekli seek/nudge üretmez.
        if self.force_seek {
            self.force_seek = false;
            if drift.abs() > FORCE_SEEK_THRESHOLD {
                return self.seek(expected, now_local_ms);
            }
        }
        if state.paused {
            return SyncAction::None;
        }

        if now_local_ms < self.settle_until_ms {
            return SyncAction::None;
        }
        if now_local_ms.saturating_sub(self.last_action_ms) < COOLDOWN_MS {
            return SyncAction::None;
        }

        // Büyük kayma (uzun takılma / kayıp state): yakala. Orta kaymalar
        // seek yerine kısa bir hız düzeltmesiyle kapatılır; seek fırtınası yok.
        if drift.abs() > HARD_DRIFT {
            self.drift_hits = self.drift_hits.saturating_add(1);
            if drift.abs() >= HARD_DRIFT_IMMEDIATE || self.drift_hits >= 2 {
                return self.seek(expected, now_local_ms);
            }
            return SyncAction::None;
        }
        self.drift_hits = 0;
        if drift.abs() > NUDGE_THRESHOLD {
            let rate = if drift < 0.0 {
                1.0 + NUDGE_RATE
            } else {
                1.0 - NUDGE_RATE
            };
            if (self.last_speed.unwrap_or(1.0) - rate).abs() > 0.001 {
                self.last_speed = Some(rate);
                return SyncAction::SetSpeed(rate);
            }
        } else if self
            .last_speed
            .map(|s| (s - 1.0).abs() > 0.001)
            .unwrap_or(false)
        {
            self.last_speed = Some(1.0);
            return SyncAction::SetSpeed(1.0);
        }
        SyncAction::None
    }

    fn seek(&mut self, target: f64, now_local_ms: u64) -> SyncAction {
        self.last_action_ms = now_local_ms;
        self.settle_until_ms = now_local_ms + SETTLE_MS;
        self.drift_hits = 0;
        self.last_speed = Some(1.0);
        SyncAction::Seek(target)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn snap(pos: f64, paused: bool, episode: &str) -> PlaybackSnapshot {
        PlaybackSnapshot {
            position: pos,
            duration: 100.0,
            paused,
            buffering: false,
            speed: 1.0,
            episode: episode.into(),
        }
    }

    #[test]
    fn host_initial_pause_seek_and_heartbeat() {
        let mut h = HostSync::default();
        let first = h.on_snapshot(&snap(10.0, false, "1:1:1"), 1_000).unwrap();
        assert_eq!(first.generation, 0);
        assert_eq!(first.position, 10.0);
        assert!(h.on_snapshot(&snap(10.0, false, "1:1:1"), 1_500).is_none());

        let paused = h.on_snapshot(&snap(10.1, true, "1:1:1"), 1_600).unwrap();
        assert_eq!(paused.generation, 1);
        assert!(paused.paused);

        let seek = h.on_snapshot(&snap(40.0, true, "1:1:1"), 1_700).unwrap();
        assert_eq!(seek.generation, 2);
        assert_eq!(seek.position, 40.0);

        let hb = h.on_snapshot(&snap(40.0, true, "1:1:1"), 3_000).unwrap();
        assert_eq!(hb.generation, 2);
    }

    #[test]
    fn guest_pause_play_and_drift() {
        let mut g = GuestSync::default();
        g.on_state(PlaybackState {
            generation: 0,
            position: 10.0,
            paused: false,
            rate: 1.0,
            host_ms: 1_000,
            episode: "1:1:1".into(),
        });
        // İlk durumda pause değişimi yok; birkaç saniye sonra 10 sn beklenir.
        assert_eq!(
            g.action_for(&snap(10.0, false, "1:1:1"), 1_000),
            SyncAction::None
        );
        assert_eq!(
            g.action_for(&snap(10.0, false, "1:1:1"), 11_000),
            SyncAction::Seek(20.0)
        );

        g.on_state(PlaybackState {
            generation: 1,
            position: 20.0,
            paused: true,
            rate: 1.0,
            host_ms: 11_000,
            episode: "1:1:1".into(),
        });
        assert_eq!(
            g.action_for(&snap(20.0, false, "1:1:1"), 11_100),
            SyncAction::Pause
        );

        g.on_state(PlaybackState {
            generation: 2,
            position: 20.0,
            paused: false,
            rate: 1.0,
            host_ms: 12_000,
            episode: "1:1:1".into(),
        });
        assert_eq!(
            g.action_for(&snap(20.0, true, "1:1:1"), 12_100),
            SyncAction::Play
        );
        // Nesil değişimi sonrası küçük kayma düzeltilmez.
        assert_eq!(
            g.action_for(&snap(20.0, false, "1:1:1"), 12_200),
            SyncAction::None
        );
    }

    #[test]
    fn guest_does_not_chase_small_drift() {
        let mut g = GuestSync::default();
        g.on_state(PlaybackState {
            generation: 0,
            position: 10.0,
            paused: false,
            rate: 1.0,
            host_ms: 1_000,
            episode: "1:1:1".into(),
        });
        assert_eq!(
            g.action_for(&snap(10.3, false, "1:1:1"), 1_000),
            SyncAction::None
        );
    }

    #[test]
    fn guest_uses_host_clock_offset() {
        let mut g = GuestSync::default();
        g.set_offset_ms(5_000);
        g.on_state(PlaybackState {
            generation: 0,
            position: 10.0,
            paused: false,
            rate: 1.0,
            host_ms: 10_000,
            episode: "1:1:1".into(),
        });
        // host_ms 10.000, offset 5.000 -> yerelde 5.000'de konum 10.
        assert_eq!(
            g.action_for(&snap(10.0, false, "1:1:1"), 5_000),
            SyncAction::None
        );
        // 4 sn sonra beklenen 14; yerel 10 -> 4 sn geride. Seek yerine
        // kısa bir hız düzeltmesiyle kapatılır.
        assert_eq!(
            g.action_for(&snap(10.0, false, "1:1:1"), 9_000),
            SyncAction::SetSpeed(1.1)
        );
    }

    #[test]
    fn host_seek_forces_one_seek_then_waits() {
        let mut g = GuestSync::default();
        g.on_state(PlaybackState {
            generation: 0,
            position: 10.0,
            paused: false,
            rate: 1.0,
            host_ms: 1_000,
            episode: "1:1:1".into(),
        });
        assert_eq!(
            g.action_for(&snap(10.0, false, "1:1:1"), 1_000),
            SyncAction::None
        );
        g.on_state(PlaybackState {
            generation: 1,
            position: 40.0,
            paused: false,
            rate: 1.0,
            host_ms: 5_000,
            episode: "1:1:1".into(),
        });
        assert_eq!(
            g.action_for(&snap(10.0, false, "1:1:1"), 5_000),
            SyncAction::Seek(40.0)
        );
        // Aynı nesilde 1,5 sn geride kalan heartbeat seek etmez; hızla kapatır.
        assert_eq!(
            g.action_for(&snap(42.5, false, "1:1:1"), 9_000),
            SyncAction::SetSpeed(1.1)
        );
        // Ama büyük kaymada yakalar.
        assert_eq!(
            g.action_for(&snap(30.0, false, "1:1:1"), 9_100),
            SyncAction::Seek(44.1)
        );
    }

    #[test]
    fn paused_host_seek_still_applies() {
        let mut g = GuestSync::default();
        g.on_state(PlaybackState {
            generation: 0,
            position: 10.0,
            paused: true,
            rate: 1.0,
            host_ms: 1_000,
            episode: "1:1:1".into(),
        });
        assert_eq!(
            g.action_for(&snap(5.0, false, "1:1:1"), 1_000),
            SyncAction::Pause
        );
        g.on_state(PlaybackState {
            generation: 1,
            position: 30.0,
            paused: true,
            rate: 1.0,
            host_ms: 2_000,
            episode: "1:1:1".into(),
        });
        assert_eq!(
            g.action_for(&snap(5.0, true, "1:1:1"), 2_100),
            SyncAction::Seek(30.0)
        );
    }

    #[test]
    fn guest_joining_while_host_plays_gets_play() {
        let mut g = GuestSync::default();
        g.on_state(PlaybackState {
            generation: 0,
            position: 10.0,
            paused: false,
            rate: 1.0,
            host_ms: 1_000,
            episode: "1:1:1".into(),
        });
        // Misafir load_url ile pause'da başlar; host oynuyorsa Play gelmeli.
        assert_eq!(
            g.action_for(&snap(0.0, true, "1:1:1"), 1_100),
            SyncAction::Play
        );
    }

    #[test]
    fn paused_guest_near_three_seconds_is_not_hard_seeked() {
        let mut g = GuestSync::default();
        g.on_state(PlaybackState {
            generation: 0,
            position: 10.0,
            paused: false,
            rate: 1.0,
            host_ms: 1_000,
            episode: "1:1:1".into(),
        });
        // 3 sn geride kalan pause'lu oyuncuya seek değil, önce Play.
        assert_eq!(
            g.action_for(&snap(7.0, true, "1:1:1"), 4_000),
            SyncAction::Play
        );
    }

    #[test]
    fn paused_guest_never_gets_hard_seek_while_host_plays() {
        let mut g = GuestSync::default();
        g.on_state(PlaybackState {
            generation: 0,
            position: 10.0,
            paused: false,
            rate: 1.0,
            host_ms: 1_000,
            episode: "1:1:1".into(),
        });
        for t in [1_100u64, 1_600, 2_100, 2_600, 3_100, 3_600, 4_100, 4_600] {
            let action = g.action_for(&snap(0.0, true, "1:1:1"), t);
            assert!(
                matches!(action, SyncAction::Play | SyncAction::None),
                "pause'lu misafire seek atılmamalı: {t}ms -> {action:?}"
            );
        }
    }

    #[test]
    fn stale_generation_is_ignored() {
        let mut g = GuestSync::default();
        g.on_state(PlaybackState {
            generation: 2,
            position: 100.0,
            paused: false,
            rate: 1.0,
            host_ms: 10_000,
            episode: "1:1:1".into(),
        });
        // Eski nesil daha yeni host_ms ile gelse bile kabul edilmemeli.
        g.on_state(PlaybackState {
            generation: 1,
            position: 10.0,
            paused: false,
            rate: 1.0,
            host_ms: 20_000,
            episode: "1:1:1".into(),
        });
        assert_eq!(
            g.action_for(&snap(100.0, false, "1:1:1"), 10_000),
            SyncAction::None
        );
    }

    #[test]
    fn guest_buffering_does_not_correct() {
        let mut g = GuestSync::default();
        g.on_state(PlaybackState {
            generation: 0,
            position: 10.0,
            paused: false,
            rate: 1.0,
            host_ms: 1_000,
            episode: "1:1:1".into(),
        });
        let mut s = snap(10.3, false, "1:1:1");
        s.buffering = true;
        assert_eq!(g.action_for(&s, 1_000), SyncAction::None);
    }
}
