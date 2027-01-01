//! AI komut paleti akışı ve eylem yürütücüleri.

use crate::api::{self, Episode, Title};
use crate::app::{App, Page};
use crate::assistant::{self, Reply, ToolCall};
use crate::download::DownloadStatus;
use crate::ui::assistant::Palette;
use glib::ControlFlow;
use serde_json::{json, Value};
use std::rc::Rc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};

fn arg_str<'a>(a: &'a Value, key: &str) -> Option<&'a str> {
    a.get(key)
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty())
}

fn arg_u64(a: &Value, key: &str) -> Option<u64> {
    a.get(key).and_then(|v| {
        v.as_u64()
            .or_else(|| v.as_i64().filter(|n| *n >= 0).map(|n| n as u64))
            .or_else(|| {
                v.as_f64()
                    .filter(|f| f.is_finite() && *f >= 0.0 && f.fract() == 0.0)
                    .map(|f| f as u64)
            })
            .or_else(|| v.as_str().and_then(|s| s.trim().parse::<u64>().ok()))
    })
}

fn parse_num(s: &str) -> Option<f64> {
    let t = s.trim().replace(',', ".");
    if t.contains(':') {
        let parts: Vec<&str> = t.split(':').collect();
        if parts.len() == 2 {
            let m: f64 = parts[0].trim().parse().ok()?;
            let sec: f64 = parts[1].trim().parse().ok()?;
            Some(m * 60.0 + sec)
        } else if parts.len() == 3 {
            let h: f64 = parts[0].trim().parse().ok()?;
            let m: f64 = parts[1].trim().parse().ok()?;
            let sec: f64 = parts[2].trim().parse().ok()?;
            Some(h * 3600.0 + m * 60.0 + sec)
        } else {
            None
        }
    } else {
        t.parse().ok()
    }
}

fn arg_f64(a: &Value, key: &str) -> Option<f64> {
    a.get(key).and_then(|v| {
        v.as_f64()
            .or_else(|| v.as_i64().map(|n| n as f64))
            .or_else(|| v.as_str().and_then(parse_num))
    })
}

fn arg_bool(a: &Value, key: &str) -> Option<bool> {
    a.get(key).and_then(|v| {
        v.as_bool().or_else(|| {
            v.as_str().map(|s| {
                matches!(
                    s.trim().to_lowercase().as_str(),
                    "true" | "1" | "evet" | "aç" | "ac" | "on" | "var"
                )
            })
        })
    })
}

fn value_bool(v: &Value) -> Option<bool> {
    v.as_bool().or_else(|| {
        v.as_i64().map(|n| n != 0).or_else(|| {
            v.as_str().map(|s| {
                matches!(
                    s.trim().to_lowercase().as_str(),
                    "true" | "1" | "evet" | "aç" | "ac" | "on" | "var" | "aktif"
                )
            })
        })
    })
}

fn value_num(v: &Value) -> Option<f64> {
    v.as_f64()
        .or_else(|| v.as_i64().map(|n| n as f64))
        .or_else(|| v.as_str().and_then(parse_num))
}

fn norm(s: &str) -> String {
    s.trim().to_lowercase()
}

fn title_matches(name: &str, query: &str) -> bool {
    let n = norm(name);
    let q = norm(query);
    !q.is_empty() && (n == q || n.contains(&q) || (n.len() >= 3 && q.contains(&n)))
}

fn pick_best_title(list: &[Title], query: &str) -> Option<Title> {
    if list.is_empty() {
        return None;
    }
    let q = norm(query);
    list.iter()
        .find(|t| norm(&t.name) == q)
        .or_else(|| {
            list.iter()
                .find(|t| norm(&t.name).contains(&q) || q.contains(&norm(&t.name)))
        })
        .or_else(|| list.first())
        .cloned()
}

impl App {
    pub(crate) fn open_assistant_palette(&self) {
        crate::assistant::warm_connection();
        if let Some(p) = self.assistant_palette.borrow().clone() {
            if p.is_open() {
                p.present();
                return;
            }
        }
        let palette = Rc::new(Palette::new(&self.window));
        let weak = self.self_weak.borrow().clone();
        let pw = Rc::downgrade(&palette);
        palette.connect_submit(move |cmd| {
            if let Some(app) = weak.as_ref().and_then(|w| w.upgrade()) {
                if let Some(p) = pw.upgrade() {
                    app.assistant_submit(&p, cmd);
                }
            }
        });
        *self.assistant_palette.borrow_mut() = Some(palette.clone());
        palette.present();
        let s = self.settings.borrow();
        if !s.assistant_enabled {
            palette.show_error("Asistan kapalı");
        } else if s.assistant_api_key.trim().is_empty() {
            palette.show_error("API anahtarı gerekli");
        }
    }

    fn assistant_report(&self, msg: &str) {
        self.ops
            .error("Komut", msg, std::time::Duration::from_secs(4));
    }

