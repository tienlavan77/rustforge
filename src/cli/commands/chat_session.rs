//! Persistent inline terminal chat with a Unicode composer and HTTP session lifecycle.
//! Chat terminal inline bền vững với composer Unicode và lifecycle session qua HTTP.

use crate::{
    cli::{
        command::{ChatCommand, ChatSessionCommand},
        project_context::{create_project_cli_pool, resolve_project_context},
    },
    modules::chat_sessions::{model::*, service::new_id},
};
use crossterm::{
    cursor::{MoveTo, Show},
    event::{KeyCode, KeyEventKind, KeyModifiers},
    execute,
    style::{Color, Print, ResetColor, SetBackgroundColor, SetForegroundColor},
    terminal::{Clear, ClearType, disable_raw_mode, enable_raw_mode, size},
};
use reqwest::{Client, Method};
use serde::{Serialize, de::DeserializeOwned};
use std::io::{self, IsTerminal, Write};
use std::{
    collections::VecDeque,
    io::ErrorKind,
    process::{Command, Stdio},
    time::{Duration, Instant},
};
use tokio::sync::mpsc::unbounded_channel;
use unicode_width::UnicodeWidthChar;
mod display_model;
mod inline_renderer;
mod input_broker;
mod live_wait;
mod output;
mod terminal_guard;
mod tui;

type Result<T> = std::result::Result<T, Box<dyn std::error::Error>>;

