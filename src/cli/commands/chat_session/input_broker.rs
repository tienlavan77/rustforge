//! Single-owner terminal input broker for interactive chat.
//! Broker sở hữu duy nhất input terminal trong phiên chat tương tác.

use crossterm::event::{self, Event, KeyEventKind, MouseEvent, MouseEventKind};
use std::thread;
use std::{
    collections::VecDeque,
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, Ordering},
        mpsc::{self, Receiver, RecvTimeoutError, TryRecvError},
    },
    time::Duration,
};

/// Event delivered by the single terminal reader.
/// Sự kiện do reader terminal duy nhất phân phối.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) enum InputEvent {
    Key(crossterm::event::KeyEvent),
    Paste(String),
    Resize(u16, u16),
    Mouse(MouseEvent),
    Eof,
}

/// Own the terminal reader and expose events to composer and live waiter.
/// Sở hữu reader terminal và cung cấp event cho composer cùng live waiter.
pub(super) struct InputBroker {
    receiver: Arc<Mutex<Receiver<InputEvent>>>,
    deferred: Arc<Mutex<VecDeque<InputEvent>>>,
    paused: Arc<AtomicBool>,
    interactive: bool,
}

impl InputBroker {
    /// Start one terminal reader and forward transcript mouse events.
    /// Khởi động một reader terminal duy nhất và chuyển event chuột của transcript.
    pub(super) fn start(interactive: bool) -> Self {
        let (sender, receiver) = mpsc::channel();
        let paused = Arc::new(AtomicBool::new(false));
        if interactive {
            let reader_paused = Arc::clone(&paused);
            thread::spawn(move || {
                loop {
                    if reader_paused.load(Ordering::Acquire) {
                        thread::sleep(Duration::from_millis(10));
                        continue;
                    }
                    if !event::poll(Duration::from_millis(25)).unwrap_or(false) {
                        continue;
                    }
                    let event = match event::read() {
                        Ok(Event::Key(key)) if key.kind == KeyEventKind::Press => {
                            InputEvent::Key(key)
                        }
                        Ok(Event::Paste(text)) => InputEvent::Paste(text),
                        Ok(Event::Resize(width, height)) => InputEvent::Resize(width, height),
                        Ok(Event::Mouse(mouse))
                            if matches!(
                                mouse.kind,
                                MouseEventKind::ScrollUp
                                    | MouseEventKind::ScrollDown
                                    | MouseEventKind::Down(_)
                                    | MouseEventKind::Drag(_)
                                    | MouseEventKind::Up(_)
                            ) =>
                        {
                            InputEvent::Mouse(mouse)
                        }
                        Ok(_) => continue,
                        Err(_) => InputEvent::Eof,
                    };
                    if sender.send(event.clone()).is_err() || matches!(event, InputEvent::Eof) {
                        break;
                    }
                }
            });
        }
        Self {
            receiver: Arc::new(Mutex::new(receiver)),
            deferred: Arc::new(Mutex::new(VecDeque::new())),
            paused,
            interactive,
        }
    }

    /// Receive the next event for the composer.
    /// Nhận event kế tiếp cho composer.
    pub(super) fn recv(&self) -> InputEvent {
        if !self.interactive {
            return InputEvent::Eof;
        }
        if let Some(event) = self.deferred.lock().ok().and_then(|mut q| q.pop_front()) {
            return event;
        }
        self.receiver
            .lock()
            .ok()
            .and_then(|r| r.recv().ok())
            .unwrap_or(InputEvent::Eof)
    }

    /// Receive one input event without blocking live-event rendering.
    /// Nhận một input event có timeout để không chặn render event nền.
    pub(super) fn recv_timeout(&self, timeout: Duration) -> Option<InputEvent> {
        if !self.interactive {
            return Some(InputEvent::Eof);
        }
        if let Some(event) = self.deferred.lock().ok().and_then(|mut q| q.pop_front()) {
            return Some(event);
        }
        match self.receiver.lock().ok()?.recv_timeout(timeout) {
            Ok(event) => Some(event),
            Err(RecvTimeoutError::Timeout) => None,
            Err(RecvTimeoutError::Disconnected) => Some(InputEvent::Eof),
        }
    }

    /// Put a non-cancel event back for the composer after a turn.
    /// Đưa event không phải hủy lại cho composer sau lượt chạy.
    pub(super) fn defer(&self, event: InputEvent) {
        if let Ok(mut queue) = self.deferred.lock() {
            queue.push_back(event);
        }
    }

    /// Drain one event while the agent turn is running.
    /// Rút một event khi lượt agent đang chạy.
    pub(super) fn try_recv(&self) -> Option<InputEvent> {
        if !self.interactive {
            return None;
        }
        match self.receiver.lock().ok()?.try_recv() {
            Ok(event) => Some(event),
            Err(TryRecvError::Empty | TryRecvError::Disconnected) => None,
        }
    }

    /// Pause terminal reads while an external pager owns stdin.
    /// Tạm dừng đọc terminal khi pager bên ngoài sở hữu stdin.
    pub(super) fn pause(&self) {
        self.paused.store(true, Ordering::Release);
    }

    /// Resume terminal reads after the external pager exits.
    /// Tiếp tục đọc terminal sau khi pager bên ngoài kết thúc.
    pub(super) fn resume(&self) {
        self.paused.store(false, Ordering::Release);
    }

    /// Report whether the broker owns an interactive terminal.
    /// Báo broker có sở hữu terminal tương tác.
    pub(super) fn interactive(&self) -> bool {
        self.interactive
    }
}