    fn assistant_submit(&self, palette: &Rc<Palette>, command: String) {
        let (enabled, key) = {
            let s = self.settings.borrow();
            (s.assistant_enabled, s.assistant_api_key.clone())
        };
        if !enabled {
            palette.show_error("Asistan kapalı");
            return;
        }
        if key.trim().is_empty() {
            palette.show_error("API anahtarı gerekli");
            return;
        }
        if let Some(old) = self.assistant_cancel.borrow_mut().take() {
            old.store(true, Ordering::Relaxed);
        }
        let cancel = Arc::new(AtomicBool::new(false));
        *self.assistant_cancel.borrow_mut() = Some(cancel.clone());
        let gen = self.assistant_gen.get().wrapping_add(1);
        self.assistant_gen.set(gen);
        palette.set_loading();
        let context = self.assistant_context();
        let origin_command = command.clone();
        let started = Instant::now();
        let (tx, rx) = std::sync::mpsc::channel::<assistant::StreamEvent>();
        let cancel_worker = cancel.clone();
        std::thread::spawn(move || {
            assistant::request_stream(&key, &command, &context, tx, cancel_worker);
        });
        let this = self.clone_ref();
        let pw = Rc::downgrade(palette);
        let cancel_poll = cancel.clone();
        let mut first_token = false;
        glib::timeout_add_local(Duration::from_millis(25), move || {
            if this.assistant_gen.get() != gen {
                cancel_poll.store(true, Ordering::Relaxed);
                return ControlFlow::Break;
            }
            let Some(p) = pw.upgrade() else {
                cancel_poll.store(true, Ordering::Relaxed);
                return ControlFlow::Break;
            };
            if !p.is_open() {
                cancel_poll.store(true, Ordering::Relaxed);
                return ControlFlow::Break;
            }
            let mut finished = false;
            loop {
                match rx.try_recv() {
                    Ok(assistant::StreamEvent::Delta(delta)) => {
                        if !first_token {
                            first_token = true;
                            eprintln!("[ASSISTANT] ilk_token_ms={}", started.elapsed().as_millis());
                        }
                        p.append_stream_delta(&delta);
                    }
                    Ok(assistant::StreamEvent::Done(reply)) => {
                        eprintln!("[ASSISTANT] toplam_ms={}", started.elapsed().as_millis());
                        match reply {
                            Reply::Text(text) => {
                                if !p.has_stream_text() {
                                    p.show_text(&text);
                                }
                            }
                            Reply::Calls(calls) => {
                                this.assistant_run_calls(&p, calls, Some(origin_command.clone()));
                            }
                        }
                        finished = true;
                        break;
                    }
                    Ok(assistant::StreamEvent::Error(e)) => {
                        eprintln!(
                            "[ASSISTANT] hata_ms={} mesaj={}",
                            started.elapsed().as_millis(),
                            e
                        );
                        p.show_error(&e);
                        finished = true;
                        break;
                    }
                    Err(std::sync::mpsc::TryRecvError::Empty) => break,
                    Err(std::sync::mpsc::TryRecvError::Disconnected) => {
                        p.show_error("İstek başarısız");
                        finished = true;
                        break;
                    }
                }
            }
            if finished {
                ControlFlow::Break
            } else {
                ControlFlow::Continue
            }
        });
    }

    fn assistant_run_calls(
        &self,
        palette: &Rc<Palette>,
        calls: Vec<ToolCall>,
        origin: Option<String>,
    ) {
        let Some(first) = calls.first().cloned() else {
            palette.show_error("İşlem anlaşılamadı");
            return;
        };
        if first.name == "clarify" {
            let a = &first.arguments;
            let question = arg_str(a, "question").unwrap_or("Hangisi?").to_string();
            let options: Vec<String> = a
                .get("options")
                .and_then(Value::as_array)
                .map(|arr| {
                    arr.iter()
                        .filter_map(|v| {
                            v.as_str()
                                .map(str::trim)
                                .filter(|s| !s.is_empty())
                                .map(String::from)
                        })
                        .collect()
                })
                .unwrap_or_default();
            if options.is_empty() {
                palette.show_error("İşlem anlaşılamadı");
                return;
            }
            let pw = Rc::downgrade(palette);
            let this = self.clone_ref();
            let base = origin.unwrap_or_default();
            palette.show_options(&question, &options, move |choice| {
                if let Some(p) = pw.upgrade() {
                    let text = if base.trim().is_empty() {
                        choice
                    } else {
                        format!("{} — seçim: {}", base, choice)
                    };
                    this.assistant_submit(&p, text);
                }
            });
            return;
        }
        let rest = calls[1..].to_vec();
        if assistant::is_destructive(&first) {
            let summary = assistant::summarize_call(&first);
            let label = match first.name.as_str() {
                "delete_download" => "Sil",
                "download_episode" => "İndir",
                "set_setting" => "Uygula",
                _ => "Onayla",
            };
            let destructive = first.name == "delete_download";
            let this = self.clone_ref();
            let pw = Rc::downgrade(palette);
            let first_c = first.clone();
            let origin_c = origin.clone();
            palette.show_confirm(&summary, label, destructive, move || {
                if let Err(e) = this.assistant_execute(&first_c) {
                    this.assistant_report(&e);
                }
                if let Some(p) = pw.upgrade() {
                    if rest.is_empty() {
                        p.close();
                    } else {
                        this.assistant_run_calls(&p, rest.clone(), origin_c.clone());
                    }
                }
            });
            return;
        }
        if let Err(e) = self.assistant_execute(&first) {
            palette.show_error(&e);
            return;
        }
        if rest.is_empty() {
            palette.close();
        } else {
            self.assistant_run_calls(palette, rest, origin);
        }
    }

    fn assistant_execute(&self, call: &ToolCall) -> Result<(), String> {
        match call.name.as_str() {
            "play_episode" => self.assistant_play(call),
            "player_control" => self.assistant_player_control(call),
            "search" => self.assistant_search(call),
            "open_page" => {
                let page = arg_str(&call.arguments, "page").unwrap_or("");
                self.assistant_open_page(page)
            }
            "follow" => self.assistant_follow(call),
            "favorite" => self.assistant_favorite(call),
            "download_episode" => self.assistant_download(call),
            "download_control" => self.assistant_download_control(call),
            "delete_download" => self.assistant_delete_download(call),
            "set_setting" => self.assistant_set_setting(call),
            _ => Err("İşlem anlaşılamadı".to_string()),
        }
    }

    fn assistant_current_title(&self) -> Option<Title> {
        for p in self.page_history.borrow().iter().rev() {
            match p {
                Page::Episodes { title, .. }
                | Page::Movie { title, .. }
                | Page::Player { title, .. } => return Some(title.clone()),
                _ => {}
            }
        }
        None
    }

    fn assistant_current_episode(&self) -> Option<(Title, Episode)> {
        for p in self.page_history.borrow().iter().rev() {
            if let Page::Player { title, ep } = p {
                return Some((title.clone(), ep.clone()));
            }
        }
        None
    }

    fn assistant_eps_for(&self, title_id: u64) -> Option<Vec<Episode>> {
        for p in self.page_history.borrow().iter().rev() {
            match p {
                Page::Episodes { title, eps } | Page::Movie { title, eps }
                    if title.id == title_id =>
                {
                    return Some(eps.clone());
                }
                _ => {}
            }
        }
        None
    }