/// Run explicit lifecycle commands or open the persistent interactive conversation.
/// Chạy lifecycle tường minh hoặc mở hội thoại tương tác bền vững.
pub async fn execute(
    project: Option<u64>,
    session: Option<String>,
    command: Option<ChatCommand>,
) -> Result<()> {
    let base = server_url()?;
    let client = Client::builder()
        .redirect(reqwest::redirect::Policy::none())
        .build()?;
    let token = super::auth::session_token().await?;
    let project = match project {
        Some(project) if project > 0 => project,
        Some(_) => return Err("project-id must be positive".into()),
        None => {
            let pool = create_project_cli_pool().await?;
            resolve_project_context(None, &pool).await?.0
        }
    };
    let root = format!("{}/api/admin/chat/sessions", base.trim_end_matches('/'));
    let selected = match command {
        Some(ChatCommand::Session {
            command: ChatSessionCommand::Create { profile_id, title },
        }) => {
            let item: SessionInfo = request(
                &client,
                &token,
                Method::POST,
                &root,
                Some(&CreateRequest {
                    project_id: project,
                    profile_id,
                    title,
                }),
            )
            .await?;
            println!("{}", serde_json::to_string_pretty(&item)?);
            return Ok(());
        }
        Some(ChatCommand::Session {
            command: ChatSessionCommand::List { page },
        }) => {
            let items: Vec<SessionInfo> = request::<_, ()>(
                &client,
                &token,
                Method::GET,
                &format!("{root}?project_id={project}&page={page}"),
                None,
            )
            .await?;
            println!("{}", serde_json::to_string_pretty(&items)?);
            return Ok(());
        }
        Some(ChatCommand::Session {
            command: ChatSessionCommand::Close { session_id },
        }) => {
            action(&client, &token, &root, project, &session_id, "close").await?;
            println!("Session closed: {session_id}");
            return Ok(());
        }
        Some(ChatCommand::Session {
            command: ChatSessionCommand::Reopen { session_id },
        }) => {
            action(&client, &token, &root, project, &session_id, "reopen").await?;
            println!("Session reopened: {session_id}");
            return Ok(());
        }
        Some(ChatCommand::Session {
            command: ChatSessionCommand::Open { session_id },
        }) => Some(session_id),
        None => session,
    };
    let mut chat_tui = tui::ChatTui::enter()?;
    let broker =
        input_broker::InputBroker::start(io::stdin().is_terminal() && io::stdout().is_terminal());
    if let Some(tui) = chat_tui.as_mut() {
        tui.bind_input(broker.control());
        tui.push(format!("ForgeRust Chat  •  Project {project}"));
        tui.push("::help · F2 xem transcript · ESC/Ctrl+C dừng lượt");
    } else {
        println!("ForgeRust Chat  •  Project {project}");
        println!("────────────────────────────────────────────────────────");
        println!(
            "Commands: ::agent list | ::agent use <id> | ::session new|list|use <id>|delete <id> | ::edit begin|status|diff|discard | ::quit"
        );
        println!(
            "::quit thoát; ::login đăng nhập lại; ::logout đăng xuất; ::retry gửi lại request chưa rõ kết quả."
        );
    }
    let mut preferred_profile_id = None;
    let mut current = match selected {
        Some(id) => {
            let session =
                open_session(&client, &token, &root, project, &id, chat_tui.as_mut()).await?;
            preferred_profile_id = Some(session.profile_id);
            Some(session)
        }
        None => match latest_open(&client, &token, &root, project).await? {
            Some(item) => {
                let session =
                    open_session(&client, &token, &root, project, &item.id, chat_tui.as_mut())
                        .await?;
                preferred_profile_id = Some(session.profile_id);
                Some(session)
            }
            None => None,
        },
    };
    if let Some(tui) = chat_tui.as_mut() {
        if current.is_none() {
            tui.push("Chưa có session. Gửi tin nhắn đầu tiên để tạo; hoặc dùng ::session new.");
        }
    } else {
        if current.is_none() {
            println!("Chưa có session. Gửi tin nhắn đầu tiên để tạo; hoặc dùng ::session new.");
        }
    }
    let (live_sender, mut live_receiver) = unbounded_channel();
    let (list_sender, mut list_receiver) =
        unbounded_channel::<std::result::Result<Vec<String>, String>>();
    let mut listing = false;
    let mut final_segment_emitted = false;
    let mut active_response = false;
    let mut last_output_was_tool = false;
    let mut active_input: Option<MessageRequest> = None;
    let mut active_session: Option<SessionInfo> = None;
    let mut active_task: Option<tokio::task::JoinHandle<()>> = None;
    let mut active_started: Option<Instant> = None;
    let mut cancel_task: Option<tokio::task::JoinHandle<()>> = None;
    let mut queued: VecDeque<String> = VecDeque::new();
    let mut input_history: Vec<String> = Vec::new();
    let mut composer = String::new();
    let mut cursor = 0usize;
    let mut history_index: Option<usize> = None;
    let mut draft = String::new();
    let mut pending_profile_message: Option<String> = None;
    let mut idle_interrupt: Option<Instant> = None;
    if let Some(session) = current.as_ref() {
        input_history = load_prompt_history(&client, &token, &root, project, session).await?;
    }
    if let Some(tui) = chat_tui.as_mut() {
        tui.set_composer(&composer, cursor);
        tui.draw()?;
    } else if broker.interactive() {
        enable_raw_mode()?;
        redraw_input("> ", &composer, cursor)?;
    }

    'chat: loop {
        if let Ok(result) = list_receiver.try_recv() {
            listing = false;
            let text = match result {
                Ok(lines) => format!("Danh sách session:\n{}", lines.join("\n")),
                Err(error) => format!("::session list: {error}"),
            };
            render_chat_output(chat_tui.as_mut(), &text, "> ", &composer, cursor)?;
            active_response = false;
        }
        while let Ok(event) = live_receiver.try_recv() {
            match event {
                live_wait::LiveEvent::Output {
                    request_id,
                    text,
                    final_text,
                    activity,
                    append_to_response,
                    tool_call_id,
                } => {
                    if active_input
                        .as_ref()
                        .is_some_and(|input| input.request_id == request_id)
                    {
                        if let Some(detail) = activity.as_deref() {
                            if let Some(ui) = chat_tui.as_mut() {
                                ui.set_working_detail(Some(detail));
                            }
                        } else if tool_call_id.is_some() {
                            if let Some(ui) = chat_tui.as_mut() {
                                ui.set_working_detail(None);
                            }
                        }
                        if let Some(call) = tool_call_id.as_deref() {
                            active_response = false;
                            last_output_was_tool = true;
                            if let Some(ui) = chat_tui.as_mut() {
                                ui.update_tool(call, &text);
                                ui.set_composer(&composer, cursor);
                                ui.draw()?;
                                continue;
                            }
                        }
                        if append_to_response && last_output_was_tool {
                            active_response = false;
                        }
                        if active_response && append_to_response {
                            if let Some(ui) = chat_tui.as_mut() {
                                ui.append_last(&text);
                                ui.set_composer(&composer, cursor);
                                ui.draw()?;
                            } else {
                                render_chat_output(
                                    chat_tui.as_mut(),
                                    &text,
                                    "> ",
                                    &composer,
                                    cursor,
                                )?;
                            }
                        } else {
                            let text = if append_to_response {
                                format!("\n{text}")
                            } else {
                                text
                            };
                            render_chat_output(chat_tui.as_mut(), &text, "> ", &composer, cursor)?;
                            if append_to_response {
                                active_response = true;
                            }
                        }
                        if append_to_response {
                            last_output_was_tool = false;
                        }
                        if final_text {
                            final_segment_emitted = true;
                        }
                    }
                }
                live_wait::LiveEvent::CancelResult {
                    request_id,
                    accepted,
                } => {
                    if active_input
                        .as_ref()
                        .is_some_and(|input| input.request_id == request_id)
                    {
                        cancel_task = None;
                        let text = if accepted {
                            "Đã gửi yêu cầu dừng; đang chờ kết quả lượt hiện tại…"
                        } else {
                            "Chưa xác nhận yêu cầu dừng; vẫn theo dõi lượt hiện tại. Nhấn ESC để thử lại."
                        };
                        render_chat_output(chat_tui.as_mut(), text, "> ", &composer, cursor)?;
                        active_response = false;
                    }
                }
                live_wait::LiveEvent::Finished { request_id, result } => {
                    if !active_input
                        .as_ref()
                        .is_some_and(|input| input.request_id == request_id)
                    {
                        continue;
                    }
                    active_task = None;
                    if let Some(task) = cancel_task.take() {
                        task.abort();
                    }
                    active_input = None;
                    active_session = None;
                    if let Some(ui) = chat_tui.as_mut() {
                        ui.set_working(None);
                    }
                    let elapsed = active_started
                        .take()
                        .map(|started| started.elapsed())
                        .unwrap_or_default();
                    let text = match result {
                        Ok(turn) => {
                            if let Some(session) = &mut current {
                                session.last_sequence = session.last_sequence.max(turn.sequence);
                                if session.title.is_none() {
                                    session.title = Some(
                                        turn.owner
                                            .content
                                            .lines()
                                            .next()
                                            .unwrap_or_default()
                                            .trim()
                                            .chars()
                                            .take(160)
                                            .collect(),
                                    );
                                    if let Some(ui) = chat_tui.as_mut() {
                                        ui.set_session_title(session.title.as_deref());
                                    }
                                }
                            }
                            if let Some(agent) = turn.agent {
                                let footer = turn
                                    .usage
                                    .as_ref()
                                    .or(agent.usage.as_ref())
                                    .map(|u| format!("\n\n{}", u.footer()))
                                    .unwrap_or_else(|| {
                                        format!(
                                            "\n\n[time: {:.1}s | usage: unavailable]",
                                            elapsed.as_secs_f64()
                                        )
                                    });
                                if final_segment_emitted {
                                    if let Some(ui) = chat_tui.as_mut() {
                                        ui.append_last(footer);
                                        ui.set_composer(&composer, cursor);
                                        ui.draw()?;
                                    }
                                    None
                                } else {
                                    Some(format!("{}{}", agent_entry(&agent.content), footer))
                                }
                            } else {
                                Some(format!(
                                    "Lượt {}: {} ({}){}",
                                    turn.sequence,
                                    turn.status,
                                    turn.error_code.as_deref().unwrap_or("pending"),
                                    turn.usage
                                        .as_ref()
                                        .map(|u| format!("\n\n{}", u.footer()))
                                        .unwrap_or_default()
                                ))
                            }
                        }
                        Err(error) => {
                            Some(format!("Chat failed: {error}. Request ID: {request_id}"))
                        }
                    };
                    final_segment_emitted = false;
                    active_response = false;
                    last_output_was_tool = false;
                    if let Some(text) = text {
                        render_chat_output(chat_tui.as_mut(), &text, "> ", &composer, cursor)?;
                    }
                }
            }
        }

        // Drain an input burst in order, then paint once. Bound the batch so
        // agent output still gets a turn even while the user scrolls.
        if !broker.interactive() && (active_input.is_some() || listing) {
            tokio::time::sleep(Duration::from_millis(8)).await;
            continue;
        }
        let mut had_input = false;
        let mut redraw = false;
        for _ in 0..if broker.interactive() { 64 } else { 1 } {
            let Some(event) = broker.try_recv() else {
                break;
            };
            had_input = true;
            match event {
                input_broker::InputEvent::Key(key) if key.kind != KeyEventKind::Release => {
                    redraw = true;
                    match key.code {
                        KeyCode::Char('c')
                            if key.modifiers.contains(KeyModifiers::CONTROL)
                                && active_input.is_none() =>
                        {
                            if composer.is_empty()
                                && idle_interrupt
                                    .is_some_and(|at| at.elapsed() < Duration::from_secs(2))
                            {
                                break 'chat;
                            }
                            composer.clear();
                            cursor = 0;
                            history_index = None;
                            idle_interrupt = Some(Instant::now());
                        }
                        KeyCode::F(2)
                            if key.modifiers.is_empty()
                                || key.modifiers.contains(KeyModifiers::CONTROL) =>
                        {
                            if let Some(ui) = chat_tui.as_mut() {
                                if ui.is_native_copy() {
                                    ui.resume_from_pager()?;
                                    redraw = true;
                                } else {
                                    open_transcript_pager(ui, &broker)?;
                                    redraw = true;
                                }
                            }
                        }
                        KeyCode::Esc | KeyCode::Char('c')
                            if key.code == KeyCode::Esc
                                || key.modifiers.contains(KeyModifiers::CONTROL) =>
                        {
                            if let Some(ui) = chat_tui.as_mut() {
                                if ui.is_native_copy() {
                                    ui.resume_from_pager()?;
                                    redraw = true;
                                    continue;
                                }
                            }
                            if let (Some(input), Some(session)) = (&active_input, &active_session) {
                                let cancel_url = format!(
                                    "{root}/{}/cancel?project_id={project}&request_id={}",
                                    session.id, input.request_id
                                );
                                if cancel_task.is_some() {
                                    continue;
                                }
                                let (client, token, sender, request_id) = (
                                    client.clone(),
                                    token.clone(),
                                    live_sender.clone(),
                                    input.request_id.clone(),
                                );
                                cancel_task = Some(tokio::spawn(async move {
                                    let accepted = matches!(
                                        tokio::time::timeout(
                                            Duration::from_secs(5),
                                            request::<bool, ()>(
                                                &client,
                                                &token,
                                                Method::POST,
                                                &cancel_url,
                                                None
                                            )
                                        )
                                        .await,
                                        Ok(Ok(_))
                                    );
                                    let _ = sender.send(live_wait::LiveEvent::CancelResult {
                                        request_id,
                                        accepted,
                                    });
                                }));
                                render_chat_output(
                                    chat_tui.as_mut(),
                                    "Đang yêu cầu dừng lượt hiện tại…",
                                    "> ",
                                    &composer,
                                    cursor,
                                )?;
                                active_response = false;
                            }
                        }
                        KeyCode::Enter
                            if key
                                .modifiers
                                .intersects(KeyModifiers::SHIFT | KeyModifiers::ALT) =>
                        {
                            if chat_tui.as_ref().is_some_and(|ui| ui.is_native_copy()) {
                                continue;
                            }
                            composer.insert(cursor, '\n');
                            cursor += 1;
                            history_index = None;
                        }
                        KeyCode::Char('j') if key.modifiers.contains(KeyModifiers::CONTROL) => {
                            composer.insert(cursor, '\n');
                            cursor += 1;
                            history_index = None;
                        }
                        KeyCode::Enter => {
                            if chat_tui.as_ref().is_some_and(|ui| ui.is_native_copy()) {
                                continue;
                            }
                            let line = std::mem::take(&mut composer);
                            cursor = 0;
                            history_index = None;
                            if !line.trim().is_empty() && input_history.last() != Some(&line) {
                                input_history.push(line.clone());
                            }
                            let line = line.trim().to_owned();
                            if line.starts_with("::") {
                                active_response = false;
                                if line == "::quit" {
                                    if active_input.is_some() {
                                        if let Some(ui) = chat_tui.as_mut() {
                                            ui.set_working_detail(Some(
                                                "Agent đang chạy — nhấn Esc để dừng trước khi thoát",
                                            ));
                                            ui.set_composer(&composer, cursor);
                                            ui.draw()?;
                                        }
                                        continue;
                                    }
                                    break 'chat;
                                }
                                render_chat_output(
                                    chat_tui.as_mut(),
                                    &format!("Đang xử lý lệnh local: {line}"),
                                    "> ",
                                    &composer,
                                    cursor,
                                )?;
                                if line.split_whitespace().eq(["::session", "list"]) {
                                    if !listing {
                                        listing = true;
                                        let (client, token, root, current, sender) = (
                                            client.clone(),
                                            token.clone(),
                                            root.clone(),
                                            current.clone(),
                                            list_sender.clone(),
                                        );
                                        tokio::spawn(async move {
                                            let result = match tokio::time::timeout(
                                                std::time::Duration::from_secs(15),
                                                list_sessions(
                                                    &client,
                                                    &token,
                                                    &root,
                                                    project,
                                                    current.as_ref(),
                                                ),
                                            )
                                            .await
                                            {
                                                Ok(result) => result,
                                                Err(_) => {
                                                    Err("Server không trả lời trong 15 giây."
                                                        .into())
                                                }
                                            };
                                            let _ = sender.send(result);
                                        });
                                    }
                                } else if line == "::retry" {
                                    render_chat_output(
                                        chat_tui.as_mut(),
                                        "Retry is not available without a persisted request.",
                                        "> ",
                                        &composer,
                                        cursor,
                                    )?;
                                } else if let Err(error) = dispatch_local_command(
                                    &client,
                                    &token,
                                    &root,
                                    project,
                                    &mut current,
                                    &mut preferred_profile_id,
                                    &line,
                                    &broker,
                                    chat_tui.as_mut(),
                                )
                                .await
                                {
                                    render_chat_output(
                                        chat_tui.as_mut(),
                                        &format!("Local command failed: {error}"),
                                        "> ",
                                        &composer,
                                        cursor,
                                    )?;
                                }
                                if line.starts_with("::session") {
                                    input_history = match current.as_ref() {
                                        Some(session) => load_prompt_history(
                                            &client, &token, &root, project, session,
                                        )
                                        .await
                                        .unwrap_or_default(),
                                        None => Vec::new(),
                                    };
                                    history_index = None;
                                    draft.clear();
                                }
                                continue;
                            }
                            if pending_profile_message.is_some() && !line.is_empty() {
                                match line.parse::<u64>().ok().filter(|id| *id > 0) {
                                    Some(profile_id) => {
                                        let message =
                                            pending_profile_message.take().unwrap_or_default();
                                        match create_session(
                                            &client, &token, &root, project, profile_id,
                                        )
                                        .await
                                        {
                                            Ok(session) => {
                                                current = Some(session.clone());
                                                render_chat_output(
                                                    chat_tui.as_mut(),
                                                    &format!("Đã tạo session: {}", session.id),
                                                    "> ",
                                                    &composer,
                                                    cursor,
                                                )?;
                                                queued.push_back(message);
                                            }
                                            Err(error) => render_chat_output(
                                                chat_tui.as_mut(),
                                                &format!("Không tạo được session: {error}"),
                                                "> ",
                                                &composer,
                                                cursor,
                                            )?,
                                        }
                                    }
                                    None => render_chat_output(
                                        chat_tui.as_mut(),
                                        "Agent profile ID phải là số dương; thử lại:",
                                        "> ",
                                        &composer,
                                        cursor,
                                    )?,
                                }
                                continue;
                            }
                            if !line.is_empty() {
                                render_chat_output(
                                    chat_tui.as_mut(),
                                    &user_entry(&line),
                                    "> ",
                                    &composer,
                                    cursor,
                                )?;
                                if current.is_none() && pending_profile_message.is_none() {
                                    pending_profile_message = Some(line);
                                    render_chat_output(
                                        chat_tui.as_mut(),
                                        "Chưa có session. Nhập Agent profile ID rồi Enter:",
                                        "> ",
                                        &composer,
                                        cursor,
                                    )?;
                                } else {
                                    queued.push_back(line);
                                }
                            }
                        }
                        KeyCode::Backspace if cursor > 0 => {
                            let n = composer[..cursor]
                                .chars()
                                .next_back()
                                .map(char::len_utf8)
                                .unwrap_or(1);
                            composer.drain(cursor - n..cursor);
                            cursor -= n;
                        }
                        KeyCode::Delete if cursor < composer.len() => {
                            let n = composer[cursor..]
                                .chars()
                                .next()
                                .map(char::len_utf8)
                                .unwrap_or(1);
                            composer.drain(cursor..cursor + n);
                        }
                        KeyCode::Left if cursor > 0 => {
                            cursor = composer[..cursor]
                                .char_indices()
                                .next_back()
                                .map(|(i, _)| i)
                                .unwrap_or(0);
                        }
                        KeyCode::Right if cursor < composer.len() => {
                            cursor += composer[cursor..]
                                .chars()
                                .next()
                                .map(char::len_utf8)
                                .unwrap_or(1);
                        }
                        KeyCode::Up if composer.contains('\n') => {
                            cursor = move_vertical(&composer, cursor, false);
                        }
                        KeyCode::Down if composer.contains('\n') => {
                            cursor = move_vertical(&composer, cursor, true);
                        }
                        KeyCode::Home => cursor = line_start(&composer, cursor),
                        KeyCode::End => cursor = line_end(&composer, cursor),
                        KeyCode::Up if !input_history.is_empty() => {
                            if history_index.is_none() {
                                draft = composer.clone();
                            }
                            history_index = Some(
                                history_index
                                    .map_or(input_history.len() - 1, |i| i.saturating_sub(1)),
                            );
                            composer = input_history[history_index.unwrap()].clone();
                            cursor = composer.len();
                        }
                        KeyCode::Down => match history_index {
                            Some(i) if i + 1 < input_history.len() => {
                                history_index = Some(i + 1);
                                composer = input_history[i + 1].clone();
                                cursor = composer.len();
                            }
                            Some(_) => {
                                history_index = None;
                                composer = draft.clone();
                                cursor = composer.len();
                            }
                            None => {}
                        },
                        KeyCode::Char(ch)
                            if !ch.is_control()
                                && !key
                                    .modifiers
                                    .intersects(KeyModifiers::CONTROL | KeyModifiers::ALT) =>
                        {
                            composer.insert(cursor, ch);
                            cursor += ch.len_utf8();
                        }
                        _ => {}
                    }
                }
                input_broker::InputEvent::Paste(text) => {
                    redraw = true;
                    let text = text.replace('\r', "");
                    composer.insert_str(cursor, &text);
                    cursor += text.len();
                }
                input_broker::InputEvent::Mouse(event) => {
                    if chat_tui.as_ref().is_some_and(|ui| !ui.is_native_copy()) {
                        if let Some(ui) = chat_tui.as_mut() {
                            redraw |= ui.mouse(event);
                        }
                    }
                }
                input_broker::InputEvent::Eof => break 'chat,
                input_broker::InputEvent::Resize(_, _) => redraw = true,
                _ => {}
            }
        }
        if redraw && !chat_tui.as_ref().is_some_and(|ui| ui.is_native_copy()) {
            if let Some(tui) = chat_tui.as_mut() {
                tui.set_composer(&composer, cursor);
                tui.draw()?;
            } else if broker.interactive() {
                redraw_input("> ", &composer, cursor)?;
            }
        }

        if active_input.is_none() {
            if let Some(line) = queued.pop_front() {
                let Some(session) = current.as_ref().cloned() else {
                    pending_profile_message.get_or_insert(line);
                    render_chat_output(
                        chat_tui.as_mut(),
                        "Chưa có session. Nhập Agent profile ID rồi Enter:",
                        "> ",
                        &composer,
                        cursor,
                    )?;
                    continue;
                };
                let input = MessageRequest {
                    content: line,
                    request_id: new_id()?,
                };
                final_segment_emitted = false;
                active_response = false;
                last_output_was_tool = false;
                active_started = Some(Instant::now());
                if let Some(ui) = chat_tui.as_mut() {
                    ui.set_working(active_started);
                }
                active_input = Some(MessageRequest {
                    content: input.content.clone(),
                    request_id: input.request_id.clone(),
                });
                active_session = Some(session.clone());
                let sender = live_sender.clone();
                active_task = Some(tokio::spawn(live_wait::run(
                    client.clone(),
                    token.clone(),
                    root.clone(),
                    project,
                    session,
                    input,
                    sender,
                )));
            }
        }
        if active_started.is_some() {
            if let Some(ui) = chat_tui.as_mut() {
                if ui.tick_working() && !ui.is_native_copy() {
                    ui.set_composer(&composer, cursor);
                    ui.draw()?;
                }
            }
            tokio::time::sleep(Duration::from_millis(100)).await;
        } else if !had_input {
            tokio::time::sleep(Duration::from_millis(8)).await;
        }
    }
    if broker.interactive() {
        let _ = disable_raw_mode();
    }
    if let Some(task) = active_task.take() {
        task.abort();
    }
    if let Some(task) = cancel_task.take() {
        task.abort();
    }
    drop(broker);
    drop(chat_tui);
    if let Some(session) = current {
        println!(
            "Đã thoát. Session được giữ: {}. Gõ forgerust để tiếp tục.",
            session.id
        );
    } else {
        println!("Đã thoát.");
    }
    Ok(())
}

