use std::collections::HashMap;

/// VeilzonSubs yönlendiricisi soğuk açılışta normal embed host'larından
/// daha yavaş olabilir; kullanıcı ayarı daha büyükse onu yine koruruz.
pub const VEILZON_MIN_PATIENCE_SECS: u64 = 45;

#[derive(Clone, Debug, PartialEq)]
pub enum Source {
    Direct(String),
    Embed(String),
}

pub fn is_veilzon_direct(url: &str) -> bool {
    crate::veilzonsubs::is_direct_url(url)
}

/// Bir kaynağın açılması için beklenecek süre. Normal kaynaklarda kullanıcı
/// ayarı aynen geçerlidir; doğrudan VeilzonSubs URL'sinde en az 45 sn.
pub fn wait_secs_for_url(patience_secs: u64, url: &str) -> u64 {
    let base = patience_secs.max(10);
    if is_veilzon_direct(url) {
        base.max(VEILZON_MIN_PATIENCE_SECS)
    } else {
        base
    }
}

pub fn wait_secs_for(patience_secs: u64, source: Option<&Source>) -> u64 {
    match source {
        Some(Source::Direct(url)) => wait_secs_for_url(patience_secs, url),
        _ => patience_secs.max(10),
    }
}

/// Açılış zaman aşımı kararı. Kaynak yüklenmiş ama süre, pozisyon veya
/// video parametresi yoksa ölüdür; buffer/decode sürerken veya terminal
/// durumdaysa tekrar tetiklenmez.
#[allow(clippy::too_many_arguments)]
pub fn source_dead(
    elapsed: std::time::Duration,
    limit_secs: u64,
    source_loaded: bool,
    media_loaded: bool,
    resolving: bool,
    terminal_sent: bool,
    pos: f64,
    dur: f64,
    has_video: bool,
) -> bool {
    source_loaded
        && !media_loaded
        && !resolving
        && !terminal_sent
        && pos <= 0.0
        && dur <= 0.0
        && !has_video
        && elapsed.as_secs() >= limit_secs
}

/// İlk kare hazır mı? Bazı akışlarda duration 0 gelir; video parametresi
/// veya pozisyon ilerlemesi de hazır sayılır. mpv boşta ise önceki dosyadan
/// kalan duration/pozisyon bayat olabilir; bu yüzden `!idle` şart.
pub fn first_frame_ready(idle: bool, pos: f64, dur: f64, has_video: bool) -> bool {
    !idle && (dur > 0.0 || pos > 0.0 || has_video)
}

impl Source {
    pub fn hint_url(&self) -> &str {
        match self {
            Source::Direct(url) | Source::Embed(url) => url,
        }
    }
}

/// Aday URL'leri + embed yedekleri + API kalite etiketlerini tek sırada tutar.
#[derive(Clone, Debug)]
pub struct SourceQueue {
    pub sources: Vec<Source>,
    pub quality: Vec<Option<String>>,
    pub labels: Vec<String>,
    pub index: usize,
}

impl SourceQueue {
    pub fn new(
        candidates: &[String],
        fast_embeds: &[String],
        fallback_embeds: &[String],
        quality_map: &HashMap<String, String>,
        source_labels: &[String],
        fallback_labels: &[String],
    ) -> Self {
        let mut sources = Vec::with_capacity(candidates.len() + fallback_embeds.len());
        let mut quality = Vec::with_capacity(sources.capacity());
        let mut labels = Vec::with_capacity(sources.capacity());
        for (i, c) in candidates.iter().enumerate() {
            let emb = fast_embeds.get(i).cloned();
            quality.push(emb.as_ref().and_then(|e| quality_map.get(e).cloned()));
            labels.push(source_labels.get(i).cloned().unwrap_or_default());
            sources.push(Source::Direct(c.clone()));
        }
        for (i, e) in fallback_embeds.iter().enumerate() {
            quality.push(quality_map.get(e).cloned());
            labels.push(fallback_labels.get(i).cloned().unwrap_or_default());
            sources.push(Source::Embed(e.clone()));
        }
        Self {
            sources,
            quality,
            labels,
            index: 0,
        }
    }

    pub fn len(&self) -> usize {
        self.sources.len()
    }

    pub fn current(&self) -> Option<&Source> {
        self.sources.get(self.index)
    }

    pub fn current_quality(&self) -> Option<&str> {
        self.quality.get(self.index).and_then(|q| q.as_deref())
    }