    pub(crate) fn assistant_context(&self) -> Value {
        let mut ctx = json!({});
        let page = self.page_history.borrow().last().cloned();
        let (page_name, mut title_ctx, mut ep_ctx) = match &page {
            Some(Page::Home) => ("home", None, None),
            Some(Page::Favs) => ("favorites", None, None),
            Some(Page::Marathon) => ("marathon", None, None),
            Some(Page::History) => ("history", None, None),
            Some(Page::Stats) => ("stats", None, None),
            Some(Page::Settings) => ("settings", None, None),
            Some(Page::Search) => ("search", None, None),
            Some(Page::Downloads) => ("downloads", None, None),
            Some(Page::Kesfet) => ("discover", None, None),
            Some(Page::Calendar) => ("calendar", None, None),
            Some(Page::News) => ("news", None, None),
            Some(Page::Episodes { title, .. }) => (
                "episodes",
                Some(json!({"name": title.name, "id": title.id, "movie": title.is_movie()})),
                None,
            ),
            Some(Page::Movie { title, .. }) => (
                "movie",
                Some(json!({"name": title.name, "id": title.id, "movie": true})),
                None,
            ),
            Some(Page::Player { title, ep }) => (
                "player",
                Some(json!({"name": title.name, "id": title.id, "movie": title.is_movie()})),
                Some(json!({"season": ep.season, "episode": ep.episode})),
            ),
            Some(Page::Account) => ("account", None, None),
            _ => ("unknown", None, None),
        };
        ctx["page"] = json!(page_name);
        if let Some(p) = self.player.borrow().as_ref() {
            let snap = p.assistant_snapshot();
            ctx["player"] = json!({
                "title": snap.title,
                "season": snap.season,
                "episode": snap.episode,
                "paused": snap.paused,
                "position": (snap.position * 10.0).round() / 10.0,
                "duration": (snap.duration * 10.0).round() / 10.0,
                "volume": snap.volume.round(),
                "muted": snap.muted,
                "song": snap.song,
            });
            if title_ctx.is_none() {
                title_ctx = Some(json!({"name": snap.title, "movie": false}));
            }
            if ep_ctx.is_none() {
                ep_ctx = Some(json!({"season": snap.season, "episode": snap.episode}));
            }
        }
        if let Some(t) = title_ctx {
            ctx["title"] = t;
        }
        if let Some(e) = ep_ctx {
            ctx["episode"] = e;
        }
        let downloads: Vec<Value> = self
            .dl_manager
            .snapshot()
            .into_iter()
            .take(6)
            .map(|r| {
                let status = match r.status {
                    DownloadStatus::Queued => "queued",
                    DownloadStatus::Downloading => "downloading",
                    DownloadStatus::Paused => "paused",
                    DownloadStatus::Done => "done",
                    DownloadStatus::Error(_) => "error",
                };
                json!({
                    "title": r.title,
                    "season": r.season,
                    "episode": r.episode,
                    "status": status,
                    "have": r.have,
                    "total": r.total,
                })
            })
            .collect();
        if !downloads.is_empty() {
            ctx["downloads"] = json!(downloads);
        }
        let st = self.client.load_state();
        let history: Vec<Value> = st
            .history
            .iter()
            .take(3)
            .map(|h| json!({"title": h.title.name, "season": h.episode.season, "episode": h.episode.episode}))
            .collect();
        let favorites: Vec<String> = st.saved.iter().take(5).map(|t| t.name.clone()).collect();
        let follows: Vec<String> = crate::follow_store::load_follows()
            .items
            .into_iter()
            .take(5)
            .map(|f| f.name)
            .collect();
        if !history.is_empty() {
            ctx["history"] = json!(history);
        }
        if !favorites.is_empty() {
            ctx["favorites"] = json!(favorites);
        }
        if !follows.is_empty() {
            ctx["follows"] = json!(follows);
        }
        {
            let s = self.settings.borrow();
            ctx["settings"] = json!({
                "auto_next": s.auto_next,
                "auto_skip_outro": s.auto_skip_outro,
                "embedded_skip_button": s.embedded_skip_button,
                "embedded_song_card": s.embedded_song_card,
                "show_intro_hint": s.show_intro_hint,
                "show_music_hint": s.show_music_hint,
                "theme": s.theme,
                "max_parallel_downloads": s.max_parallel_downloads,
            });
        }
        ctx
    }

    fn assistant_async<T, F, C>(&self, work: F, done: C)
    where
        T: Send + 'static,
        F: FnOnce() -> T + Send + 'static,
        C: FnOnce(&App, T) + 'static,
    {
        let (tx, rx) = std::sync::mpsc::channel();
        std::thread::spawn(move || {
            let _ = tx.send(work());
        });
        let this = self.clone_ref();
        let mut done = Some(done);
        glib::timeout_add_local(Duration::from_millis(30), move || match rx.try_recv() {
            Ok(v) => {
                if let Some(d) = done.take() {
                    d(&this, v);
                }
                ControlFlow::Break
            }
            Err(std::sync::mpsc::TryRecvError::Empty) => ControlFlow::Continue,
            Err(std::sync::mpsc::TryRecvError::Disconnected) => ControlFlow::Break,
        });
    }