/// Find the newest open session across bounded pages, including after many closed sessions.
/// Tìm session mở mới nhất qua trang bounded, kể cả có nhiều session đã đóng.
async fn latest_open(
    client: &Client,
    token: &str,
    root: &str,
    project: u64,
) -> Result<Option<SessionInfo>> {
    let mut page = 1u64;
    let mut newest: Option<SessionInfo> = None;
    loop {
        let items: Vec<SessionInfo> = request::<_, ()>(
            client,
            token,
            Method::GET,
            &format!("{root}?project_id={project}&page={page}"),
            None,
        )
        .await?;
        for item in items.iter().filter(|item| item.status == "open") {
            if newest
                .as_ref()
                .is_none_or(|current| item.last_sequence > current.last_sequence)
            {
                newest = Some(item.clone());
            }
        }
        if items.len() < 50 {
            return Ok(newest);
        }
        page = page.checked_add(1).ok_or("Session page overflow")?;
    }
}

/// Verify an owned session, restore its exchanges and mark it most recently selected.
/// Xác minh session thuộc owner, khôi phục trao đổi và đánh dấu vừa chọn gần nhất.
async fn open_session(
    client: &Client,
    token: &str,
    root: &str,
    project: u64,
    id: &str,
    mut tui: Option<&mut tui::ChatTui>,
) -> Result<SessionInfo> {
    crate::modules::chat_sessions::validate_id(id)?;
    let history: SessionHistory = request::<_, ()>(
        client,
        token,
        Method::GET,
        &format!("{root}/{id}?project_id={project}"),
        None::<&()>,
    )
    .await?;
    if history.session.status != "open" {
        return Err("Session đã đóng; dùng chat session reopen trước.".into());
    }
    // The history request already verified and opened this session path.
    // Request history đã xác minh session đang mở; không lấy lock reopen lần hai.
    if let Some(ui) = tui.as_deref_mut() {
        ui.push(format!("Session: {id}"));
    } else {
        println!("Session: {id}");
    }
    let name = agent_name(client, token, root, history.session.profile_id).await;
    if let Some(ui) = tui.as_deref_mut() {
        let label = agent_label(client, token, root, history.session.profile_id).await;
        ui.set_context(
            &label,
            &history.session.id,
            history.session.title.as_deref(),
        );
    }
    if !history.turns.is_empty() {
        if history.timeline_available {
            display_timeline(
                client,
                token,
                root,
                project,
                id,
                &name,
                None,
                tui.as_deref_mut(),
            )
            .await?;
        } else {
            for turn in &history.turns {
                if let Some(ui) = tui.as_deref_mut() {
                    ui.push(user_entry(&turn.owner.content));
                    if let Some(agent) = &turn.agent {
                        ui.push(agent_entry(&agent.content));
                        if let Some(usage) = turn.usage.as_ref().or(agent.usage.as_ref()) {
                            ui.push(usage.footer());
                        }
                    }
                } else {
                    display_turn(turn, &name);
                }
            }
        }
    }
    Ok(history.session)
}

