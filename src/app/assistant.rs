//! AI komut paleti akışı ve eylem yürütücüleri.

use crate::api::{self, Episode, Title};
use crate::app::{App, Page};
use crate::assistant::{self, ToolCall};
use crate::download::{DownloadRecord, DownloadStatus};
use crate::ui::assistant::Palette;
use glib::ControlFlow;
use gtk::prelude::*;
use serde_json::{json, Value};
use std::cell::Cell;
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

fn resolve_title_blocking(
    client: &api::Client,
    current: Option<&Title>,
    query: Option<&str>,
) -> Result<Title, String> {
    if let Some(q) = query.map(str::trim).filter(|s| !s.is_empty()) {
        if let Some(t) = current.filter(|t| title_matches(&t.name, q)) {
            return Ok(t.clone());
        }
        let list = client.search(q)?;
        return pick_best_title(&list, q).ok_or_else(|| "Seri bulunamadı".to_string());
    }
    current.cloned().ok_or_else(|| "Hangi seri?".to_string())
}

fn library_action_blocking(
    client: &api::Client,
    current: Option<&Title>,
    query: Option<&str>,
    action: &str,
) -> Result<Value, String> {
    let title = resolve_title_blocking(client, current, query)?;
    match action {
        "marathon_add" => {
            let already = client.is_in_marathon(title.id);
            if !already {
                client.toggle_marathon(&title);
            }
            Ok(json!({
                "title": title.name,
                "action": action,
                "already_in_marathon": already
            }))
        }
        "marathon_remove" => {
            let was = client.is_in_marathon(title.id);
            if was {
                client.remove_from_marathon(title.id);
            }
            Ok(json!({
                "title": title.name,
                "action": action,
                "removed": was
            }))
        }
        "history_remove" => {
            let had = client
                .load_state()
                .history
                .iter()
                .any(|h| h.title.id == title.id);
            client.remove_history_items(&[title.id]);
            Ok(json!({
                "title": title.name,
                "action": action,
                "removed": had
            }))
        }
        "mark_watched" => {
            let enriched = client.enrich_title(&title);
            let episodes = client.mark_title_watched(&enriched)?;
            Ok(json!({
                "title": title.name,
                "action": action,
                "episodes_marked": episodes
            }))
        }
        "mark_unwatched" => {
            client.mark_title_unwatched(title.id);
            Ok(json!({
                "title": title.name,
                "action": action,
                "cleared": true
            }))
        }
        _ => Err("Bu kitaplık işlemi desteklenmiyor".to_string()),
    }
}

fn open_with_xdg(target: &str) -> Result<(), String> {
    if std::process::Command::new("xdg-open")
        .arg(target)
        .spawn()
        .is_ok()
    {
        return Ok(());
    }
    std::process::Command::new("gio")
        .arg("open")
        .arg(target)
        .spawn()
        .map(|_| ())
        .map_err(|e| format!("Açılamadı: {e}"))
}

fn open_external_resolve_blocking(
    client: &api::Client,
    records: &[DownloadRecord],
    current: Option<&Title>,
    current_episode: Option<&(Title, Episode)>,
    args: &Value,
) -> Result<Value, String> {
    let action = arg_str(args, "action").unwrap_or("");
    let title = resolve_title_blocking(client, current, arg_str(args, "title"))?;
    let same_as_current = current.map(|c| c.id == title.id).unwrap_or(false);
    let mut season = arg_u64(args, "season");
    let mut episode = arg_u64(args, "episode");
    if same_as_current && (season.is_none() || episode.is_none()) {
        if let Some((ct, ce)) = current_episode {
            if ct.id == title.id {
                if season.is_none() {
                    season = Some(ce.season);
                }
                if episode.is_none() {
                    episode = Some(ce.episode);
                }
            }
        }
    }
    match action {
        "open_browser" | "copy_link" => {
            let url = crate::assistant_external::site_url(&title, season, episode);
            Ok(json!({"action": action, "url": url}))
        }
        "open_download_folder" => {
            let (Some(se), Some(ep)) = (season, episode) else {
                return Err("Hangi bölüm? Sezon ve bölüm belirt".to_string());
            };
            let rec =
                crate::local_playback::find_for_episode(records, title.id, &title.name, se, ep)
                    .ok_or_else(|| "İndirilmiş dosya bulunamadı".to_string())?;
            let folder = rec
                .dest
                .parent()
                .map(|p| p.to_path_buf())
                .ok_or_else(|| "Dosya klasörü bulunamadı".to_string())?;
            let file = rec
                .dest
                .file_name()
                .and_then(|n| n.to_str())
                .unwrap_or("")
                .to_string();
            Ok(json!({
                "action": action,
                "folder_path": folder.to_string_lossy(),
                "file": file
            }))
        }
        _ => Err("İşlem anlaşılamadı".to_string()),
    }
}

struct AgentRun {
    palette: Rc<Palette>,
    gen: u64,
    cancel: Arc<AtomicBool>,
    deadline: Instant,
    model_turns: Cell<u32>,
    tool_count: Cell<u32>,
}