    fn assistant_play(&self, call: &ToolCall) -> Result<(), String> {
        let a = &call.arguments;
        let title_q = arg_str(a, "title").map(String::from);
        let mut season = arg_u64(a, "season");
        let mut episode = arg_u64(a, "episode");
        let local = arg_bool(a, "local").unwrap_or(false);
        let source = arg_str(a, "source").map(String::from);
        let quality = arg_str(a, "quality").map(|s| s.to_lowercase());
        let current_ep = self.assistant_current_episode();

        // Başlık ve bölüm yok: kaldığı yerden devam (geçmişin en yenisi).
        if source.is_none()
            && quality.is_none()
            && title_q.is_none()
            && season.is_none()
            && episode.is_none()
        {
            let st = self.client.load_state();
            let Some(h) = st.history.first().cloned() else {
                return Err("Geçmiş boş".to_string());
            };
            self.play(&h.title, &h.episode);
            return Ok(());
        }

        let current = self.assistant_current_title();
        let use_current = match title_q.as_deref() {
            Some(q) => current
                .as_ref()
                .map(|t| title_matches(&t.name, q))
                .unwrap_or(false),
            None => current.is_some(),
        };
        if use_current {
            let Some(title) = current else {
                return Err("Hangi seri?".to_string());
            };
            if let Some((ct, ce)) = current_ep.as_ref() {
                if ct.id == title.id && episode.is_none() && (source.is_some() || quality.is_some())
                {
                    season = Some(ce.season);
                    episode = Some(ce.episode);
                }
            }
            let eps = self.assistant_eps_for(title.id);
            return self
                .assistant_continue_play(title, eps, season, episode, local, source, quality);
        }
        let Some(q) = title_q else {
            return Err("Hangi seri?".to_string());
        };
        let client = self.client.clone();
        self.assistant_async(
            move || -> Result<(Title, Vec<Episode>), String> {
                let list = client.search(&q)?;
                let pick =
                    pick_best_title(&list, &q).ok_or_else(|| "Seri bulunamadı".to_string())?;
                let enriched = client.enrich_title(&pick);
                let eps = client.episodes(&enriched)?;
                Ok((enriched, eps))
            },
            move |app, res| match res {
                Ok((title, eps)) => {
                    if let Err(e) = app.assistant_continue_play(
                        title,
                        Some(eps),
                        season,
                        episode,
                        local,
                        source,
                        quality,
                    ) {
                        app.assistant_report(&e);
                    }
                }
                Err(e) => app.assistant_report(&e),
            },
        );
        Ok(())
    }

    fn assistant_continue_play(
        &self,
        title: Title,
        eps: Option<Vec<Episode>>,
        season: Option<u64>,
        episode: Option<u64>,
        local: bool,
        source: Option<String>,
        quality: Option<String>,
    ) -> Result<(), String> {
        let Some(ep_no) = episode else {
            self.open_episodes(title);
            return Ok(());
        };
        if title.is_movie() {
            let ep = Episode {
                season: 1,
                episode: 1,
                name: title.name.clone(),
            };
            return self.assistant_play_selected(&title, ep, local, source, quality);
        }
        if let Some(eps) = eps {
            return self
                .assistant_play_from_eps(&title, &eps, season, ep_no, local, source, quality);
        }
        let client = self.client.clone();
        let title_w = title.clone();
        let title_d = title.clone();
        self.assistant_async(
            move || -> Result<Vec<Episode>, String> {
                let enriched = client.enrich_title(&title_w);
                client.episodes(&enriched)
            },
            move |app, res| match res {
                Ok(eps) => {
                    if let Err(e) = app.assistant_play_from_eps(
                        &title_d, &eps, season, ep_no, local, source, quality,
                    ) {
                        app.assistant_report(&e);
                    }
                }
                Err(e) => app.assistant_report(&e),
            },
        );
        Ok(())
    }

    fn assistant_play_from_eps(
        &self,
        title: &Title,
        eps: &[Episode],
        season: Option<u64>,
        episode: u64,
        local: bool,
        source: Option<String>,
        quality: Option<String>,
    ) -> Result<(), String> {
        let target = if let Some(se) = season {
            eps.iter().find(|e| e.season == se && e.episode == episode)
        } else {
            eps.iter()
                .find(|e| e.season == 1 && e.episode == episode)
                .or_else(|| eps.iter().find(|e| e.episode == episode))
        }
        .cloned()
        .ok_or_else(|| "Bölüm bulunamadı".to_string())?;
        self.assistant_play_selected(title, target, local, source, quality)
    }

    fn assistant_play_selected(
        &self,
        title: &Title,
        ep: Episode,
        local: bool,
        source: Option<String>,
        quality: Option<String>,
    ) -> Result<(), String> {
        if local {
            let rec = crate::local_playback::find_for_episode(
                &self.dl_manager.snapshot(),
                title.id,
                &title.name,
                ep.season,
                ep.episode,
            )
            .ok_or_else(|| "İndirilmiş dosya yok".to_string())?;
            self.play_local(&rec);
            return Ok(());
        }
        let Some(wanted) = source
            .map(|s| s.trim().to_lowercase())
            .filter(|s| !s.is_empty())
        else {
            if let Some(q) = quality {
                if matches!(q.as_str(), "best" | "auto" | "en iyi") {
                    self.play(title, &ep);
                    return Ok(());
                }
                return self.assistant_play_with_quality(title, &ep, &q);
            }
            self.play(title, &ep);
            return Ok(());
        };
        let client = self.client.clone();
        let title_w = title.clone();
        let ep_w = ep.clone();
        let title_d = title.clone();
        let ep_d = ep.clone();
        self.assistant_async(
            move || -> Result<Vec<api::FansubInfo>, String> {
                let enriched = client.enrich_title(&title_w);
                let mut list = client
                    .list_fansubs(enriched.id, ep_w.episode, ep_w.season)
                    .unwrap_or_default();
                crate::veilzonsubs::attach_for_episode(&mut list, &enriched, &ep_w, true);
                Ok(list)
            },
            move |app, res| match res {
                Ok(list) => {
                    let chosen = if matches!(
                        wanted.as_str(),
                        "diğer"
                            | "diger"
                            | "başka"
                            | "baska"
                            | "other"
                            | "diğer kaynak"
                            | "diger kaynak"
                    ) {
                        list.iter()
                            .find(|f| !crate::veilzonsubs::is_client_source(f))
                            .or_else(|| list.get(1))
                            .cloned()
                    } else if wanted.contains("veilzon") {
                        list.iter()
                            .find(|f| crate::veilzonsubs::is_client_source(f))
                            .cloned()
                    } else {
                        list.iter()
                            .find(|f| {
                                let n = f.name.to_lowercase();
                                n.contains(&wanted) || wanted.contains(&n)
                            })
                            .cloned()
                    };
                    let Some(chosen) = chosen else {
                        app.assistant_report("Kaynak bulunamadı");
                        return;
                    };
                    let rest: Vec<api::FansubInfo> = list
                        .iter()
                        .filter(|f| f.template_id != chosen.template_id)
                        .cloned()
                        .collect();
                    app.play_with_fansub_inner(&title_d, &ep_d, &chosen, rest, None);
                }
                Err(e) => app.assistant_report(&e),
            },
        );
        Ok(())
    }

