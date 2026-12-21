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
    paused_ack: Arc<AtomicBool>,
    stopped: Arc<AtomicBool>,
    reader: Option<thread::JoinHandle<()>>,
    interactive: bool,
}

/// Shared pause ownership used only around terminal cursor queries.
/// Quyền pause chia sẻ chỉ dùng quanh truy vấn cursor terminal.
#[derive(Clone)]
pub(super) struct InputControl {
    paused: Arc<AtomicBool>,
    ack: Arc<AtomicBool>,
    stopped: Arc<AtomicBool>,
}
impl InputControl {
    /// Pause before a renderer cursor query, resuming even when it fails.
    /// Pause trước truy vấn cursor renderer, resume kể cả khi lỗi.
    pub(super) fn exclusive<T>(
        &self,
        operation: impl FnOnce() -> std::io::Result<T>,
    ) -> std::io::Result<T> {
        self.paused.store(true, Ordering::Release);
        let deadline = std::time::Instant::now() + Duration::from_secs(1);
        while !self.ack.load(Ordering::Acquire) && !self.stopped.load(Ordering::Acquire) {
            if std::time::Instant::now() >= deadline {
                self.paused.store(false, Ordering::Release);
                return Err(std::io::Error::other("Terminal reader pause timed out"));
            }
            thread::sleep(Duration::from_millis(2));
        }
        let result = operation();
        self.paused.store(false, Ordering::Release);
        result
    }
}

impl InputBroker {
    /// Start one terminal reader and forward transcript mouse events.
    /// Khởi động một reader terminal duy nhất và chuyển event chuột của transcript.
    pub(super) fn start(interactive: bool) -> Self {
        let (sender, receiver) = mpsc::channel();
        let paused = Arc::new(AtomicBool::new(false));
        let paused_ack = Arc::new(AtomicBool::new(false));
        let stopped = Arc::new(AtomicBool::new(false));
        let reader = if interactive {
            let reader_ack = Arc::clone(&paused_ack);
            let reader_stop = Arc::clone(&stopped);
            let reader_paused = Arc::clone(&paused);
            Some(thread::spawn(move || {
                loop {
                    if reader_stop.load(Ordering::Acquire) {
                        break;
                    }
                    if reader_paused.load(Ordering::Acquire) {
                        reader_ack.store(true, Ordering::Release);
                        thread::sleep(Duration::from_millis(10));
                        continue;
                    }
                    reader_ack.store(false, Ordering::Release);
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
            }))
        } else {
            let reader_stop = Arc::clone(&stopped);
            Some(thread::spawn(move || pipe_input(sender, reader_stop)))
        };
        Self {
            receiver: Arc::new(Mutex::new(receiver)),
            deferred: Arc::new(Mutex::new(VecDeque::new())),
            paused,
            paused_ack,
            stopped,
            reader,
            interactive,
        }
    }

    /// Share input ownership with the inline renderer without creating another reader.
    /// Chia sẻ quyền input với inline renderer, không tạo reader thứ hai.
    pub(super) fn control(&self) -> InputControl {
        InputControl {
            paused: Arc::clone(&self.paused),
            ack: Arc::clone(&self.paused_ack),
            stopped: Arc::clone(&self.stopped),
        }
    }

    /// Receive the next event for the composer.
    /// Nhận event kế tiếp cho composer.
    pub(super) fn recv(&self) -> InputEvent {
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
        match self.receiver.lock().ok()?.try_recv() {
            Ok(event) => Some(event),
            Err(TryRecvError::Empty | TryRecvError::Disconnected) => None,
        }
    }

    /// Pause terminal reads while an external pager owns stdin.
    /// Tạm dừng đọc terminal khi pager bên ngoài sở hữu stdin.
    pub(super) fn pause(&self) -> std::io::Result<()> {
        self.paused.store(true, Ordering::Release);
        if !self.interactive {
            return Ok(());
        }
        let deadline = std::time::Instant::now() + Duration::from_secs(1);
        while !self.paused_ack.load(Ordering::Acquire) {
            if std::time::Instant::now() >= deadline {
                self.paused.store(false, Ordering::Release);
                return Err(std::io::Error::other(
                    "Terminal reader did not acknowledge pause",
                ));
            }
            thread::sleep(Duration::from_millis(2));
        }
        Ok(())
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

impl Drop for InputBroker {
    /// Stop the sole terminal reader before releasing terminal ownership.
    /// Dừng reader terminal duy nhất trước khi nhả quyền sở hữu terminal.
    fn drop(&mut self) {
        self.stopped.store(true, Ordering::Release);
        if let Some(reader) = self.reader.take() {
            let _ = reader.join();
        }
    }
}

/// Poll piped stdin so quitting can stop the sole reader even if the producer stays open.
/// Poll stdin pipe để khi thoát dừng được reader duy nhất dù producer còn mở.
fn pipe_input(sender: mpsc::Sender<InputEvent>, stopped: Arc<AtomicBool>) {
    use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};
    let mut pending = Vec::new();
    let mut bytes = [0u8; 4096];
    while !stopped.load(Ordering::Acquire) {
        let mut fd = libc::pollfd {
            fd: libc::STDIN_FILENO,
            events: libc::POLLIN,
            revents: 0,
        };
        // SAFETY: poll receives a valid pointer to one live pollfd; the timeout is bounded.
        let ready = unsafe { libc::poll(&mut fd, 1, 25) };
        if ready < 0 {
            if std::io::Error::last_os_error().kind() == std::io::ErrorKind::Interrupted {
                continue;
            }
            break;
        }
        if ready == 0 {
            continue;
        }
        // SAFETY: stdin is owned by this reader; bytes is writable for its supplied length.
        // Poll readiness and the absence of another reader prevent a competing drain.
        let count =
            unsafe { libc::read(libc::STDIN_FILENO, bytes.as_mut_ptr().cast(), bytes.len()) };
        if count < 0 {
            if std::io::Error::last_os_error().kind() == std::io::ErrorKind::Interrupted {
                continue;
            }
            break;
        }
        if count == 0 {
            break;
        }
        pending.extend_from_slice(&bytes[..count as usize]);
        while let Some(end) = pending.iter().position(|b| *b == b'\n') {
            let line = pending.drain(..=end).collect::<Vec<_>>();
            let text = String::from_utf8_lossy(&line)
                .trim_end_matches(['\r', '\n'])
                .to_owned();
            if sender.send(InputEvent::Paste(text)).is_err()
                || sender
                    .send(InputEvent::Key(KeyEvent::new(
                        KeyCode::Enter,
                        KeyModifiers::NONE,
                    )))
                    .is_err()
            {
                return;
            }
        }
    }
    if !pending.is_empty() {
        let _ = sender.send(InputEvent::Paste(
            String::from_utf8_lossy(&pending).into_owned(),
        ));
        let _ = sender.send(InputEvent::Key(KeyEvent::new(
            KeyCode::Enter,
            KeyModifiers::NONE,
        )));
    }
    let _ = sender.send(InputEvent::Eof);
}