/// Load the most recent owner prompts from the durable session transcript.
/// Nạp các prompt gần nhất của owner từ transcript session bền vững.
async fn load_prompt_history(
    client: &Client,
    token: &str,
    root: &str,
    project: u64,
    session: &SessionInfo,
) -> Result<Vec<String>> {
    let history: SessionHistory = request(
        client,
        token,
        Method::GET,
        &format!("{root}/{}?project_id={project}", session.id),
        None::<&()>,
    )
    .await?;
    let mut prompts = Vec::new();
    for turn in history.turns {
        let prompt = turn.owner.content;
        if !prompt.trim().is_empty() && prompts.last() != Some(&prompt) {
            prompts.push(prompt);
        }
    }
    if prompts.len() > 100 {
        prompts.drain(..prompts.len() - 100);
    }
    Ok(prompts)
}

/// Create only on first message or explicit new, inheriting the current profile when present.
/// Chỉ tạo khi có tin đầu hoặc lệnh new, kế thừa profile hiện tại nếu có.
async fn create_session(
    client: &Client,
    token: &str,
    root: &str,
    project: u64,
    profile_id: u64,
) -> Result<SessionInfo> {
    let item: SessionInfo = request(
        client,
        token,
        Method::POST,
        root,
        Some(&CreateRequest {
            project_id: project,
            profile_id,
            title: None,
        }),
    )
    .await?;
    Ok(item)
}

/// Dispatch a local command without forwarding it to the provider.
/// Điều phối lệnh local mà không chuyển nội dung sang provider.
async fn dispatch_local_command(
    client: &Client,
    token: &str,
    root: &str,
    project: u64,
    current: &mut Option<SessionInfo>,
    preferred_profile_id: &mut Option<u64>,
    line: &str,
    broker: &input_broker::InputBroker,
    mut tui: Option<&mut tui::ChatTui>,
) -> Result<()> {
    let output = if matches!(line.trim(), "::help" | "::help --help" | "::?") {
        vec![interactive_help()]
    } else if line.starts_with("::session") {
        session_command(
            client,
            token,
            root,
            project,
            current,
            preferred_profile_id,
            line,
            broker,
        )
        .await?
    } else if line.starts_with("::edit") {
        edit_command(client, token, root, project, current, line).await?
    } else if line.starts_with("::agent") {
        agent_command(
            client,
            token,
            root,
            project,
            current,
            preferred_profile_id,
            line,
        )
        .await?
    } else {
        return Err(format!("Unknown command: {line}").into());
    };
    if let (Some(ui), Some(session)) = (tui.as_deref_mut(), current.as_ref()) {
        let name = agent_label(client, token, root, session.profile_id).await;
        ui.set_context(&name, &session.id, session.title.as_deref());
    }
    if let Some(ui) = tui {
        ui.push(format!("Local command completed: {line}"));
        for item in output {
            ui.push(item);
        }
    } else {
        for item in output {
            println!("{item}");
        }
    }
    Ok(())
}

/// Return the complete bounded help text for interactive chat commands.
/// Trả hướng dẫn đầy đủ và bounded cho các lệnh chat interactive.
fn interactive_help() -> String {
    "Commands:\n  ::help | ::?\n  ::session --help\n  ::session new\n  ::session list\n  ::session use <session_id>\n  ::session delete <session_id>\n  ::agent --help\n  ::agent list\n  ::agent use <profile_id>\n  ::edit --help\n  ::edit begin|status|diff [path]|review|commit|discard\n  ::quit\n\nAgent và session độc lập: ::agent use đổi agent của session hiện tại; ::session new mới tạo session.".into()
}

/// Dispatch local edit lifecycle commands without forwarding them to the provider.
/// Xử lý lệnh edit local mà không chuyển tới provider.
async fn edit_command(
    client: &Client,
    token: &str,
    root: &str,
    project: u64,
    current: &Option<SessionInfo>,
    line: &str,
) -> Result<Vec<String>> {
    let id = current.as_ref().ok_or("Chưa chọn session")?.id.clone();
    let words = line.split_whitespace().collect::<Vec<_>>();
    let (name, args) = match words.as_slice() {
        ["::edit", "--help"] | ["::edit", "help"] => {
            return Ok(vec!["Dùng: ::edit begin | ::edit status | ::edit diff [path] | ::edit review | ::edit commit | ::edit discard".into()]);
        }
        ["::edit", "status"] => ("edit_status", serde_json::json!({})),
        ["::edit", "diff"] => ("edit_diff", serde_json::json!({})),
        ["::edit", "diff", path] => ("edit_diff", serde_json::json!({"path":path})),
        ["::edit", "discard"] => ("edit_discard", serde_json::json!({})),
        ["::edit", "begin"] => ("edit_begin", serde_json::json!({})),
        ["::edit", "review"] => {
            let value: serde_json::Value = request(
                client,
                token,
                Method::POST,
                &format!("{root}/{id}/edits/review?project_id={project}"),
                Some(&()),
            )
            .await?;
            return Ok(vec![value.to_string()]);
        }
        ["::edit", "commit"] => {
            let review: serde_json::Value = request(
                client,
                token,
                Method::POST,
                &format!("{root}/{id}/edits/review?project_id={project}"),
                Some(&()),
            )
            .await?;
            let body = serde_json::json!({"generation":review["generation"],"fingerprint":review["fingerprint"]});
            let committed: serde_json::Value = request(
                client,
                token,
                Method::POST,
                &format!("{root}/{id}/edits/commit?project_id={project}"),
                Some(&body),
            )
            .await?;
            return Ok(vec![committed.to_string()]);
        }
        _ => {
            return Ok(vec![
                "Dùng: ::edit begin|status|diff [path]|review|commit|discard".into(),
            ]);
        }
    };
    let value: serde_json::Value = request(
        client,
        token,
        Method::POST,
        &format!("{root}/{id}/edits?project_id={project}"),
        Some(&serde_json::json!({"name":name,"arguments":args})),
    )
    .await?;
    Ok(vec![value.to_string()])
}

/// Fetch session pages without touching the terminal or changing the current session.
/// Tải các trang session mà không ghi terminal hay đổi session hiện tại.
async fn list_sessions(
    client: &Client,
    token: &str,
    root: &str,
    project: u64,
    current: Option<&SessionInfo>,
) -> std::result::Result<Vec<String>, String> {
    let mut output = Vec::new();
    let mut page = 1u64;
    let mut ordinal = 0usize;
    loop {
        let items: Vec<SessionInfo> = request::<_, ()>(
            client,
            token,
            Method::GET,
            &format!("{root}?project_id={project}&page={page}"),
            None,
        )
        .await
        .map_err(|error| error.to_string())?;
        for item in &items {
            ordinal += 1;
            let mark = if current.is_some_and(|active| active.id == item.id) {
                "*"
            } else {
                " "
            };
            output.push(format!(
                "{ordinal:>2}. {mark} {}  {}  profile={}  {}",
                item.id,
                item.status,
                item.profile_id,
                item.title.as_deref().unwrap_or("")
            ));
        }
        if items.len() < 50 {
            break;
        }
        page = page.checked_add(1).ok_or("Session page overflow")?;
    }
    if output.is_empty() {
        output.push("Không có session.".into());
    }
    Ok(output)
}