    fn assistant_play_with_quality(
        &self,
        title: &Title,
        ep: &Episode,
        wanted: &str,
    ) -> Result<(), String> {
        let wanted = wanted.trim().to_lowercase();
        let client = self.client.clone();
        let title_w = title.clone();
        let ep_w = ep.clone();
        let title_d = title.clone();
        let ep_d = ep.clone();
        let default_template = self.settings.borrow().default_fansub_template;
        self.assistant_async(
            move || -> Result<(Vec<api::FansubInfo>, api::FansubInfo, Option<crate::play_quality::PlayQuality>), String> {
                let enriched = client.enrich_title(&title_w);
                let mut list = client
                    .list_fansubs(enriched.id, ep_w.episode, ep_w.season)
                    .unwrap_or_default();
                crate::veilzonsubs::attach_for_episode(
                    &mut list,
                    &enriched,
                    &ep_w,
                    matches!(wanted.as_str(), "1080p" | "best"),
                );
                let fs = default_template
                    .and_then(|tpl| list.iter().find(|f| f.template_id == tpl).cloned())
                    .or_else(|| list.first().cloned())
                    .ok_or_else(|| "Kaynak bulunamadı".to_string())?;
                let pq = if fs.template_id == crate::veilzonsubs::TEMPLATE_ID {
                    None
                } else {
                    let quals = crate::play_quality::available_play_qualities(&client, &fs.mirrors)
                        .map_err(|_| "Kalite bulunamadı".to_string())?;
                    let pick = quals
                        .iter()
                        .find(|q| q.label.eq_ignore_ascii_case(&wanted))
                        .or_else(|| {
                            quals.iter().find(|q| {
                                q.label.to_lowercase().starts_with(wanted.trim_end_matches('p'))
                            })
                        })
                        .cloned()
                        .ok_or_else(|| "Kalite bulunamadı".to_string())?;
                    Some(pick)
                };
                Ok((list, fs, pq))
            },
            move |app, res| match res {
                Ok((list, fs, pq)) => {
                    let rest: Vec<api::FansubInfo> = list
                        .iter()
                        .filter(|f| f.template_id != fs.template_id)
                        .cloned()
                        .collect();
                    app.play_with_fansub_inner(&title_d, &ep_d, &fs, rest, pq);
                }
                Err(e) => app.assistant_report(&e),
            },
        );
        Ok(())
    }

    fn assistant_player_control(&self, call: &ToolCall) -> Result<(), String> {
        let a = &call.arguments;
        let action = arg_str(a, "action").ok_or_else(|| "İşlem anlaşılamadı".to_string())?;
        if action == "next" || action == "previous" {
            let (title, ep) = self
                .assistant_current_episode()
                .ok_or_else(|| "Oynatıcı açık değil".to_string())?;
            self.request_neighbor(&title, &ep, if action == "next" { 1 } else { -1 });
            return Ok(());
        }
        let p = self.player.borrow();
        let Some(player) = p.as_ref() else {
            return Err("Oynatıcı açık değil".to_string());
        };
        match action {
            "pause" => player.assistant_pause(true),
            "resume" => player.assistant_pause(false),
            "toggle" => {
                let paused = player.assistant_snapshot().paused;
                player.assistant_pause(!paused);
            }
            "restart" => player.assistant_seek_abs(0.0),
            "seek_forward" => {
                let s = arg_f64(a, "seconds")
                    .or_else(|| arg_f64(a, "value"))
                    .unwrap_or(10.0);
                player.assistant_seek_rel(s.abs());
            }
            "seek_backward" => {
                let s = arg_f64(a, "seconds")
                    .or_else(|| arg_f64(a, "value"))
                    .unwrap_or(10.0);
                player.assistant_seek_rel(-s.abs());
            }
            "seek_to" => {
                let s = arg_f64(a, "value")
                    .or_else(|| arg_f64(a, "seconds"))
                    .unwrap_or(0.0);
                player.assistant_seek_abs(s.max(0.0));
            }
            "volume_set" => {
                let v = arg_f64(a, "value")
                    .or_else(|| arg_f64(a, "percent"))
                    .unwrap_or(50.0);
                player.assistant_set_volume(v);
            }
            "volume_up" => {
                let d = arg_f64(a, "value").unwrap_or(5.0).abs();
                let cur = player.assistant_snapshot().volume;
                player.assistant_set_volume(cur + d);
            }
            "volume_down" => {
                let d = arg_f64(a, "value").unwrap_or(5.0).abs();
                let cur = player.assistant_snapshot().volume;
                player.assistant_set_volume(cur - d);
            }
            "mute" => player.assistant_set_mute(true),
            "unmute" => player.assistant_set_mute(false),
            "toggle_mute" => player.assistant_toggle_mute(),
            "fullscreen_on" => player.assistant_set_fullscreen(Some(true)),
            "fullscreen_off" => player.assistant_set_fullscreen(Some(false)),
            "toggle_fullscreen" => player.assistant_set_fullscreen(None),
            _ => return Err("İşlem anlaşılamadı".to_string()),
        }
        Ok(())
    }