fn recommendation_cards(items: &[Value]) -> Vec<crate::ui::assistant::AssistantCard> {
    items
        .iter()
        .filter_map(|item| {
            let id = item.get("id").and_then(Value::as_u64)?;
            let name = item.get("name").and_then(Value::as_str)?.to_string();
            let mut meta_parts: Vec<String> = Vec::new();
            if let Some(y) = item.get("year").and_then(Value::as_i64) {
                meta_parts.push(y.to_string());
            }
            if let Some(gs) = item.get("genres").and_then(Value::as_array) {
                let gs: Vec<&str> = gs.iter().filter_map(Value::as_str).take(2).collect();
                if !gs.is_empty() {
                    meta_parts.push(gs.join(", "));
                }
            }
            if let Some(r) = item.get("rating").and_then(Value::as_f64) {
                meta_parts.push(format!("★ {r:.1}"));
            }
            if let Some(ec) = item.get("episodes").and_then(Value::as_i64) {
                meta_parts.push(format!("{ec} bölüm"));
            }
            let reasons: Vec<&str> = item
                .get("reasons")
                .and_then(Value::as_array)
                .map(|a| a.iter().filter_map(Value::as_str).take(2).collect())
                .unwrap_or_default();
            Some(crate::ui::assistant::AssistantCard {
                id,
                name,
                meta: meta_parts.join(" · "),
                reason: reasons.join(" · "),
            })
        })
        .collect()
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
        {
            let weak = self.self_weak.borrow().clone();
            let pw = Rc::downgrade(&palette);
            palette.connect_submit(move |cmd| {
                if let Some(app) = weak.as_ref().and_then(|w| w.upgrade()) {
                    if let Some(p) = pw.upgrade() {
                        app.assistant_submit(&p, cmd);
                    }
                }
            });
        }
        {
            let weak = self.self_weak.borrow().clone();
            let pw = Rc::downgrade(&palette);
            palette.connect_stop(move || {
                if let Some(app) = weak.as_ref().and_then(|w| w.upgrade()) {
                    if let Some(p) = pw.upgrade() {
                        app.assistant_stop(&p);
                    }
                }
            });
        }
        *self.assistant_palette.borrow_mut() = Some(palette.clone());
        palette.present();
        let s = self.settings.borrow();
        if !s.assistant_enabled {
            palette.begin_turn("Asistan");
            palette.append_error("Asistan kapalı");
            palette.finish_turn();
        } else if s.assistant_api_key.trim().is_empty() {
            palette.begin_turn("Asistan");
            palette.append_error("API anahtarı gerekli");
            palette.finish_turn();
        }
    }

    fn assistant_report(&self, msg: &str) {
        self.ops
            .error("Komut", msg, std::time::Duration::from_secs(4));
    }

    fn assistant_run_alive(&self, run: &AgentRun) -> bool {
        self.assistant_gen.get() == run.gen && !run.cancel.load(Ordering::Relaxed)
    }

    fn assistant_submit(&self, palette: &Rc<Palette>, command: String) {
        let (enabled, key) = {
            let s = self.settings.borrow();
            (s.assistant_enabled, s.assistant_api_key.clone())
        };
        if !enabled {
            palette.begin_turn(&command);
            palette.append_error("Asistan kapalı");
            palette.finish_turn();
            return;
        }
        if key.trim().is_empty() {
            palette.begin_turn(&command);
            palette.append_error("API anahtarı gerekli");
            palette.finish_turn();
            return;
        }
        if let Some(old) = self.assistant_cancel.borrow_mut().take() {
            old.store(true, Ordering::Relaxed);
        }
        let cancel = Arc::new(AtomicBool::new(false));
        *self.assistant_cancel.borrow_mut() = Some(cancel.clone());
        let gen = self.assistant_gen.get().wrapping_add(1);
        self.assistant_gen.set(gen);

        let context = self.assistant_context();
        {
            let mut hist = self.assistant_history.borrow_mut();
            assistant::sanitize_history(&mut hist);
            hist.push(assistant::user_message(&command, &context));
            // Uzun oturumlarda geçmişi sınırla: sistem + son kullanıcı turundan itibaren.
            if hist.len() > 60 {
                if let Some(start) = hist
                    .iter()
                    .enumerate()
                    .skip(1)
                    .filter(|(_, m)| m["role"].as_str() == Some("user"))
                    .map(|(i, _)| i)
                    .rev()
                    .take(20)
                    .last()
                {
                    let mut tail: Vec<Value> = hist.split_off(start);
                    let sys = hist
                        .first()
                        .cloned()
                        .unwrap_or_else(assistant::system_message);
                    tail.insert(0, sys);
                    *hist = tail;
                }
            }
        }
        palette.begin_turn(&command);
        let run = Rc::new(AgentRun {
            palette: palette.clone(),
            gen,
            cancel,
            deadline: Instant::now() + assistant::RUN_BUDGET,
            model_turns: Cell::new(0),
            tool_count: Cell::new(0),
        });
        self.assistant_request_model(run);
    }

    fn assistant_stop(&self, palette: &Rc<Palette>) {
        if !palette.is_running() {
            return;
        }
        if let Some(c) = self.assistant_cancel.borrow_mut().take() {
            c.store(true, Ordering::Relaxed);
        }
        self.assistant_gen
            .set(self.assistant_gen.get().wrapping_add(1));
        palette.show_stopped();
    }

    fn assistant_request_model(&self, run: Rc<AgentRun>) {
        if !self.assistant_run_alive(&run) {
            return;
        }
        if Instant::now() >= run.deadline || run.model_turns.get() >= assistant::MAX_MODEL_TURNS {
            run.palette
                .append_error("Bu istek için işlem sınırına ulaştım.");
            run.palette.finish_turn();
            return;
        }
        let key = self.settings.borrow().assistant_api_key.clone();
        if key.trim().is_empty() {
            run.palette.append_error("API anahtarı gerekli");
            run.palette.finish_turn();
            return;
        }
        run.model_turns.set(run.model_turns.get() + 1);
        run.palette.set_thinking();
        let messages = self.assistant_history.borrow().clone();
        let started = Instant::now();
        let (tx, rx) = std::sync::mpsc::channel::<assistant::StreamEvent>();
        let cancel_worker = run.cancel.clone();
        std::thread::spawn(move || {
            assistant::request_stream_messages(&key, &messages, tx, cancel_worker);
        });
        let this = self.clone_ref();
        let run_poll = run;
        let mut first_token = false;
        glib::timeout_add_local(Duration::from_millis(25), move || {
            if !this.assistant_run_alive(&run_poll) {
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
                        run_poll.palette.append_stream_delta(&delta);
                    }
                    Ok(assistant::StreamEvent::Done(reply)) => {
                        eprintln!("[ASSISTANT] toplam_ms={}", started.elapsed().as_millis());
                        this.assistant_on_reply(run_poll.clone(), reply);
                        finished = true;
                        break;
                    }
                    Ok(assistant::StreamEvent::Error(e)) => {
                        eprintln!(
                            "[ASSISTANT] hata_ms={} mesaj={}",
                            started.elapsed().as_millis(),
                            e
                        );
                        if this.assistant_run_alive(&run_poll) {
                            run_poll.palette.append_error(&e);
                            run_poll.palette.finish_turn();
                        }
                        finished = true;
                        break;
                    }
                    Err(std::sync::mpsc::TryRecvError::Empty) => break,
                    Err(std::sync::mpsc::TryRecvError::Disconnected) => {
                        if this.assistant_run_alive(&run_poll) {
                            run_poll.palette.append_error("İstek başarısız");
                            run_poll.palette.finish_turn();
                        }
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

    fn assistant_on_reply(&self, run: Rc<AgentRun>, reply: assistant::Reply) {
        if !self.assistant_run_alive(&run) {
            return;
        }
        let assistant::Reply { text, calls } = reply;
        if calls.is_empty() {
            let streamed = run.palette.current_reply_text();
            if streamed.is_empty() && text.trim().is_empty() {
                run.palette.append_error("Yanıt anlaşılamadı");
                run.palette.finish_turn();
                return;
            }
            if streamed.is_empty() {
                run.palette.append_stream_delta(&text);
            }
            let display = if streamed.is_empty() {
                text.clone()
            } else {
                streamed
            };
            self.assistant_history
                .borrow_mut()
                .push(assistant::assistant_message(&display, &[]));
            run.palette.finish_turn();
            return;
        }

        let new_count = run.tool_count.get() + calls.len() as u32;
        if new_count > assistant::MAX_TOOL_CALLS
            || run.model_turns.get() >= assistant::MAX_MODEL_TURNS
        {
            run.palette
                .append_error("Bu istek için işlem sınırına ulaştım.");
            run.palette.finish_turn();
            return;
        }
        run.tool_count.set(new_count);

        let streamed = run.palette.current_reply_text();
        if streamed.is_empty() && !text.trim().is_empty() {
            run.palette.append_stream_delta(&text);
        }
        let display_text = if streamed.is_empty() {
            text.clone()
        } else {
            streamed
        };

        // Tek adımlı sayfa/oynatma komutları: kısa yoldan çalıştır ve kapat.
        let quick_download = calls.len() == 1
            && calls[0].name == "download_control"
            && calls[0].arguments.get("action").and_then(Value::as_str) != Some("status");
        let quick = calls.len() == 1
            && run.tool_count.get() == 1
            && run.model_turns.get() == 1
            && display_text.trim().is_empty()
            && !assistant::is_destructive(&calls[0])
            && (matches!(
                calls[0].name.as_str(),
                "open_page" | "play_episode" | "player_control"
            ) || quick_download);
        if quick {
            let call = calls[0].clone();
            self.assistant_history
                .borrow_mut()
                .push(assistant::assistant_message("", &calls));
            run.palette.begin_activity();
            run.palette
                .tool_started(&call.id, &assistant::summarize_call(&call));
            let this = self.clone_ref();
            let run_c = run.clone();
            let call_c = call.clone();
            self.assistant_dispatch_tool(run.clone(), call.clone(), move |res| {
                if !this.assistant_run_alive(&run_c) {
                    return;
                }
                let ok = res.is_ok();
                let err_msg = res.as_ref().err().cloned();
                let data_val = match res {
                    Ok(v) => json!({"ok": true, "data": v}),
                    Err(e) => json!({"ok": false, "error": e}),
                };
                this.assistant_history
                    .borrow_mut()
                    .push(assistant::tool_message(&call_c.id, &data_val));
                let done_label = if ok {
                    assistant::tool_done_text(&call_c)
                } else {
                    "İşlem başarısız".to_string()
                };
                run_c.palette.tool_finished(&call_c.id, &done_label, ok);
                if let Some(e) = err_msg {
                    run_c.palette.append_error(&e);
                }
                run_c.palette.finish_turn();
                if ok {
                    run_c.palette.close();
                }
            });
            return;
        }

        self.assistant_history
            .borrow_mut()
            .push(assistant::assistant_message(&display_text, &calls));
        run.palette.begin_activity();
        self.assistant_execute_batch(run, calls, 0);
    }

    fn assistant_execute_batch(&self, run: Rc<AgentRun>, calls: Vec<ToolCall>, index: usize) {
        if !self.assistant_run_alive(&run) {
            return;
        }
        if Instant::now() >= run.deadline {
            run.palette.append_error("Yanıt gecikti");
            run.palette.finish_turn();
            return;
        }
        if index >= calls.len() {
            run.palette.begin_model_turn();
            self.assistant_request_model(run);
            return;
        }
        let call = calls[index].clone();
        if call.name == "clarify" {
            let question = arg_str(&call.arguments, "question")
                .unwrap_or("Hangisi?")
                .to_string();
            let options: Vec<String> = call
                .arguments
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
                run.palette.append_error("İşlem anlaşılamadı");
                run.palette.finish_turn();
                return;
            }
            let this = self.clone_ref();
            let run_c = run.clone();
            let calls_c = calls.clone();
            let call_c = call.clone();
            run.palette
                .show_options(&question, &options, move |choice| {
                    if !this.assistant_run_alive(&run_c) {
                        return;
                    }
                    {
                        let mut h = this.assistant_history.borrow_mut();
                        h.push(assistant::tool_message(
                            &call_c.id,
                            &json!({"ok": true, "selected": choice}),
                        ));
                        for skipped in calls_c.iter().skip(index + 1) {
                            h.push(assistant::tool_message(
                                &skipped.id,
                                &json!({"ok": false, "error": "Kullanıcı seçimi sonrası atlandı"}),
                            ));
                        }
                    }
                    run_c.palette.begin_model_turn();
                    this.assistant_request_model(run_c.clone());
                });
            return;
        }
        if assistant::is_destructive(&call) {
            let summary = assistant::summarize_call(&call);
            let label = match call.name.as_str() {
                "delete_download" | "delete_skill" => "Sil",
                "download_episode" => "İndir",
                "set_setting" | "run_action" => "Uygula",
                _ => "Onayla",
            };
            let destructive = matches!(call.name.as_str(), "delete_download" | "delete_skill");
            let this_ok = self.clone_ref();
            let run_ok = run.clone();
            let calls_ok = calls.clone();
            let call_ok = call.clone();
            let this_cancel = self.clone_ref();
            let run_cancel = run.clone();
            let calls_cancel = calls.clone();
            let call_cancel = call.clone();
            run.palette.show_confirm(
                &summary,
                label,
                destructive,
                move || {
                    if !this_ok.assistant_run_alive(&run_ok) {
                        return;
                    }
                    this_ok.assistant_start_tool_call(
                        run_ok.clone(),
                        calls_ok.clone(),
                        index,
                        call_ok.clone(),
                    );
                },
                move || {
                    if !this_cancel.assistant_run_alive(&run_cancel) {
                        return;
                    }
                    {
                        let mut h = this_cancel.assistant_history.borrow_mut();
                        h.push(assistant::tool_message(
                            &call_cancel.id,
                            &json!({"ok": false, "error": "Kullanıcı vazgeçti"}),
                        ));
                        for skipped in calls_cancel.iter().skip(index + 1) {
                            h.push(assistant::tool_message(
                                &skipped.id,
                                &json!({"ok": false, "error": "Kullanıcı vazgeçti"}),
                            ));
                        }
                    }
                    run_cancel.palette.append_note("Vazgeçildi.");
                    run_cancel.palette.finish_turn();
                },
            );
            return;
        }
        self.assistant_start_tool_call(run, calls, index, call);
    }

    fn assistant_start_tool_call(
        &self,
        run: Rc<AgentRun>,
        calls: Vec<ToolCall>,
        index: usize,
        call: ToolCall,
    ) {
        if !self.assistant_run_alive(&run) {
            return;
        }
        let call_name = call.name.clone();
        run.palette
            .tool_started(&call.id, &assistant::summarize_call(&call));
        let this_done = self.clone_ref();
        let run_done = run.clone();
        let calls_done = calls.clone();
        let call_done = call.clone();
        self.assistant_dispatch_tool(run.clone(), call.clone(), move |res| {
            if !this_done.assistant_run_alive(&run_done) {
                return;
            }
            let ok = res.is_ok();
            let err_msg = res.as_ref().err().cloned();
            let data_val = match res {
                Ok(v) => json!({"ok": true, "data": v}),
                Err(e) => json!({"ok": false, "error": e}),
            };
            if call_name == "recommend" && ok {
                if let Some(items) = data_val
                    .get("data")
                    .and_then(|d| d.get("results"))
                    .and_then(Value::as_array)
                {
                    let cards = recommendation_cards(items);
                    if !cards.is_empty() {
                        let by_id: Rc<std::collections::HashMap<u64, String>> =
                            Rc::new(cards.iter().map(|c| (c.id, c.name.clone())).collect());
                        let this_cards = this_done.clone_ref();
                        let run_cards = run_done.clone();
                        run_done.palette.show_cards(&cards, move |id, action| {
                            let Some(name) = by_id.get(&id).cloned() else {
                                return;
                            };
                            if !this_cards.assistant_run_alive(&run_cards) {
                                return;
                            }
                            let call = if action == "favorite" {
                                ToolCall {
                                    id: format!("card_{id}_fav"),
                                    name: "favorite".into(),
                                    arguments: json!({"action": "add", "title": name}),
                                }
                            } else {
                                ToolCall {
                                    id: format!("card_{id}_details"),
                                    name: "play_episode".into(),
                                    arguments: json!({"title": name}),
                                }
                            };
                            if let Err(e) = this_cards.assistant_execute_existing(&call) {
                                this_cards.assistant_report(&e);
                            }
                        });
                    }
                }
            }
            this_done
                .assistant_history
                .borrow_mut()
                .push(assistant::tool_message(&call_done.id, &data_val));
            let done_label = if ok {
                assistant::tool_done_text(&call_done)
            } else {
                "İşlem başarısız".to_string()
            };
            run_done
                .palette
                .tool_finished(&call_done.id, &done_label, ok);
            if let Some(e) = err_msg {
                eprintln!("[ASSISTANT] araç {}: {}", call_done.name, e);
            }
            this_done.assistant_execute_batch(run_done, calls_done, index + 1);
        });
    }

    fn assistant_dispatch_tool(
        &self,
        run: Rc<AgentRun>,
        call: ToolCall,
        done: impl FnOnce(Result<Value, String>) + 'static,
    ) {
        match call.name.as_str() {
            "search_titles" | "get_title" | "recommend" | "calendar" | "continue_watching"
            | "library_info" | "app_help" | "find_action" => {
                let client = self.client.clone();
                let snapshot = self.assistant_read_snapshot();
                let name = call.name.clone();
                let args = call.arguments.clone();
                let (tx, rx) = std::sync::mpsc::channel();
                std::thread::spawn(move || {
                    let res =
                        crate::assistant_read::execute_read_tool(&name, &args, &client, &snapshot);
                    let _ = tx.send(res);
                });
                let this = self.clone_ref();
                let run_c = run;
                let mut done = Some(done);
                glib::timeout_add_local(Duration::from_millis(30), move || {
                    if !this.assistant_run_alive(&run_c) {
                        return ControlFlow::Break;
                    }
                    match rx.try_recv() {
                        Ok(res) => {
                            if let Some(d) = done.take() {
                                d(res);
                            }
                            ControlFlow::Break
                        }
                        Err(std::sync::mpsc::TryRecvError::Empty) => ControlFlow::Continue,
                        Err(std::sync::mpsc::TryRecvError::Disconnected) => {
                            if let Some(d) = done.take() {
                                d(Err("İşlem başarısız".to_string()));
                            }
                            ControlFlow::Break
                        }
                    }
                });
            }
            "library" => {
                let action = arg_str(&call.arguments, "action").unwrap_or("").to_string();
                let title = arg_str(&call.arguments, "title").map(str::to_string);
                let client = self.client.clone();
                let current = self.assistant_current_title();
                let (tx, rx) = std::sync::mpsc::channel();
                std::thread::spawn(move || {
                    let res = library_action_blocking(
                        &client,
                        current.as_ref(),
                        title.as_deref(),
                        &action,
                    );
                    let _ = tx.send(res);
                });
                let this = self.clone_ref();
                let run_c = run;
                let mut done = Some(done);
                glib::timeout_add_local(Duration::from_millis(30), move || {
                    if !this.assistant_run_alive(&run_c) {
                        return ControlFlow::Break;
                    }
                    match rx.try_recv() {
                        Ok(res) => {
                            if let Some(d) = done.take() {
                                d(res);
                            }
                            ControlFlow::Break
                        }
                        Err(std::sync::mpsc::TryRecvError::Empty) => ControlFlow::Continue,
                        Err(std::sync::mpsc::TryRecvError::Disconnected) => {
                            if let Some(d) = done.take() {
                                d(Err("İşlem başarısız".to_string()));
                            }
                            ControlFlow::Break
                        }
                    }
                });
            }
            "screenshot" => {
                let res = match self.player.borrow().as_ref() {
                    Some(p) => p.assistant_screenshot(),
                    None => Err("Oynatıcı açık değil".to_string()),
                };
                match res {
                    Ok(path) => {
                        let out = crate::assistant_external::screenshot_result(&path);
                        self.ops.info(
                            "Ekran görüntüsü alındı",
                            out["file"].as_str().unwrap_or(""),
                            Duration::from_secs(3),
                        );
                        done(Ok(out));
                    }
                    Err(e) => done(Err(e)),
                }
            }
            "open_external" => {
                let action = arg_str(&call.arguments, "action").unwrap_or("").to_string();
                if action == "open_downloads_folder" {
                    let dir = self.effective_download_dir();
                    let res = open_with_xdg(&dir.to_string_lossy()).map(|_| {
                        json!({
                            "action": action,
                            "opened": true,
                            "folder": "İndirilenler"
                        })
                    });
                    done(res);
                } else {
                    let client = self.client.clone();
                    let args = call.arguments.clone();
                    let current = self.assistant_current_title();
                    let current_ep = self.assistant_current_episode();
                    let records = self.dl_manager.snapshot();
                    let (tx, rx) = std::sync::mpsc::channel();
                    std::thread::spawn(move || {
                        let res = open_external_resolve_blocking(
                            &client,
                            &records,
                            current.as_ref(),
                            current_ep.as_ref(),
                            &args,
                        );
                        let _ = tx.send(res);
                    });
                    let this = self.clone_ref();
                    let run_c = run;
                    let action_c = action.clone();
                    let mut done = Some(done);
                    glib::timeout_add_local(Duration::from_millis(30), move || {
                        if !this.assistant_run_alive(&run_c) {
                            return ControlFlow::Break;
                        }
                        match rx.try_recv() {
                            Ok(Ok(val)) => {
                                let result = match action_c.as_str() {
                                    "open_browser" => {
                                        let url = val["url"].as_str().unwrap_or("").to_string();
                                        open_with_xdg(&url).map(|_| {
                                            json!({
                                                "action": action_c.clone(),
                                                "url": url,
                                                "opened": true
                                            })
                                        })
                                    }
                                    "copy_link" => {
                                        let url = val["url"].as_str().unwrap_or("").to_string();
                                        gtk::prelude::WidgetExt::display(&this.window)
                                            .clipboard()
                                            .set_text(&url);
                                        Ok(json!({
                                            "action": action_c.clone(),
                                            "url": url,
                                            "copied": true
                                        }))
                                    }
                                    "open_download_folder" => {
                                        let path =
                                            val["folder_path"].as_str().unwrap_or("").to_string();
                                        open_with_xdg(&path).map(|_| {
                                            json!({
                                                "action": action_c.clone(),
                                                "folder": "İndirilenler",
                                                "file": val["file"].clone(),
                                                "opened": true
                                            })
                                        })
                                    }
                                    _ => Err("İşlem anlaşılamadı".to_string()),
                                };
                                if let Some(d) = done.take() {
                                    d(result);
                                }
                                ControlFlow::Break
                            }
                            Ok(Err(e)) => {
                                if let Some(d) = done.take() {
                                    d(Err(e));
                                }
                                ControlFlow::Break
                            }
                            Err(std::sync::mpsc::TryRecvError::Empty) => ControlFlow::Continue,
                            Err(std::sync::mpsc::TryRecvError::Disconnected) => {
                                if let Some(d) = done.take() {
                                    d(Err("İşlem başarısız".to_string()));
                                }
                                ControlFlow::Break
                            }
                        }
                    });
                }
            }
            "download_control" => {
                let action = arg_str(&call.arguments, "action").unwrap_or("");
                let res = match action {
                    "status" => Ok(self.assistant_download_status()),
                    _ => match self.assistant_download_control(&call) {
                        Ok(()) => Ok(json!({"action": action, "done": true})),
                        Err(e) => Err(e),
                    },
                };
                done(res);
            }
            "get_settings" => {
                let query = arg_str(&call.arguments, "query");
                let snap = {
                    let s = self.settings.borrow();
                    crate::assistant_settings::describe_settings(&s, query)
                };
                done(Ok(snap));
            }
            "list_skills" => {
                done(Ok(crate::assistant_skills::skills_snapshot()));
            }
            "save_skill" => match crate::assistant_skills::save_skill(&call.arguments) {
                Ok(skill) => {
                    self.ops
                        .info("Yetenek kaydedildi", &skill.name, Duration::from_secs(2));
                    let params: Vec<String> =
                        skill.parameters.iter().map(|p| p.name.clone()).collect();
                    done(Ok(json!({
                        "id": skill.id,
                        "name": skill.name,
                        "description": skill.description,
                        "steps": skill.steps.len(),
                        "parameters": params,
                        "next": "Bu yeteneği çalıştırmak için run_action aracını action: \"skill:<id>\" ile çağır."
                    })));
                }
                Err(e) => done(Err(e)),
            },
            "delete_skill" => {
                let key = arg_str(&call.arguments, "skill").unwrap_or("").to_string();
                match crate::assistant_skills::delete_skill(&key) {
                    Ok(skill) => {
                        self.ops
                            .info("Yetenek silindi", &skill.name, Duration::from_secs(2));
                        done(Ok(json!({"id": skill.id, "name": skill.name})));
                    }
                    Err(e) => done(Err(e)),
                }
            }
            "run_action" => {
                let action = arg_str(&call.arguments, "action").unwrap_or("").to_string();
                let params = call
                    .arguments
                    .get("parameters")
                    .cloned()
                    .unwrap_or_else(|| json!({}));
                let res = self.assistant_execute_action(&action, &params);
                done(res);
            }
            "clarify" => done(Err("İşlem anlaşılamadı".to_string())),
            _ => {
                let res = self.assistant_execute_existing(&call);
                done(res);
            }
        }
    }

    fn assistant_download_status(&self) -> Value {
        let recs = self.dl_manager.snapshot();
        let (mut queued, mut downloading, mut paused, mut done, mut error) =
            (0u32, 0u32, 0u32, 0u32, 0u32);
        let mut items = Vec::new();
        for r in &recs {
            match r.status {
                DownloadStatus::Queued => queued += 1,
                DownloadStatus::Downloading => downloading += 1,
                DownloadStatus::Paused => paused += 1,
                DownloadStatus::Done => done += 1,
                DownloadStatus::Error(_) => error += 1,
            }
            if items.len() < 10 {
                let status = match r.status {
                    DownloadStatus::Queued => "queued",
                    DownloadStatus::Downloading => "downloading",
                    DownloadStatus::Paused => "paused",
                    DownloadStatus::Done => "done",
                    DownloadStatus::Error(_) => "error",
                };
                let pct = if r.total > 0 {
                    ((r.have as f64 / r.total as f64) * 100.0)
                        .clamp(0.0, 100.0)
                        .round() as u32
                } else {
                    0
                };
                items.push(json!({
                    "title": r.title,
                    "season": r.season,
                    "episode": r.episode,
                    "status": status,
                    "progress": pct,
                }));
            }
        }
        json!({
            "total": recs.len(),
            "queued": queued,
            "downloading": downloading,
            "paused": paused,
            "done": done,
            "error": error,
            "items": items,
        })
    }

    fn assistant_execute_action(&self, action: &str, params: &Value) -> Result<Value, String> {
        if let Some(skill) = action.strip_prefix("skill:") {
            return crate::assistant_skills::prepare_run(skill, params);
        }
        match action {
            "theme.set" => {
                let value = params
                    .get("value")
                    .cloned()
                    .ok_or_else(|| "Tema değeri gerekli".to_string())?;
                let call = ToolCall {
                    id: "action_theme".into(),
                    name: "set_setting".into(),
                    arguments: json!({"key": "theme", "value": value}),
                };
                self.assistant_set_setting(&call)?;
            }
            "downloads.pause_all" | "downloads.resume_all" => {
                let act = if action == "downloads.pause_all" {
                    "pause_all"
                } else {
                    "resume_all"
                };
                let call = ToolCall {
                    id: "action_dl".into(),
                    name: "download_control".into(),
                    arguments: json!({"action": act}),
                };
                self.assistant_download_control(&call)?;
            }
            "player.pause" | "player.resume" | "player.toggle" | "player.next"
            | "player.previous" | "player.fullscreen" | "player.mute_toggle" => {
                let act = match action {
                    "player.pause" => "pause",
                    "player.resume" => "resume",
                    "player.toggle" => "toggle",
                    "player.next" => "next",
                    "player.previous" => "previous",
                    "player.fullscreen" => "toggle_fullscreen",
                    _ => "toggle_mute",
                };
                let call = ToolCall {
                    id: "action_player".into(),
                    name: "player_control".into(),
                    arguments: json!({"action": act}),
                };
                self.assistant_player_control(&call)?;
            }
            _ if action.starts_with("page.") => {
                let page = match action.trim_start_matches("page.") {
                    "home" => "home",
                    "discover" => "discover",
                    "calendar" => "calendar",
                    "favorites" => "favorites",
                    "marathon" => "marathon",
                    "history" => "history",
                    "stats" => "stats",
                    "downloads" => "downloads",
                    "settings" => "settings",
                    "news" => "news",
                    "search" => "search",
                    _ => return Err("Sayfa bulunamadı".to_string()),
                };
                self.assistant_open_page(page)?;
            }
            _ => return Err("Bu işlem şu an yapılamıyor".to_string()),
        }
        Ok(json!({"action": action, "done": true}))
    }

    fn assistant_execute_existing(&self, call: &ToolCall) -> Result<Value, String> {
        match call.name.as_str() {
            "play_episode" => self.assistant_play(call).map(|_| json!({"started": true})),
            "player_control" => self
                .assistant_player_control(call)
                .map(|_| json!({"done": true})),
            "search" => self
                .assistant_search(call)
                .map(|_| json!({"started": true})),
            "open_page" => {
                let page = arg_str(&call.arguments, "page").unwrap_or("");
                self.assistant_open_page(page)?;
                Ok(json!({"page": page}))
            }
            "follow" => self.assistant_follow(call).map(|_| json!({"done": true})),
            "favorite" => self.assistant_favorite(call).map(|_| json!({"done": true})),
            "download_episode" => self
                .assistant_download(call)
                .map(|_| json!({"started": true})),
            "download_control" => self
                .assistant_download_control(call)
                .map(|_| json!({"done": true})),
            "delete_download" => self
                .assistant_delete_download(call)
                .map(|_| json!({"done": true})),
            "set_setting" => self
                .assistant_set_setting(call)
                .map(|_| json!({"done": true})),
            _ => Err("İşlem anlaşılamadı".to_string()),
        }
    }

    fn assistant_read_snapshot(&self) -> Value {
        use std::collections::HashSet;
        let st = self.client.load_state();
        let follows = crate::follow_store::load_follows();
        let watched_ids: Vec<String> = st.watched.keys().cloned().collect();
        let watched_episodes: u64 = st.watched.values().map(|v| v.len() as u64).sum();
        let saved = st
            .saved
            .iter()
            .filter_map(|t| serde_json::to_value(t).ok())
            .collect::<Vec<_>>();
        let history = st
            .history
            .iter()
            .take(20)
            .map(|h| json!({"title": h.title, "episode": h.episode, "ts": h.ts}))
            .collect::<Vec<_>>();
        let marathon = st
            .marathon
            .iter()
            .map(|m| {
                json!({
                    "title": m.title,
                    "completed": m.completed,
                    "added_at": m.added_at,
                })
            })
            .collect::<Vec<_>>();
        let mut library_ids: Vec<u64> = st.saved.iter().map(|t| t.id).collect();
        library_ids.extend(st.marathon.iter().map(|m| m.title.id));
        library_ids.extend(follows.items.iter().map(|f| f.title_id));
        library_ids.sort_unstable();
        library_ids.dedup();
        let follows_json: Vec<Value> = follows
            .items
            .iter()
            .map(|f| json!({"id": f.title_id, "name": f.name}))
            .collect();

        let mut seen: HashSet<u64> = HashSet::new();
        let mut continue_items: Vec<Value> = Vec::new();
        for h in st.history.iter().take(12) {
            if !seen.insert(h.title.id) {
                continue;
            }
            let key = format!("{}:{}:{}", h.title.id, h.episode.season, h.episode.episode);
            let prog = st.progress.get(&key).copied();
            let frac = prog
                .map(|(p, d)| {
                    if d > 0.0 {
                        (p / d).clamp(0.0, 1.0)
                    } else {
                        0.0
                    }
                })
                .unwrap_or(0.0);
            let is_watched = st
                .watched
                .get(&h.title.id.to_string())
                .map(|l| {
                    l.iter()
                        .any(|w| w.season == h.episode.season && w.episode == h.episode.episode)
                })
                .unwrap_or(false);
            if is_watched && frac >= 0.92 {
                continue;
            }
            continue_items.push(json!({
                "title_id": h.title.id,
                "name": h.title.name,
                "type": h.title.title_type,
                "season": h.episode.season,
                "episode": h.episode.episode,
                "episode_name": h.episode.name,
                "progress": frac,
                "watched": is_watched,
            }));
        }
        for (key, (pos, dur)) in st.progress.iter() {
            let parts: Vec<&str> = key.split(':').collect();
            if parts.len() != 3 {
                continue;
            }
            let Ok(tid) = parts[0].parse::<u64>() else {
                continue;
            };
            if !seen.insert(tid) {
                continue;
            }
            let title = st
                .saved
                .iter()
                .find(|t| t.id == tid)
                .or_else(|| st.marathon.iter().map(|m| &m.title).find(|t| t.id == tid));
            let Some(title) = title else {
                continue;
            };
            let Some(season) = parts[1].parse::<u64>().ok() else {
                continue;
            };
            let Some(episode) = parts[2].parse::<u64>().ok() else {
                continue;
            };
            let frac = if *dur > 0.0 {
                (*pos / *dur).clamp(0.0, 1.0)
            } else {
                0.0
            };
            continue_items.push(json!({
                "title_id": tid,
                "name": title.name,
                "type": title.title_type,
                "season": season,
                "episode": episode,
                "progress": frac,
                "watched": false,
            }));
        }

        json!({
            "saved": saved,
            "history": history,
            "marathon": marathon,
            "follows": follows_json,
            "watched_ids": watched_ids,
            "watched_episodes": watched_episodes,
            "library_ids": library_ids,
            "continue": continue_items,
            "theme": self.settings.borrow().theme,
        })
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
            "speed_set" => {
                let v = arg_f64(a, "value")
                    .or_else(|| arg_f64(a, "seconds"))
                    .unwrap_or(1.0)
                    .clamp(0.5, 2.0);
                player.set_speed(v);
            }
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
            "pause_item" | "resume_item" => {
                let title_q = arg_str(&call.arguments, "title").map(str::to_string);
                let season = arg_u64(&call.arguments, "season");
                let episode = arg_u64(&call.arguments, "episode");
                let current_title = self.assistant_current_title();
                let current_ep = self.assistant_current_episode();
                let cur_title =
                    current_title.or_else(|| current_ep.as_ref().map(|(t, _)| t.clone()));
                let current_name = cur_title.as_ref().map(|t| t.name.clone());
                let current_id = cur_title.as_ref().map(|t| t.id);
                let current_season = current_ep.as_ref().map(|(_, e)| e.season);
                let current_episode = current_ep.as_ref().map(|(_, e)| e.episode);
                let query = crate::assistant_media::DownloadQuery {
                    title: title_q.as_deref(),
                    current_title: current_name.as_deref(),
                    current_title_id: current_id,
                    current_season,
                    current_episode,
                    season,
                    episode,
                };
                let records = self.dl_manager.snapshot();
                let resume = action == "resume_item";
                let id = crate::assistant_media::select_download_target(&records, &query, resume)?;
                if resume {
                    self.dl_manager.resume(&id);
                } else {
                    self.dl_manager.pause(&id);
                }
                let detail = records
                    .iter()
                    .find(|r| r.id == id)
                    .map(|r| format!("{} S{} B{}", r.title, r.season, r.episode))
                    .unwrap_or_default();
                self.ops.info(
                    if resume {
                        "İndirme sürdürülüyor"
                    } else {
                        "İndirme duraklatıldı"
                    },
                    &detail,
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
        let old = self.settings.borrow().clone();
        let mut new_s = old.clone();
        crate::assistant_settings::apply_value(&mut new_s, key, value)?;
        *self.settings.borrow_mut() = new_s.clone();
        self.client.save_settings(&new_s);

        if new_s.calendar_watch && !old.calendar_watch {
            self.follow_tick();
        }
        if !new_s.calendar_watch {
            crate::follow_store::stop_daemon();
        }
        if new_s.calendar_watch && new_s.calendar_watch_autostart {
            if let Err(e) = crate::desktop::install_follow_autostart() {
                eprintln!("[WATCH] autostart kurulamadı: {e}");
            }
        } else {
            crate::follow_store::remove_autostart();
        }
        let want_auto = new_s.calendar_watch && new_s.calendar_watch_autostart;
        let had_auto = old.calendar_watch && old.calendar_watch_autostart;
        if want_auto && !had_auto {
            if let Err(e) = crate::desktop::spawn_follow_daemon() {
                eprintln!("[WATCH] {e}");
                self.ops
                    .info("Arka plan takipçisi", &e, Duration::from_secs(5));
            }
        } else if !want_auto && had_auto {
            crate::follow_store::stop_daemon();
            glib::timeout_add_local_once(
                Duration::from_millis(1500),
                crate::follow_store::stop_daemon,
            );
        }

        self.discord_rpc
            .configure(crate::discord_rpc::DiscordConfig {
                enabled: new_s.discord_rpc_enabled,
                socket: new_s.discord_rpc_socket.clone(),
            });
        if new_s.max_parallel_downloads != old.max_parallel_downloads {
            self.dl_manager
                .set_max_parallel(new_s.max_parallel_downloads as usize);
        }
        self.apply_ui_scale();
        crate::theme::set_keyboard_focus_ring(new_s.keyboard_focus_ring);
        self.apply_theme_now(&new_s.theme);
        if new_s.show_home_hero != old.show_home_hero {
            self.home_dirty.set(true);
            self.schedule_layout_rebuild();
        }
        if new_s.cover_quality != old.cover_quality {
            self.ops.info(
                "Kapak kalitesi değişti",
                "Yeni kapaklar için yeniden başlatma gerekebilir.",
                Duration::from_secs(4),
            );
        }
        if new_s.light_mode != old.light_mode {
            self.ops.info(
                "Hafif mod",
                "Yeniden başlatınca geçerli olur.",
                Duration::from_secs(3),
            );
        }
        if new_s.news_font_size != old.news_font_size
            && matches!(self.page_history.borrow().last(), Some(Page::Settings))
        {
            self.show_page(&Page::Settings);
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

    #[test]
    fn recommendation_cards_build_meta_and_reason() {
        let items = vec![json!({
            "id": 42,
            "name": "Frieren",
            "year": 2023,
            "genres": ["Fantastik", "Macera"],
            "rating": 8.9,
            "episodes": 28,
            "reasons": ["Favorilerindeki Fantastik türüne yakın", "Katalog puanı 8.9"]
        })];
        let cards = recommendation_cards(&items);
        assert_eq!(cards.len(), 1);
        assert_eq!(cards[0].id, 42);
        assert_eq!(cards[0].name, "Frieren");
        assert!(cards[0].meta.contains("2023"));
        assert!(cards[0].meta.contains("Fantastik, Macera"));
        assert!(cards[0].meta.contains("★ 8.9"));
        assert!(cards[0].reason.contains("Fantastik"));
    }
}