/// Resolve a session ID or its one-based number from the bounded session list.
/// Phân giải session ID hoặc số thứ tự bắt đầu từ một trong danh sách bounded.
async fn resolve_session_selector(
    client: &Client,
    token: &str,
    root: &str,
    project: u64,
    selector: &str,
) -> Result<String> {
    if crate::modules::chat_sessions::validate_id(selector).is_ok() {
        return Ok(selector.to_owned());
    }
    let ordinal: usize = selector
        .parse()
        .map_err(|_| "Session phải là số thứ tự hoặc 12 ký tự session ID".to_owned())?;
    if ordinal == 0 {
        return Err("Số thứ tự session bắt đầu từ 1".into());
    }
    let mut page = 1u64;
    let mut seen = 0usize;
    loop {
        let items: Vec<SessionInfo> = request::<_, ()>(
            client,
            token,
            Method::GET,
            &format!("{root}?project_id={project}&page={page}"),
            None,
        )
        .await
        .map_err(|error| error.to_string())?;
        let page_len = items.len();
        for item in items {
            seen += 1;
            if seen == ordinal {
                return Ok(item.id);
            }
        }
        if seen >= ordinal || page_len < 50 {
            return Err(format!("Không tìm thấy session số {ordinal}").into());
        }
        page = page
            .checked_add(1)
            .ok_or("Session page overflow".to_owned())?;
    }
}

/// Apply terminal lifecycle commands without forwarding command text to the provider.
/// Xử lý lệnh lifecycle terminal và không chuyển text lệnh tới provider.
async fn session_command(
    client: &Client,
    token: &str,
    root: &str,
    project: u64,
    current: &mut Option<SessionInfo>,
    preferred_profile_id: &mut Option<u64>,
    line: &str,
    _broker: &input_broker::InputBroker,
) -> Result<Vec<String>> {
    let mut output = Vec::new();
    let words = line.split_whitespace().collect::<Vec<_>>();
    match words.as_slice() {
        ["::session", "--help"] | ["::session", "help"] => output.push("Dùng: ::session new | ::session list | ::session use <session_id> | ::session delete <session_id>".into()),
        ["::session", "new"] => {
            let item = create_session(
                client,
                token,
                root,
                project,
                match preferred_profile_id.or_else(|| current.as_ref().map(|item| item.profile_id))
                {
                    Some(profile_id) => profile_id,
                    None => {
                        return Err("Chưa có session; gửi tin nhắn đầu tiên để chọn profile".into());
                    }
                },
            )
            .await?;
            *current = Some(item);
            *preferred_profile_id = current.as_ref().map(|item| item.profile_id);
        }
        ["::session", "use", selector] => {
            let id = resolve_session_selector(client, token, root, project, selector).await?;
            let item = open_session(client, token, root, project, &id, None).await?;
            *current = Some(item);
        }
        ["::session", "delete", selector] => {
            let id = resolve_session_selector(client, token, root, project, selector).await?;
            let response = super::auth::authorized_send(
                client.delete(format!("{root}/{id}?project_id={project}")),
                token,
            )
            .await?;
            if !response.status().is_success() {
                return Err(format!("Session delete failed: HTTP {}", response.status()).into());
            }
            output.push(format!("Đã xóa session và lịch sử: {id}"));
            if current.as_ref().is_some_and(|item| item.id == id) {
                *current = None;
                output.push(
                    "Chưa chọn session. Dùng ::session use <id>, ::session new hoặc gửi tin nhắn mới."
                        .to_owned(),
                );
            }
        }
        _ => output.push(
            "Dùng: ::session new | ::session list | ::session use <id> | ::session delete <id>"
                .to_owned(),
        ),
    }
    Ok(output)
}

/// Switch the active agent for the current session, or set the default for the next new session.
/// Đổi agent của session hiện tại, hoặc đặt mặc định cho session mới kế tiếp.
async fn agent_command(
    client: &Client,
    token: &str,
    root: &str,
    _project: u64,
    current: &mut Option<SessionInfo>,
    preferred_profile_id: &mut Option<u64>,
    line: &str,
) -> Result<Vec<String>> {
    let mut output = Vec::new();
    #[derive(serde::Deserialize)]
    struct Profile {
        id: u64,
        name: String,
        provider: String,
        model: String,
        enabled: bool,
    }
    #[derive(serde::Deserialize)]
    struct Page {
        items: Vec<Profile>,
        total: u64,
    }
    let base = root.trim_end_matches("/chat/sessions");
    let words: Vec<_> = line.split_whitespace().collect();
    match words.as_slice() {
        ["::agent", "--help"] | ["::agent", "help"] => output.push("Dùng: ::agent list | ::agent use <profile_id>. Agent use đổi agent của session hiện tại; nếu chưa có session thì áp dụng cho session mới.".into()),
        ["::agent"] | ["::agent", "list"] => {
            let mut page = 1u64;
            let mut received = 0u64;
            loop {
                let profiles: Page = request::<_, ()>(
                    client,
                    token,
                    Method::GET,
                    &format!("{base}/agents?page={page}&limit=50"),
                    None,
                )
                .await?;
                if page == 1 {
                    output.push("ID · Agent · Provider · Model · Trạng thái".to_owned());
                }
                let count = profiles.items.len();
                for profile in profiles.items {
                    output.push(format!(
                        "{}{} · {} · {} · {} · {}",
                        if current.as_ref().is_some_and(|s| s.profile_id == profile.id) {
                            "* "
                        } else {
                            "  "
                        },
                        profile.id,
                        safe_chat_text(&profile.name),
                        safe_chat_text(&profile.provider),
                        safe_chat_text(&profile.model),
                        if profile.enabled {
                            "enabled"
                        } else {
                            "disabled"
                        }
                    ));
                }
                received += count as u64;
                if count == 0 || received >= profiles.total {
                    break;
                }
                page = page.checked_add(1).ok_or("Agent page overflow")?;
                if page > 200 {
                    return Err("Too many profiles; use profile CLI pagination".into());
                }
            }
        }
        ["::agent", "use", id] => {
            let id: u64 = id.parse().map_err(|_| "Agent ID phải là số dương")?;
            if id == 0 {
                return Err("Agent ID phải là số dương".into());
            }
            let profile: Profile = request::<_, ()>(
                client,
                token,
                Method::GET,
                &format!("{base}/agents/{id}"),
                None,
            )
            .await?;
            if profile.id != id || !profile.enabled {
                return Err("Agent không khả dụng hoặc đang disabled".into());
            }
            if let Some(session) = current.as_mut() {
                let updated: SessionInfo = request(
                    client,
                    token,
                    Method::POST,
                    &format!("{root}/{}/agent?project_id={_project}", session.id),
                    Some(&serde_json::json!({"profile_id": id})),
                )
                .await?;
                *session = updated;
                *preferred_profile_id = Some(id);
                output.push(format!(
                    "Đã chuyển session hiện tại sang agent: {} (#{id}).",
                    safe_chat_text(&profile.name)
                ));
            } else {
                *preferred_profile_id = Some(id);
                output.push(format!(
                    "Đã chọn agent: {} (#{id}) cho session mới.",
                    safe_chat_text(&profile.name)
                ));
            }
        }
        _ => output.push("Dùng: ::agent list | ::agent use <profile_id>".to_owned()),
    }
    Ok(output)
}

/// Read the profile display name without making a metadata failure block chat.
/// Đọc tên profile; lỗi metadata không chặn hội thoại.
async fn agent_name(client: &Client, token: &str, root: &str, profile_id: u64) -> String {
    let base = root.trim_end_matches("/chat/sessions");
    let result = request::<serde_json::Value, ()>(
        client,
        token,
        Method::GET,
        &format!("{base}/agents/{profile_id}"),
        None,
    )
    .await;
    result
        .ok()
        .and_then(|profile| {
            profile
                .get("name")
                .and_then(|value| value.as_str())
                .map(|name| {
                    name.chars()
                        .filter(|ch| !ch.is_control())
                        .collect::<String>()
                })
        })
        .filter(|name| !name.is_empty())
        .unwrap_or_else(|| format!("Profile #{profile_id}"))
}

/// Read display metadata without allowing it to change the selected agent or session.
/// Đọc metadata hiển thị, không cho đổi agent hoặc session đã chọn.
async fn agent_label(client: &Client, token: &str, root: &str, profile_id: u64) -> String {
    let base = root.trim_end_matches("/chat/sessions");
    let profile = request::<serde_json::Value, ()>(
        client,
        token,
        Method::GET,
        &format!("{base}/agents/{profile_id}"),
        None,
    )
    .await
    .ok();
    let field = |key: &str, fallback: &str| {
        safe_chat_text(
            profile
                .as_ref()
                .and_then(|p| p[key].as_str())
                .filter(|s| !s.is_empty())
                .unwrap_or(fallback),
        )
    };
    format!(
        "{} - {} - {}",
        field("name", &format!("Profile #{profile_id}")),
        field("model", "unknown"),
        field("effort", "default")
    )
}