    fn assistant_search(&self, call: &ToolCall) -> Result<(), String> {
        let a = &call.arguments;
        let q = arg_str(a, "query").map(String::from);
        let genre = arg_str(a, "genre").map(String::from);
        let year = arg_u64(a, "year");
        let min_rating = arg_f64(a, "min_rating");
        let sort = arg_str(a, "sort").unwrap_or("relevance").to_string();
        let client = self.client.clone();
        self.assistant_async(
            move || -> Result<Vec<Title>, String> {
                let mut list = match q.as_deref() {
                    Some(q) => client.search(q)?,
                    None => {
                        let f = api::DiscoverFilter {
                            genres: genre.clone().into_iter().collect(),
                            page: 1,
                            ..Default::default()
                        };
                        client.discover(&f)?.0
                    }
                };
                if let Some(g) = genre.map(|s| s.to_lowercase()) {
                    list.retain(|t| {
                        t.genres
                            .as_ref()
                            .map(|gs| {
                                gs.iter().any(|x| {
                                    let xl = x.to_lowercase();
                                    xl.contains(&g) || g.contains(&xl)
                                })
                            })
                            .unwrap_or(false)
                    });
                }
                if let Some(y) = year {
                    list.retain(|t| t.year == Some(y as i64));
                }
                if let Some(mr) = min_rating {
                    list.retain(|t| t.rating.unwrap_or(0.0) >= mr);
                }
                match sort.as_str() {
                    "rating" => list.sort_by(|a, b| {
                        b.rating
                            .unwrap_or(0.0)
                            .partial_cmp(&a.rating.unwrap_or(0.0))
                            .unwrap_or(std::cmp::Ordering::Equal)
                    }),
                    "newest" => list.sort_by(|a, b| b.year.unwrap_or(0).cmp(&a.year.unwrap_or(0))),
                    _ => {}
                }
                Ok(list)
            },
            move |app, res| match res {
                Ok(list) => app.show_search_results(list),
                Err(e) => app.assistant_report(&e),
            },
        );
        Ok(())
    }

    fn assistant_open_page(&self, page: &str) -> Result<(), String> {
        let page = match page {
            "home" => Page::Home,
            "search" => Page::Search,
            "favorites" => Page::Favs,
            "marathon" => Page::Marathon,
            "history" => Page::History,
            "stats" => Page::Stats,
            "settings" => Page::Settings,
            "downloads" => Page::Downloads,
            "discover" => Page::Kesfet,
            "calendar" => Page::Calendar,
            "news" => Page::News,
            _ => return Err("Sayfa bulunamadı".to_string()),
        };
        {
            let mut st = self.page_history.borrow_mut();
            crate::app::push_page_history(&mut st, page.clone());
        }
        self.show_page(&page);
        Ok(())
    }

