//! Ghi cấu hình xuống `data/` trên một luồng riêng, để lệnh từ giao diện (`Backend::send`) trả về
//! ngay kể cả khi ổ đĩa chậm (ví dụ chạy portable từ USB). Lỗi ghi được báo lại bằng `Notice`.

use std::path::PathBuf;
use std::sync::mpsc;
use std::time::{Duration, Instant};

use crate::model::{BackendEvent, Credentials, EventSink, ToastKind};

use super::storage;

/// Không báo lỗi ghi file dày hơn mức này (ví dụ người dùng bấm tăng cổng liên tục trong lúc ổ
/// đĩa chỉ-đọc sẽ không bị toast lấp kín màn hình).
const NOTICE_COOLDOWN: Duration = Duration::from_secs(10);

enum Job {
    Credentials(Credentials),
    Folder(PathBuf),
    Port(u16),
}

pub struct Persister {
    jobs: mpsc::Sender<Job>,
}

impl Persister {
    /// `dir = None`: thư mục dữ liệu không dùng được; mọi lần lưu đều báo lỗi (có giới hạn tần suất).
    pub fn new(dir: Option<PathBuf>, sink: EventSink) -> Self {
        let (jobs, queue) = mpsc::channel::<Job>();
        let spawned = std::thread::Builder::new()
            .name("peashare-persist".to_string())
            .spawn(move || worker(dir, sink, queue));
        if let Err(error) = spawned {
            log::error!(target: "app", "Không tạo được luồng lưu cấu hình: {error}");
        }
        Self { jobs }
    }

    pub fn credentials(&self, credentials: Credentials) {
        let _ = self.jobs.send(Job::Credentials(credentials));
    }

    pub fn shared_folder(&self, folder: PathBuf) {
        let _ = self.jobs.send(Job::Folder(folder));
    }

    pub fn port(&self, port: u16) {
        let _ = self.jobs.send(Job::Port(port));
    }
}

fn worker(dir: Option<PathBuf>, sink: EventSink, queue: mpsc::Receiver<Job>) {
    let mut last_notice: Option<Instant> = None;
    for job in queue {
        let result = match (&dir, job) {
            (None, _) => Err(
                "Thư mục dữ liệu không dùng được nên cấu hình sẽ không được nhớ cho lần mở sau."
                    .to_string(),
            ),
            (Some(dir), Job::Credentials(credentials)) => {
                storage::save_credentials(dir, &credentials)
            }
            (Some(dir), Job::Folder(folder)) => storage::save_last_folder(dir, &folder),
            (Some(dir), Job::Port(port)) => storage::save_port(dir, port),
        };
        if let Err(message) = result {
            log::error!(target: "app", "{message}");
            if last_notice.map_or(true, |at| at.elapsed() >= NOTICE_COOLDOWN) {
                last_notice = Some(Instant::now());
                sink(BackendEvent::Notice {
                    kind: ToastKind::Error,
                    message,
                });
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use std::sync::{Arc, Mutex};

    use super::*;

    fn collecting_sink() -> (EventSink, Arc<Mutex<Vec<BackendEvent>>>) {
        let events = Arc::new(Mutex::new(Vec::new()));
        let sink_events = events.clone();
        let sink: EventSink = Arc::new(move |event| sink_events.lock().unwrap().push(event));
        (sink, events)
    }

    fn wait_until(mut condition: impl FnMut() -> bool) {
        for _ in 0..200 {
            if condition() {
                return;
            }
            std::thread::sleep(Duration::from_millis(10));
        }
        panic!("hết thời gian chờ điều kiện");
    }

    #[test]
    fn saves_in_order_and_reports_nothing_on_success() {
        let dir =
            std::env::temp_dir().join(format!("peashare-persist-test-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();

        let (sink, events) = collecting_sink();
        let persister = Persister::new(Some(dir.clone()), sink);
        persister.port(8022);
        persister.port(9000);
        persister.credentials(Credentials {
            username: "bob".to_string(),
            password: "matkhau-cua-bob".to_string(),
        });
        persister.shared_folder(dir.clone());

        wait_until(|| storage::load_last_folder(&dir).is_some());
        wait_until(|| storage::load_port(&dir) == Some(9000));
        assert_eq!(
            storage::load_credentials(&dir).unwrap().unwrap().username,
            "bob"
        );
        assert!(events.lock().unwrap().is_empty());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn failures_become_a_rate_limited_notice() {
        let (sink, events) = collecting_sink();
        let persister = Persister::new(None, sink);
        persister.port(8022);
        persister.port(8023);
        persister.port(8024);

        wait_until(|| !events.lock().unwrap().is_empty());
        std::thread::sleep(Duration::from_millis(100));
        let events = events.lock().unwrap();
        assert_eq!(
            events.len(),
            1,
            "ba lần lưu hỏng liên tiếp chỉ báo một lần: {events:?}"
        );
        assert!(matches!(
            &events[0],
            BackendEvent::Notice {
                kind: ToastKind::Error,
                ..
            }
        ));
    }
}