/// Render each exchange with a blank line between speakers and after the reply.
/// Hiển thị mỗi lượt với dòng trống giữa hai bên và sau câu trả lời.
fn display_turn(turn: &ChatTurn, _name: &str) {
    output::print(&format!("> {}\n", turn.owner.content));
    if let Some(agent) = &turn.agent {
        output::print(&agent.content);
        if let Some(usage) = turn.usage.as_ref().or(agent.usage.as_ref()) {
            output::print(&format!("\n\n{}", usage.footer()));
        }
    } else {
        println!(
            "Lượt {}: {} ({})",
            turn.sequence,
            turn.status,
            turn.error_code.as_deref().unwrap_or("pending")
        );
    }
    println!();
}

/// Send bounded typed JSON without client timeout, redirects or raw error bodies.
/// Gửi JSON typed bounded không timeout client, redirect hoặc body lỗi thô.
async fn request<T: DeserializeOwned, B: Serialize>(
    client: &Client,
    token: &str,
    method: Method,
    url: &str,
    body: Option<&B>,
) -> Result<T> {
    let mut builder = client.request(method, url);
    if let Some(body) = body {
        builder = builder.json(body);
    }
    let mut response = super::auth::authorized_send(builder, token).await?;
    let status = response.status();
    if !status.is_success() {
        let hint = match status.as_u16() {
            401 => "token hết hạn hoặc không hợp lệ; dùng ::login",
            404 => "kiểm tra session, project hoặc profile",
            409 => "session đang bận/đóng hoặc file cần đối soát; thử mở lại",
            400 | 422 => "kiểm tra input và cấu hình profile",
            _ => "kiểm tra trạng thái server/provider",
        };
        let body = response.text().await.unwrap_or_default();
        let detail = serde_json::from_str::<serde_json::Value>(&body)
            .ok()
            .and_then(|value| {
                value
                    .get("error")
                    .and_then(|error| error.get("message").or_else(|| error.get("code")))
                    .and_then(serde_json::Value::as_str)
                    .map(str::to_owned)
            })
            .filter(|message| message.len() <= 256 && !message.chars().any(char::is_control))
            .unwrap_or_default();
        return if detail.is_empty() {
            Err(format!("HTTP {status}: {hint}").into())
        } else {
            Err(format!("HTTP {status}: {hint} ({detail})").into())
        };
    }
    let mut bytes = Vec::new();
    while let Some(chunk) = response.chunk().await? {
        if bytes.len().saturating_add(chunk.len()) > 10 * 1024 * 1024 {
            return Err("Session response too large".into());
        }
        bytes.extend_from_slice(&chunk);
    }
    Ok(serde_json::from_slice(&bytes)?)
}

/// Accept HTTPS or loopback HTTP and reject credential-bearing server URLs.
/// Nhận HTTPS hoặc HTTP loopback và từ chối server URL chứa credential.
fn server_url() -> Result<String> {
    let base = crate::config::local_server_url()?;
    let url = reqwest::Url::parse(&base)?;
    let loopback = matches!(
        url.host_str(),
        Some("localhost" | "127.0.0.1" | "[::1]" | "::1")
    );
    if !(url.scheme() == "https" || (url.scheme() == "http" && loopback))
        || url.host_str().is_none()
        || !url.username().is_empty()
        || url.password().is_some()
        || url.query().is_some()
        || url.fragment().is_some()
    {
        return Err("Server URL must use HTTPS or loopback HTTP, without credentials".into());
    }
    Ok(base)
}

/// Execute a no-content lifecycle action under the same project/owner authorization.
/// Chạy lifecycle không body trong cùng authorization project/owner.
async fn action(
    client: &Client,
    token: &str,
    root: &str,
    project: u64,
    id: &str,
    action: &str,
) -> Result<()> {
    crate::modules::chat_sessions::validate_id(id)?;
    let response = super::auth::authorized_send(
        client.post(format!("{root}/{id}/{action}?project_id={project}")),
        token,
    )
    .await?;
    if !response.status().is_success() {
        return Err(format!("Session action failed: HTTP {}", response.status()).into());
    }
    Ok(())
}

/// Require a positive profile ID from terminal input.
/// Yêu cầu profile ID dương từ input terminal.
fn prompt_number(label: &str, broker: &input_broker::InputBroker) -> Result<u64> {
    let mut history = Vec::new();
    prompt_with_history(label, &mut history, broker)?
        .ok_or("Input closed")?
        .parse::<u64>()
        .ok()
        .filter(|id| *id > 0)
        .ok_or_else(|| "ID must be a positive number".into())
}

/// Read a terminal line with arrow-key history and a fixed bottom prompt.
/// Đọc dòng terminal với lịch sử phím mũi tên và prompt cố định phía dưới.
fn prompt_with_history(
    label: &str,
    history: &mut Vec<String>,
    broker: &input_broker::InputBroker,
) -> Result<Option<String>> {
    if !io::stdin().is_terminal() || !io::stdout().is_terminal() {
        return prompt_line_fallback(label);
    }
    enable_raw_mode()?;
    let result = prompt_raw(label, history, broker);
    let _ = disable_raw_mode();
    result
}

/// Read piped input without terminal control sequences or terminal-size queries.
/// Đọc input pipe không phát escape hoặc truy vấn kích thước terminal.
fn prompt_line_fallback(label: &str) -> Result<Option<String>> {
    print!("{label}");
    io::stdout().flush()?;
    let mut value = String::new();
    if io::stdin().read_line(&mut value)? == 0 {
        return Ok(None);
    }
    Ok(Some(value.trim_end_matches(['\r', '\n']).into()))
}

/// Edit one line in raw mode; output above remains scrollable and the prompt is redrawn at the bottom.
/// Sửa một dòng ở raw mode; output phía trên vẫn cuộn và prompt được vẽ lại ở cuối.
fn prompt_raw(
    label: &str,
    history: &mut Vec<String>,
    broker: &input_broker::InputBroker,
) -> Result<Option<String>> {
    let mut value = String::new();
    let mut cursor = 0usize;
    let mut history_index: Option<usize> = None;
    let mut draft = String::new();
    redraw_input(label, &value, cursor)?;
    loop {
        match broker.recv() {
            input_broker::InputEvent::Key(key) if key.kind != KeyEventKind::Release => match key
                .code
            {
                KeyCode::Char('c') if key.modifiers.contains(KeyModifiers::CONTROL) => {
                    finish_input(label)?;
                    return Err("input cancelled".into());
                }
                KeyCode::Char('d')
                    if key.modifiers.contains(KeyModifiers::CONTROL) && value.is_empty() =>
                {
                    finish_input(label)?;
                    return Ok(None);
                }
                KeyCode::Enter => {
                    // The main chat renderer owns all terminal output after submit.
                    // Renderer chat chính sở hữu toàn bộ output terminal sau khi gửi.
                    if !value.trim().is_empty() && history.last() != Some(&value) {
                        history.push(value.clone());
                        if history.len() > 100 {
                            history.remove(0);
                        }
                    }
                    return Ok(Some(value));
                }
                KeyCode::Backspace => {
                    if cursor > 0 {
                        let previous = value[..cursor]
                            .chars()
                            .next_back()
                            .map(char::len_utf8)
                            .unwrap_or(1);
                        value.drain(cursor - previous..cursor);
                        cursor -= previous;
                        redraw_input(label, &value, cursor)?;
                    }
                }
                KeyCode::Delete => {
                    if cursor < value.len() {
                        let next = value[cursor..]
                            .chars()
                            .next()
                            .map(char::len_utf8)
                            .unwrap_or(1);
                        value.drain(cursor..cursor + next);
                        redraw_input(label, &value, cursor)?;
                    }
                }
                KeyCode::Left => {
                    if cursor > 0 {
                        cursor = value[..cursor]
                            .char_indices()
                            .next_back()
                            .map(|(i, _)| i)
                            .unwrap_or(0);
                        redraw_input(label, &value, cursor)?;
                    }
                }
                KeyCode::Right => {
                    if cursor < value.len() {
                        cursor += value[cursor..]
                            .chars()
                            .next()
                            .map(char::len_utf8)
                            .unwrap_or(1);
                        redraw_input(label, &value, cursor)?;
                    }
                }
                KeyCode::Up => {
                    if !history.is_empty() {
                        if history_index.is_none() {
                            draft = value.clone();
                        }
                        history_index =
                            Some(history_index.map_or(history.len() - 1, |i| i.saturating_sub(1)));
                        value = history[history_index.unwrap()].clone();
                        cursor = value.len();
                        redraw_input(label, &value, cursor)?;
                    }
                }
                KeyCode::Down => {
                    match history_index {
                        Some(i) if i + 1 < history.len() => {
                            history_index = Some(i + 1);
                            value = history[i + 1].clone();
                        }
                        Some(_) => {
                            history_index = None;
                            value = draft.clone();
                        }
                        None => {}
                    }
                    cursor = value.len();
                    redraw_input(label, &value, cursor)?;
                }
                KeyCode::Home => {
                    cursor = 0;
                    redraw_input(label, &value, cursor)?;
                }
                KeyCode::End => {
                    cursor = value.len();
                    redraw_input(label, &value, cursor)?;
                }
                KeyCode::Char(ch)
                    if !ch.is_control()
                        && !key
                            .modifiers
                            .intersects(KeyModifiers::CONTROL | KeyModifiers::ALT) =>
                {
                    value.insert(cursor, ch);
                    cursor += ch.len_utf8();
                    redraw_input(label, &value, cursor)?;
                }
                _ => {}
            },
            input_broker::InputEvent::Paste(text) => {
                let text = text.replace(['\r', '\n'], " ");
                value.insert_str(cursor, &text);
                cursor += text.len();
                redraw_input(label, &value, cursor)?;
            }
            input_broker::InputEvent::Resize(_, _) => redraw_input(label, &value, cursor)?,
            input_broker::InputEvent::Eof => return Ok(None),
            _ => {}
        }
    }
}