    pub fn current_label(&self) -> Option<&str> {
        self.labels
            .get(self.index)
            .map(String::as_str)
            .filter(|s| !s.is_empty())
    }

    pub fn next_after_failure(&self) -> Option<usize> {
        let next = self.index + 1;
        (next < self.sources.len()).then_some(next)
    }
}

/// Kaynak değiştirirken konumu koru; 1 saniyenin altını baştan başlat.
pub fn resume_after_switch(pos: f64, _dur: f64) -> Option<f64> {
    (pos >= 1.0 && pos.is_finite()).then_some(pos)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn queue_prioritizes_direct_then_embed_fallbacks() {
        let q = SourceQueue::new(
            &["https://a/1.mp4".into()],
            &["https://fast/e1".into()],
            &["https://fallback/e2".into()],
            &HashMap::from([("https://fast/e1".into(), "1080p".into())]),
            &["Adonis Fansub".into()],
            &["Adonis Fansub".into()],
        );
        assert_eq!(q.len(), 2);
        assert_eq!(q.quality[0].as_deref(), Some("1080p"));
        assert_eq!(q.labels[1], "Adonis Fansub");
        assert_eq!(q.current_label(), Some("Adonis Fansub"));
        assert_eq!(q.next_after_failure(), Some(1));
        assert_eq!(q.current().map(Source::hint_url), Some("https://a/1.mp4"));
    }

    #[test]
    fn failover_preserves_position_not_zero() {
        assert_eq!(resume_after_switch(123.4, 1440.0), Some(123.4));
        assert_eq!(resume_after_switch(0.5, 1440.0), None);
        assert_eq!(resume_after_switch(-1.0, 1440.0), None);
    }

    #[test]
    fn normal_source_honors_user_patience() {
        assert_eq!(wait_secs_for_url(20, "https://cdn.example/v.mp4"), 20);
        assert_eq!(
            wait_secs_for(20, Some(&Source::Direct("https://x/v.mp4".into()))),
            20
        );
        assert_eq!(
            wait_secs_for(5, Some(&Source::Direct("https://x/v.mp4".into()))),
            10
        );
    }

    #[test]
    fn veilzon_direct_gets_longer_floor() {
        let url = "https://veilzonsubs.yasar-123-sevda.workers.dev/S2-01.mkv";
        assert!(is_veilzon_direct(url));
        assert_eq!(wait_secs_for_url(20, url), 45);
        assert_eq!(wait_secs_for_url(90, url), 90);
        assert!(!is_veilzon_direct("https://cdn.example/v.mp4"));
    }

    #[test]
    fn source_is_not_killed_before_patience_or_when_ready() {
        use std::time::Duration;
        let dead = |secs, loaded, media_loaded, resolving, terminal, pos, dur, has_video| {
            source_dead(
                Duration::from_secs(secs),
                20,
                loaded,
                media_loaded,
                resolving,
                terminal,
                pos,
                dur,
                has_video,
            )
        };
        // 8 sn eski kırpmaydı; 20 sn ayarında ölü sayılmamalı.
        assert!(!dead(8, true, false, false, false, 0.0, 0.0, false));
        // Süre doldu ve hiçbir medya sinyali yok -> ölü.
        assert!(dead(20, true, false, false, false, 0.0, 0.0, false));
        // Terminal olduysa tekrar tetiklenmemeli.
        assert!(!dead(60, true, false, false, true, 0.0, 0.0, false));
        // Durum mpv boşta olmasa bile sinyal yoksa süre dolunca ölü.
        assert!(dead(60, true, false, false, false, 0.0, 0.0, false));
        // Duration/pozisyon/video parametresi geldiyse öldürmemeli.
        assert!(!dead(60, true, false, false, false, 0.0, 12.0, false));
        assert!(!dead(60, true, false, false, false, 3.0, 0.0, false));
        assert!(!dead(60, true, false, false, false, 0.0, 0.0, true));
        // Embed çözülürken süre işlemez.
        assert!(!dead(60, true, false, true, false, 0.0, 0.0, false));
    }

    #[test]
    fn first_frame_ready_without_duration() {
        assert!(first_frame_ready(false, 0.1, 0.0, false));
        assert!(first_frame_ready(false, 0.0, 0.0, true));
        assert!(first_frame_ready(false, 0.0, 12.0, false));
        // mpv boşta: önceki dosyadan kalan duration hazır sayılmamalı.
        assert!(!first_frame_ready(true, 0.0, 12.0, false));
        assert!(!first_frame_ready(true, 0.0, 0.0, false));
    }
}