    fn assistant_title_then<F>(&self, query: Option<String>, done: F) -> Result<(), String>
    where
        F: FnOnce(&App, Title) + 'static,
    {
        let current = self.assistant_current_title();
        if let Some(q) = query.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
            if let Some(t) = current.as_ref().filter(|t| title_matches(&t.name, q)) {
                done(self, t.clone());
                return Ok(());
            }
            let q = q.to_string();
            let client = self.client.clone();
            self.assistant_async(
                move || -> Result<Title, String> {
                    let list = client.search(&q)?;
                    pick_best_title(&list, &q).ok_or_else(|| "Seri bulunamadı".to_string())
                },
                move |app, res| match res {
                    Ok(t) => done(app, t),
                    Err(e) => app.assistant_report(&e),
                },
            );
            Ok(())
        } else if let Some(t) = current {
            done(self, t);
            Ok(())
        } else {
            Err("Hangi seri?".to_string())
        }
    }

    fn assistant_favorite(&self, call: &ToolCall) -> Result<(), String> {
        let a = &call.arguments;
        let action = arg_str(a, "action").ok_or_else(|| "İşlem anlaşılamadı".to_string())?;
        if action == "open" {
            return self.assistant_open_page("favorites");
        }
        let title_q = arg_str(a, "title").map(String::from);
        let action = action.to_string();
        self.assistant_title_then(title_q, move |app, title| {
            let saved = app.client.is_saved(title.id);
            match action.as_str() {
                "add" => {
                    if saved {
                        app.ops
                            .info("Favoriler", "Zaten favoride", Duration::from_secs(2));
                    } else {
                        app.client.toggle_saved(&title);
                        app.ops
                            .info("Favoriye eklendi", &title.name, Duration::from_secs(2));
                    }
                }
                "remove" => {
                    if saved {
                        app.client.toggle_saved(&title);
                        app.ops
                            .info("Favoriden çıkarıldı", &title.name, Duration::from_secs(2));
                    } else {
                        app.ops
                            .info("Favoriler", "Favoride değil", Duration::from_secs(2));
                    }
                }
                _ => app.assistant_report("İşlem anlaşılamadı"),
            }
        })
    }

    fn assistant_follow(&self, call: &ToolCall) -> Result<(), String> {
        let a = &call.arguments;
        let action = arg_str(a, "action").ok_or_else(|| "İşlem anlaşılamadı".to_string())?;
        if action == "check_new" {
            let follows = crate::follow_store::load_follows();
            if follows.items.is_empty() {
                self.ops.info(
                    "Takip listesi boş",
                    "Takvimden bir yapımı takibe al.",
                    Duration::from_secs(3),
                );
                return Ok(());
            }
            self.follow_last_fetch.set(crate::follow_store::now_secs());
            self.fetch_follow_episodes_background(true);
            return Ok(());
        }
        let title_q = arg_str(a, "title").map(String::from);
        let action = action.to_string();
        self.assistant_title_then(title_q, move |app, title| {
            let following = crate::follow_store::is_followed(title.id);
            match action.as_str() {
                "add" => {
                    if following {
                        app.ops
                            .info("Takip", "Zaten takipte", Duration::from_secs(2));
                    } else {
                        crate::follow_store::toggle_follow(crate::follow_store::FollowedTitle {
                            title_id: title.id,
                            name: title.name.clone(),
                            poster: title.poster.clone(),
                            title_type: title.title_type.clone(),
                            notify: true,
                            added_at: crate::follow_store::now_secs(),
                            season_count: title.season_count.map(|s| s.max(0) as u64),
                        });
                        app.ops
                            .info("Takibe eklendi", &title.name, Duration::from_secs(2));
                    }
                }
                "remove" => {
                    if following {
                        crate::follow_store::toggle_follow(crate::follow_store::FollowedTitle {
                            title_id: title.id,
                            name: title.name.clone(),
                            poster: title.poster.clone(),
                            title_type: title.title_type.clone(),
                            notify: true,
                            added_at: crate::follow_store::now_secs(),
                            season_count: title.season_count.map(|s| s.max(0) as u64),
                        });
                        app.ops
                            .info("Takipten çıkarıldı", &title.name, Duration::from_secs(2));
                    } else {
                        app.ops
                            .info("Takip", "Takipte değil", Duration::from_secs(2));
                    }
                }
                _ => app.assistant_report("İşlem anlaşılamadı"),
            }
        })
    }

    fn assistant_download(&self, call: &ToolCall) -> Result<(), String> {
        let a = &call.arguments;
        let title_q = arg_str(a, "title").map(String::from);
        let season = arg_u64(a, "season");
        let episode = arg_u64(a, "episode");
        let episode_from = arg_u64(a, "episode_from");
        let episode_to = arg_u64(a, "episode_to");
        let all_season = arg_bool(a, "all_season").unwrap_or(false);
        let quality = match arg_str(a, "quality").unwrap_or("best") {
            "1080p" => "1080p",
            "720p" => "720p",
            "480p" => "480p",
            _ => "best",
        }
        .to_string();
        let current_ep = self.assistant_current_episode();

        let current = self.assistant_current_title();
        let use_current = match title_q.as_deref() {
            Some(q) => current
                .as_ref()
                .map(|t| title_matches(&t.name, q))
                .unwrap_or(false),
            None => current.is_some(),
        };

        let apply = move |app: &App, title: Title, eps: Vec<Episode>| {
            let selected: Vec<Episode> = if title.is_movie() {
                Vec::new()
            } else if all_season {
                let se = season
                    .or_else(|| current_ep.as_ref().map(|(_, e)| e.season))
                    .unwrap_or(1);
                eps.iter().filter(|e| e.season == se).cloned().collect()
            } else if episode_from.is_some() || episode_to.is_some() {
                let f = episode_from.unwrap_or(1);
                let t = episode_to.unwrap_or(u64::MAX);
                let se = season.unwrap_or(1);
                eps.iter()
                    .filter(|e| e.season == se && e.episode >= f && e.episode <= t)
                    .cloned()
                    .collect()
            } else if let Some(ep) = episode {
                eps.iter()
                    .find(|e| match season {
                        Some(se) => e.season == se && e.episode == ep,
                        None => {
                            e.episode == ep
                                && (e.season == 1
                                    || eps.iter().filter(|x| x.episode == ep).count() == 1)
                        }
                    })
                    .or_else(|| {
                        if season.is_none() {
                            eps.iter().find(|e| e.episode == ep)
                        } else {
                            None
                        }
                    })
                    .cloned()
                    .into_iter()
                    .collect()
            } else if let Some((_, cep)) = current_ep.as_ref() {
                vec![eps
                    .iter()
                    .find(|e| e.season == cep.season && e.episode == cep.episode)
                    .cloned()
                    .unwrap_or_else(|| cep.clone())]
            } else {
                Vec::new()
            };
            if title.is_movie() {
                app.download_movie(title);
                return;
            }
            if selected.is_empty() {
                app.assistant_report("Bölüm bulunamadı");
                return;
            }
            let single = selected.len() == 1;
            app.start_download_prefetch(title, selected, quality, single);
        };

        if use_current {
            let Some(title) = current else {
                return Err("Hangi seri?".to_string());
            };
            if title.is_movie() {
                self.download_movie(title);
                return Ok(());
            }
            if let Some(eps) = self.assistant_eps_for(title.id) {
                apply(self, title, eps);
                return Ok(());
            }
            let client = self.client.clone();
            let title_c = title.clone();
            self.assistant_async(
                move || -> Result<Vec<Episode>, String> {
                    let enriched = client.enrich_title(&title_c);
                    client.episodes(&enriched)
                },
                move |app, res| match res {
                    Ok(eps) => apply(app, title.clone(), eps),
                    Err(e) => app.assistant_report(&e),
                },
            );
            return Ok(());
        }

        let Some(q) = title_q else {
            return Err("Hangi seri?".to_string());
        };
        let client = self.client.clone();
        self.assistant_async(
            move || -> Result<(Title, Vec<Episode>), String> {
                let list = client.search(&q)?;
                let pick =
                    pick_best_title(&list, &q).ok_or_else(|| "Seri bulunamadı".to_string())?;
                let enriched = client.enrich_title(&pick);
                let eps = if enriched.is_movie() {
                    Vec::new()
                } else {
                    client.episodes(&enriched)?
                };
                Ok((enriched, eps))
            },
            move |app, res| match res {
                Ok((title, eps)) => apply(app, title, eps),
                Err(e) => app.assistant_report(&e),
            },
        );
        Ok(())
    }

    fn assistant_download_control(&self, call: &ToolCall) -> Result<(), String> {
        let action =
            arg_str(&call.arguments, "action").ok_or_else(|| "İşlem anlaşılamadı".to_string())?;
        match action {
            "open" => self.assistant_open_page("downloads"),
            "pause_all" => {
                let recs = self.dl_manager.snapshot();
                let mut n = 0;
                for r in &recs {
                    if matches!(
                        r.status,
                        DownloadStatus::Downloading | DownloadStatus::Queued
                    ) {
                        self.dl_manager.pause(&r.id);
                        n += 1;
                    }
                }
                self.ops.info(
                    "İndirmeler duraklatıldı",
                    &format!("{n} indirme"),
                    Duration::from_secs(2),
                );
                Ok(())
            }
            "resume_all" => {
                let recs = self.dl_manager.snapshot();
                let mut n = 0;
                for r in &recs {
                    if matches!(r.status, DownloadStatus::Paused | DownloadStatus::Error(_)) {
                        self.dl_manager.resume(&r.id);
                        n += 1;
                    }
                }
                self.ops.info(
                    "İndirmeler sürdürülüyor",
                    &format!("{n} indirme"),
                    Duration::from_secs(2),
                );
                Ok(())
            }
            _ => Err("İşlem anlaşılamadı".to_string()),
        }
    }

    fn assistant_delete_download(&self, call: &ToolCall) -> Result<(), String> {
        let a = &call.arguments;
        let all = arg_bool(a, "all").unwrap_or(false);
        let title_q = arg_str(a, "title").map(|s| s.to_lowercase());
        let season = arg_u64(a, "season");
        let episode = arg_u64(a, "episode");
        if !all && title_q.is_none() && season.is_none() && episode.is_none() {
            return Err("İşlem anlaşılamadı".to_string());
        }
        let ids: Vec<String> = self
            .dl_manager
            .snapshot()
            .into_iter()
            .filter(|r| {
                if all {
                    return true;
                }
                title_q
                    .as_ref()
                    .map(|q| {
                        let n = r.title.to_lowercase();
                        n.contains(q) || q.contains(&n)
                    })
                    .unwrap_or(true)
                    && season.map(|s| r.season == s).unwrap_or(true)
                    && episode.map(|e| r.episode == e).unwrap_or(true)
            })
            .map(|r| r.id)
            .collect();
        if ids.is_empty() {
            return Err("İndirme bulunamadı".to_string());
        }
        self.start_delete_downloads(ids);
        Ok(())
    }

    fn assistant_set_setting(&self, call: &ToolCall) -> Result<(), String> {
        let a = &call.arguments;
        let key = arg_str(a, "key").ok_or_else(|| "İşlem anlaşılamadı".to_string())?;
        let value = a
            .get("value")
            .ok_or_else(|| "İşlem anlaşılamadı".to_string())?;
        let mut s = self.settings.borrow().clone();
        let mut apply_scale = false;
        let mut apply_theme = false;
        let mut apply_parallel = false;
        match key {
            "theme" => {
                let raw = value.as_str().unwrap_or("").trim().to_lowercase();
                let mapped = match raw.as_str() {
                    "dark" | "koyu" => "koyu",
                    "bordo" | "burgundy" | "maroon" => "bordo",
                    "orman" | "forest" | "yesil" | "yeşil" => "orman",
                    "lacivert" | "navy" | "mavi" => "lacivert",
                    "mor" | "purple" => "mor",
                    "aurora" => "aurora",
                    "gunbatimi" | "gün batımı" | "günbatımı" | "sunset" => "gunbatimi",
                    "neon" => "neon",
                    "aurora_akisi" | "aurora akışı" | "aurora akisi" => "aurora_akisi",
                    "alacakaranlik" | "alacakaranlık" | "twilight" => "alacakaranlik",
                    _ => "",
                };
                if !crate::theme::THEMES.iter().any(|(id, _)| *id == mapped) {
                    return Err("Geçersiz tema".to_string());
                }
                s.theme = mapped.to_string();
                apply_theme = true;
            }
            "max_parallel_downloads" => {
                let n = value_num(value).ok_or_else(|| "Geçersiz değer".to_string())?;
                s.max_parallel_downloads = (n.round() as i64).clamp(1, 32) as u64;
                apply_parallel = true;
            }
            "auto_next"
            | "auto_skip_outro"
            | "embedded_skip_button"
            | "embedded_song_card"
            | "show_intro_hint"
            | "show_music_hint" => {
                let b = value_bool(value).ok_or_else(|| "Geçersiz değer".to_string())?;
                match key {
                    "auto_next" => s.auto_next = b,
                    "auto_skip_outro" => s.auto_skip_outro = b,
                    "embedded_skip_button" => s.embedded_skip_button = b,
                    "embedded_song_card" => s.embedded_song_card = b,
                    "show_intro_hint" => s.show_intro_hint = b,
                    "show_music_hint" => s.show_music_hint = b,
                    _ => {}
                }
            }
            "upscale" => {
                let raw = value.as_str().unwrap_or("").trim().to_lowercase();
                let v = match raw.as_str() {
                    "off" | "kapalı" | "kapali" | "yok" | "none" => "off",
                    "hafif" | "light" | "soft" | "yumuşak" => "hafif",
                    "sharp" | "keskin" => "sharp",
                    "ultra" => "ultra",
                    "hafif_keskin" | "hafif keskin" => "hafif_keskin",
                    _ => return Err("Geçersiz değer".to_string()),
                };
                s.upscale = v.to_string();
            }
            "hwdec" => {
                let raw = value.as_str().unwrap_or("").trim().to_lowercase();
                let v = match raw.as_str() {
                    "off" | "kapalı" | "kapali" | "yok" | "none" => "off",
                    "auto" | "otomatik" => "auto",
                    _ => return Err("Geçersiz değer".to_string()),
                };
                s.hwdec = v.to_string();
            }
            "ui_scale" => {
                let n = value_num(value).ok_or_else(|| "Geçersiz değer".to_string())?;
                let n = if n > 2.0 { n / 100.0 } else { n };
                s.ui_scale = (n as f32).clamp(1.0, 1.25);
                apply_scale = true;
            }
            _ => return Err("Bu ayar desteklenmiyor".to_string()),
        }
        *self.settings.borrow_mut() = s.clone();
        self.client.save_settings(&s);
        if apply_theme {
            self.apply_theme_now(&s.theme);
        }
        if apply_scale {
            self.apply_ui_scale();
        }
        if apply_parallel {
            self.dl_manager
                .set_max_parallel(s.max_parallel_downloads as usize);
        }
        self.ops
            .info("Ayar kaydedildi", key, Duration::from_secs(2));
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn arg_parsers_handle_numbers_strings_and_times() {
        let a = json!({
            "episode": "10",
            "season": 2.0,
            "value": "1:20",
            "enabled": "evet",
            "title": "  K-On!!  "
        });
        assert_eq!(arg_u64(&a, "episode"), Some(10));
        assert_eq!(arg_u64(&a, "season"), Some(2));
        assert_eq!(arg_f64(&a, "value"), Some(80.0));
        assert_eq!(arg_bool(&a, "enabled"), Some(true));
        assert_eq!(arg_str(&a, "title"), Some("K-On!!"));
        assert_eq!(value_num(&json!("110")), Some(110.0));
        assert_eq!(value_bool(&json!("false")), Some(false));
    }

    #[test]
    fn title_matching_avoids_short_substring_false_positive() {
        assert!(title_matches("K-On!!", "K-On"));
        assert!(!title_matches("K", "K-On"));
        let list = vec![
            Title {
                name: "K-On!!".into(),
                ..Default::default()
            },
            Title {
                name: "K-On!".into(),
                ..Default::default()
            },
        ];
        assert_eq!(pick_best_title(&list, "K-On!").unwrap().name, "K-On!");
        assert!(pick_best_title(&[], "K-On").is_none());
    }
}