fn line_start(value: &str, cursor: usize) -> usize {
    value[..cursor.min(value.len())]
        .rfind('\n')
        .map_or(0, |index| index + 1)
}

fn line_end(value: &str, cursor: usize) -> usize {
    value[cursor.min(value.len())..]
        .find('\n')
        .map_or(value.len(), |index| cursor + index)
}

fn move_vertical(value: &str, cursor: usize, down: bool) -> usize {
    let cursor = cursor.min(value.len());
    let current_start = line_start(value, cursor);
    let column = value[current_start..cursor].chars().count();
    let target_start = if down {
        let current_end = line_end(value, cursor);
        if current_end >= value.len() {
            return cursor;
        }
        current_end + 1
    } else if current_start == 0 {
        return cursor;
    } else {
        let previous_end = current_start - 1;
        line_start(value, previous_end)
    };
    let target_end = value[target_start..]
        .find('\n')
        .map_or(value.len(), |index| target_start + index);
    value[target_start..target_end]
        .char_indices()
        .nth(column)
        .map_or(target_end, |(index, _)| target_start + index)
}

/// Wrap terminal cells and locate the UTF-8 cursor without splitting wide glyphs.
/// Xuống dòng theo ô terminal và định vị con trỏ UTF-8 không tách ký tự rộng.
fn input_rows(
    label: &str,
    value: &str,
    cursor: usize,
    width: usize,
) -> (Vec<String>, usize, usize) {
    let width = width.max(1);
    let mut rows = vec![String::new()];
    let (mut x, mut y) = (0, 0);
    let mut caret = (0, 0);
    for (index, ch) in label
        .chars()
        .map(|ch| (None, ch))
        .chain(value.char_indices().map(|(i, ch)| (Some(i), ch)))
        .chain(std::iter::once((Some(value.len()), '\0')))
    {
        let cells = ch.width().unwrap_or(0).min(width);
        if ch == '\n' || (cells > 0 && x + cells > width) || x == width {
            rows.push(String::new());
            y += 1;
            x = 0;
        }
        if index == Some(cursor) {
            caret = (x, y);
        }
        if ch == '\0' {
            break;
        }
        if ch != '\n' && !ch.is_control() {
            rows[y].push(ch);
            x += cells;
        }
    }
    (rows, caret.0, caret.1)
}

/// Split fixed screen regions; the history margin never depends on draft length.
/// Chia vùng màn hình cố định; biên lịch sử không phụ thuộc độ dài bản nháp.
fn chat_separator(height: u16) -> u16 {
    height
        .saturating_sub(5)
        .max(2)
        .min(height.saturating_sub(2))
}

/// Append by scrolling the history region, never writing at the composer cursor.
/// Ghi bằng cách cuộn vùng lịch sử, không ghi tại con trỏ ô soạn.
fn legacy_append_chat_output(text: &str, label: &str, value: &str, cursor: usize) -> Result<()> {
    if !io::stdout().is_terminal() {
        output::print(text);
        return Ok(());
    }
    let (width, height) = size()?;
    let separator = chat_separator(height);
    if separator >= 2 {
        let mut out = io::stdout().lock();
        let pad = if width >= 10 { "  " } else { "" };
        let text = safe_chat_text(text);
        let rows = output::wrap(
            text.trim_end_matches('\n'),
            (width as usize).saturating_sub(2 * pad.len() + 1),
        );
        write!(out, "\x1b[1;{separator}r")?;
        execute!(out, ResetColor, MoveTo(0, separator - 1))?;
        for row in rows {
            write!(out, "\r\n{pad}{row}")?;
        }
    }
    redraw_input(label, value, cursor)
}

/// Render one chat entry through the retained UI or legacy non-interactive output.
/// Render một mục chat qua UI giữ state hoặc output legacy non-interactive.
/// Open the complete transcript in a terminal-native pager without shell parsing.
/// Mở toàn bộ transcript bằng pager native của terminal, không chạy qua shell.
fn open_transcript_pager(ui: &mut tui::ChatTui, broker: &input_broker::InputBroker) -> Result<()> {
    let text = ui.pager_text();
    broker.pause()?;

    let result = (|| -> Result<()> {
        ui.suspend_for_pager()?;

        // Do not honor PAGER here: users commonly set it to vi/vim, which
        // would turn copy mode into an editor requiring `:q` to leave.
        let candidates = ["less", "more"];
        let mut last_error = None;

        for candidate in candidates {
            let mut child = match Command::new(candidate)
                .stdin(Stdio::piped())
                .stdout(Stdio::inherit())
                .stderr(Stdio::inherit())
                .spawn()
            {
                Ok(child) => child,
                Err(error) => {
                    last_error = Some(error);
                    continue;
                }
            };

            if let Some(mut stdin) = child.stdin.take() {
                stdin.write_all(text.as_bytes())?;
            }
            let status = child.wait()?;
            if status.success() {
                return Ok(());
            }
            return Err(format!("pager `{candidate}` exited with {status}").into());
        }

        Err(last_error
            .map(|error| format!("cannot start transcript pager: {error}"))
            .unwrap_or_else(|| "no transcript pager configured".to_owned())
            .into())
    })();

    let resume_result = ui
        .resume_from_pager()
        .map_err(|error| -> Box<dyn std::error::Error> { error.into() });
    broker.resume();

    result.and(resume_result)
}

fn render_chat_output(
    tui: Option<&mut tui::ChatTui>,
    text: &str,
    label: &str,
    value: &str,
    cursor: usize,
) -> Result<()> {
    if let Some(tui) = tui {
        tui.push(safe_chat_text(text));
        tui.set_composer(value, cursor);
        tui.draw()?;
        Ok(())
    } else {
        legacy_append_chat_output(text, label, value, cursor)
    }
}

/// Redraw the fixed composer for legacy prompt commands.
/// Vẽ lại ô soạn cho các lệnh prompt legacy.
fn redraw_input(label: &str, value: &str, cursor: usize) -> Result<()> {
    let mut out = io::stdout();
    let (width, height) = size()?;
    let (rows, x, y) = input_rows(label, value, cursor, width as usize);
    if height < 3 || width < 2 {
        return Ok(());
    }
    let separator = chat_separator(height);
    let top = separator + 1;
    let count = (height - top) as usize;
    let padding = usize::from(count >= 3);
    let capacity = count - 2 * padding;
    if separator >= 2 {
        write!(out, "\x1b[1;{separator}r")?;
    }
    execute!(
        out,
        ResetColor,
        MoveTo(0, separator),
        Clear(ClearType::CurrentLine),
        Print("─".repeat(width as usize))
    )?;
    let offset = y.saturating_sub(capacity - 1);
    for i in 0..count {
        execute!(
            out,
            MoveTo(0, top + i as u16),
            SetBackgroundColor(Color::DarkGrey),
            Clear(ClearType::CurrentLine),
            Print(
                i.checked_sub(padding)
                    .filter(|row| *row < capacity)
                    .and_then(|row| rows.get(offset + row))
                    .map(String::as_str)
                    .unwrap_or("")
            )
        )?;
    }
    if value.is_empty() && label == "> " {
        let placeholder: String = "Nhập tin nhắn…"
            .chars()
            .scan(width.saturating_sub(x as u16) as usize, |remaining, ch| {
                let cells = ch.width().unwrap_or(0);
                if cells > *remaining {
                    return None;
                }
                *remaining -= cells;
                Some(ch)
            })
            .collect();
        execute!(
            out,
            MoveTo(x as u16, top + (padding + y - offset) as u16),
            SetForegroundColor(Color::Grey),
            Print(placeholder)
        )?;
    }
    execute!(
        out,
        ResetColor,
        MoveTo(x as u16, top + (padding + y - offset) as u16),
        Show
    )?;
    out.flush()?;
    Ok(())
}

/// Move output back above the composer after submit or cancellation.
/// Đưa output về phía trên vùng nhập sau khi gửi hoặc hủy.
fn finish_input(label: &str) -> Result<()> {
    let (_, height) = size()?;
    redraw_input(label, "", 0)?;
    execute!(
        io::stdout(),
        ResetColor,
        MoveTo(0, height.saturating_sub(6)),
        Show
    )?;
    Ok(())
}

#[cfg(test)]
mod composer_tests {
    use super::{input_rows, move_vertical};

    /// Keep caret coordinates correct for wrapped wide glyphs and Vietnamese text.
    /// Giữ tọa độ con trỏ đúng với ký tự rộng xuống dòng và tiếng Việt.
    #[test]
    fn wraps_unicode_cursor() {
        let (rows, x, y) = input_rows("> ", "a界b", "a界".len(), 5);
        assert_eq!(rows, vec!["> a界", "b"]);
        assert_eq!((x, y), (0, 1));
        let (_, x, y) = input_rows("> ", "chào", "ch".len(), 20);
        assert_eq!((x, y), (4, 0));
    }

    /// Move between multiline rows at Unicode character boundaries while preserving the column.
    /// Di chuyển giữa các dòng tại biên ký tự Unicode và giữ nguyên cột.
    #[test]
    fn moves_vertically_through_vietnamese() {
        let value = "chào bạn\ndòng thứ hai\ncuối";
        let cursor = "chào bạn".len();
        let down = move_vertical(value, cursor, true);
        let expected_down = "chào bạn\n".len()
            + "dòng thứ hai"
                .char_indices()
                .nth("chào bạn".chars().count())
                .map_or("dòng thứ hai".len(), |(index, _)| index);
        assert_eq!(down, expected_down);
        let down_again = move_vertical(value, down, true);
        assert_eq!(down_again, value.len());
        let up_again = move_vertical(value, down_again, false);
        assert_eq!(up_again, "chào bạn\n".len() + "dòng".len());
    }
}

/// Render persisted events in session order; rendering cannot execute a tool.
/// Render event đã lưu theo thứ tự session; hiển thị không thể chạy tool.
async fn display_timeline(
    client: &Client,
    token: &str,
    root: &str,
    project: u64,
    id: &str,
    _name: &str,
    turn: Option<u64>,
    mut tui: Option<&mut tui::ChatTui>,
) -> Result<()> {
    use crate::modules::chat_sessions::timeline::{TimelinePage, TimelinePayload};
    let history: SessionHistory = request(
        client,
        token,
        Method::GET,
        &format!("{root}/{id}?project_id={project}"),
        None::<&()>,
    )
    .await?;
    let message_by_turn: std::collections::HashMap<u64, (&str, Option<&str>)> = history
        .turns
        .iter()
        .map(|turn| {
            (
                turn.sequence,
                (
                    turn.owner.content.as_str(),
                    turn.agent.as_ref().map(|a| a.content.as_str()),
                ),
            )
        })
        .collect();
    let mut rendered_entries = Vec::new();
    let mut tool_blocks = std::collections::HashMap::new();
    let mut tool_indices = std::collections::HashMap::<String, usize>::new();
    let mut grouped_turn: Option<u64> = None;
    let mut grouped_response = String::new();
    // Read one bounded page first to discover the immutable snapshot size, then
    // start at the newest window instead of replaying the entire conversation.
    let mut metadata_url = reqwest::Url::parse(&format!("{root}/{id}/timeline"))?;
    metadata_url
        .query_pairs_mut()
        .append_pair("project_id", &project.to_string())
        .append_pair("after", "0")
        .append_pair("limit", "1");
    let metadata: TimelinePage =
        request::<_, ()>(client, token, Method::GET, metadata_url.as_str(), None).await?;
    if metadata.session_id != id {
        return Err("Timeline session mismatch".into());
    }
    let mut after = metadata.total_sequence.saturating_sub(100);
    let mut snapshot: Option<String> = Some(metadata.snapshot_sha256);
    loop {
        let mut url = reqwest::Url::parse(&format!("{root}/{id}/timeline"))?;
        {
            let mut query = url.query_pairs_mut();
            query
                .append_pair("project_id", &project.to_string())
                .append_pair("after", &after.to_string())
                .append_pair("limit", "100");
            if let Some(sha) = &snapshot {
                query.append_pair("snapshot", sha);
            }
        }
        let page: TimelinePage =
            request::<_, ()>(client, token, Method::GET, url.as_str(), None).await?;
        if page.session_id != id {
            return Err("Timeline session mismatch".into());
        }
        snapshot = Some(page.snapshot_sha256.clone());
        for event in &page.events {
            if turn.is_some_and(|selected| event.turn_sequence != selected) {
                continue;
            }
            if matches!(
                event.payload,
                TimelinePayload::ToolCall { .. } | TimelinePayload::ToolResult { .. }
            ) {
                if !grouped_response.is_empty() {
                    rendered_entries.push(std::mem::take(&mut grouped_response));
                    grouped_turn = None;
                }
                let (call, text) = live_wait::correlated_tool_block(event, &mut tool_blocks);
                if let (Some(call), Some(text)) = (call, text) {
                    if let Some(index) = tool_indices.get(&call) {
                        rendered_entries[*index] = text;
                    } else {
                        tool_indices.insert(call, rendered_entries.len());
                        rendered_entries.push(text);
                    }
                }
                continue;
            }
            let is_response_event = matches!(
                event.payload,
                TimelinePayload::AssistantText { .. }
                    | TimelinePayload::ToolCall { .. }
                    | TimelinePayload::ToolResult { .. }
                    | TimelinePayload::TurnStatus { status: _, .. }
            );
            if is_response_event {
                if grouped_turn != Some(event.turn_sequence) {
                    if !grouped_response.is_empty() {
                        rendered_entries.push(std::mem::take(&mut grouped_response));
                    }
                    grouped_turn = Some(event.turn_sequence);
                }
                match &event.payload {
                    TimelinePayload::AssistantText {
                        message,
                        final_segment,
                        ..
                    } => {
                        if *final_segment
                            && let Some((_, Some(content))) = message_by_turn.get(&message.sequence)
                        {
                            grouped_response.push_str(&agent_entry(content));
                        }
                    }
                    TimelinePayload::ToolCall {
                        name, arguments, ..
                    } => {
                        grouped_response.push_str(&format!(
                            "\nĐang gọi {}\n  {}",
                            safe_chat_text(name),
                            safe_chat_text(arguments["path"].as_str().unwrap_or(""))
                        ));
                    }
                    TimelinePayload::ToolResult {
                        summary, is_error, ..
                    } => {
                        grouped_response.push_str(&format!(
                            "\n{} {}",
                            if *is_error { "✗" } else { "✓" },
                            safe_chat_text(summary)
                        ));
                    }
                    TimelinePayload::TurnStatus { status, error_code } if status == "failed" => {
                        grouped_response.push_str(&format!(
                            "\nLượt lỗi: {}",
                            safe_chat_text(error_code.as_deref().unwrap_or("FAILED"))
                        ));
                        if let Some(usage) = history
                            .turns
                            .iter()
                            .find(|t| t.sequence == event.turn_sequence)
                            .and_then(|t| t.usage.as_ref())
                        {
                            grouped_response.push_str(&format!("\n\n{}", usage.footer()));
                        }
                    }
                    TimelinePayload::TurnStatus { status, .. } if status == "completed" => {
                        if let Some(usage) = history
                            .turns
                            .iter()
                            .find(|t| t.sequence == event.turn_sequence)
                            .and_then(|t| {
                                t.usage
                                    .as_ref()
                                    .or_else(|| t.agent.as_ref().and_then(|a| a.usage.as_ref()))
                            })
                        {
                            grouped_response.push_str(&format!("\n\n{}", usage.footer()));
                        }
                    }
                    _ => {}
                }
            } else if let TimelinePayload::UserMessage { message, .. } = &event.payload {
                if !grouped_response.is_empty() {
                    rendered_entries.push(std::mem::take(&mut grouped_response));
                    grouped_turn = None;
                }
                if let Some((content, _)) = message_by_turn.get(&message.sequence) {
                    rendered_entries.push(user_entry(content));
                }
            }
        }
        match page.next_after {
            Some(next) if next > after => after = next,
            Some(_) => return Err("Invalid timeline cursor".into()),
            None => break,
        }
    }
    if !grouped_response.is_empty() {
        rendered_entries.push(grouped_response);
    }
    for text in rendered_entries {
        if let Some(ui) = tui.as_deref_mut() {
            ui.push(safe_chat_text(&text));
        } else {
            output::print(&format!("{text}\n"));
        }
    }
    Ok(())
}

/// Strip terminal control bytes while preserving readable newlines and tabs.
/// Loại byte điều khiển terminal, giữ xuống dòng và tab đọc được.
fn safe_chat_text(text: &str) -> String {
    text.chars()
        .filter(|ch| !ch.is_control() || matches!(ch, '\n' | '\t'))
        .collect()
}

/// Start a user message with an inline prompt and one blank separator.
/// Bắt đầu tin nhắn bằng dấu nhắc cùng dòng và một dòng trống phân cách.
fn user_entry(content: &str) -> String {
    format!("\n> {}", safe_chat_text(content).trim_matches('\n'))
}

/// Separate the reply from the preceding entry without displaying a role label.
/// Tách phản hồi khỏi mục trước mà không hiển thị nhãn vai trò.
fn agent_entry(content: &str) -> String {
    let content = safe_chat_text(content)
        .trim_matches('\n')
        .lines()
        .map(|line| format!("    {line}"))
        .collect::<Vec<_>>()
        .join("\n");
    format!("\n{content}")
}
