//! 集成测试共用的本地 mock HTTP 服务。
//!
//! 约束：
//!
//! - **只监听回环**（`127.0.0.1:0`）：不出网、不碰外网端口。
//! - `tokio` 未开 `net` 特性 ⇒ 禁 `tokio::net`：本件用 `std::net` + `std::thread`。
//! - 应答是**脚本队列**：每个请求弹一条；队列空时回 `404`。
//!
//! 用法（各集成测试文件 `mod common;` 后）：
//!
//! ```ignore
//! let mock = Mock::start();
//! mock.enqueue(Response::Status {
//!     code: 200,
//!     headers: vec![("content-type".into(), "application/json".into())],
//!     body: b"{\"loaded\":true}".to_vec(),
//! });
//! let url = mock.url("/health");
//! ```

#![expect(
    clippy::unwrap_used,
    reason = "测试夹具：绑定回环端口与读请求头允许 unwrap"
)]
#![expect(
    dead_code,
    reason = "各集成测试文件只用其中一部分夹具，未用到的夹具不参与断言"
)]

use std::collections::VecDeque;
use std::io::{BufRead, BufReader, Read, Write};
use std::net::{SocketAddr, TcpListener, TcpStream};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::thread::{self, JoinHandle};
use std::time::Duration;

/// mock 收到的一次请求（供断言用）。
///
/// 字段 `pub(crate)`：测试目标是独立 crate，crate 内可见即可（`unreachable_pub` 口径）。
#[derive(Clone, Debug)]
pub(crate) struct Recorded {
    /// 请求方法（`GET` / `POST` …）。
    pub(crate) method: String,
    /// 请求目标（路径 + 查询串，原样）。
    pub(crate) target: String,
    /// 路径部分（不含查询串）。
    pub(crate) path: String,
    /// 查询串（无则 `None`）。
    pub(crate) query: Option<String>,
    /// 请求头（键小写）。
    pub(crate) headers: Vec<(String, String)>,
    /// 请求体（按 `Content-Length` 读满）。
    pub(crate) body: Vec<u8>,
}

impl Recorded {
    /// 取某个请求头的值（键大小写不敏感）。
    pub(crate) fn header(&self, name: &str) -> Option<&str> {
        let lower = name.to_ascii_lowercase();
        self.headers
            .iter()
            .find(|(key, _)| *key == lower)
            .map(|(_, value)| value.as_str())
    }
}

/// mock 的一条应答脚本。
#[derive(Clone, Debug)]
pub(crate) enum Response {
    /// 定长应答：状态码 + 头 + body。
    Status {
        /// HTTP 状态码。
        code: u16,
        /// 响应头（键原样写出）。
        headers: Vec<(String, String)>,
        /// 响应体。
        body: Vec<u8>,
    },
    /// 重定向应答：`302` + `Location`（客户端禁跟随，§6.7）。
    Redirect {
        /// 状态码（缺省 `302`）。
        code: u16,
        /// `Location` 头的值。
        location: String,
    },
    /// SSE 应答：逐块吐出（chunked 传输编码），块间可插延时。
    Sse {
        /// 逐块写出的字节（每块一个 chunk）。
        chunks: Vec<Vec<u8>>,
        /// 块间延时（模拟服务端停顿）。
        gap: Duration,
    },
}

impl Response {
    /// 一个 `200` + `application/json` 的定长应答。
    pub(crate) fn json(body: &str) -> Response {
        Response::Status {
            code: 200,
            headers: vec![("content-type".to_string(), "application/json".to_string())],
            body: body.as_bytes().to_vec(),
        }
    }
}

/// 本地 mock HTTP 服务（只监听回环）。
pub(crate) struct Mock {
    addr: SocketAddr,
    stop: Arc<AtomicBool>,
    replies: Arc<Mutex<VecDeque<Response>>>,
    recorded: Arc<Mutex<Vec<Recorded>>>,
    worker: Option<JoinHandle<()>>,
}

impl Mock {
    /// 起一个监听回环随机端口的 mock 服务。
    pub(crate) fn start() -> Mock {
        let listener = TcpListener::bind(("127.0.0.1", 0)).unwrap();
        listener.set_nonblocking(true).unwrap();
        let addr = listener.local_addr().unwrap();
        let stop = Arc::new(AtomicBool::new(false));
        let replies: Arc<Mutex<VecDeque<Response>>> = Arc::new(Mutex::new(VecDeque::new()));
        let recorded: Arc<Mutex<Vec<Recorded>>> = Arc::new(Mutex::new(Vec::new()));
        let worker = {
            let stop = Arc::clone(&stop);
            let replies = Arc::clone(&replies);
            let recorded = Arc::clone(&recorded);
            thread::spawn(move || {
                while !stop.load(Ordering::Relaxed) {
                    match listener.accept() {
                        Ok((stream, _)) => {
                            let _ = stream.set_nonblocking(false);
                            serve(stream, &replies, &recorded);
                        }
                        Err(err) if err.kind() == std::io::ErrorKind::WouldBlock => {
                            thread::sleep(Duration::from_millis(2));
                        }
                        Err(_) => break,
                    }
                }
            })
        };
        Mock {
            addr,
            stop,
            replies,
            recorded,
            worker: Some(worker),
        }
    }

    /// mock 监听的端口。
    pub(crate) fn port(&self) -> u16 {
        self.addr.port()
    }

    /// 拼一个指向本 mock 的 URL（路径原样接在基址后）。
    ///
    /// 便利件：当前用例一律经 [`config`] 与 `Transport` 发请求（不手拼 URL），本方法
    /// 留给调试与后续用例；未用到的夹具由文件头的 `dead_code` 豁免覆盖。
    pub(crate) fn url(&self, path: &str) -> String {
        format!("http://127.0.0.1:{}{}", self.addr.port(), path)
    }

    /// 追加一条应答脚本（队列顺序即应答顺序）。
    pub(crate) fn enqueue(&self, response: Response) {
        let mut queue = self.replies.lock().unwrap();
        queue.push_back(response);
    }

    /// 已收到的请求（按到达顺序）。
    pub(crate) fn recorded(&self) -> Vec<Recorded> {
        self.recorded.lock().unwrap().clone()
    }
}

impl Drop for Mock {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
        if let Some(worker) = self.worker.take() {
            let _ = worker.join();
        }
    }
}

/// 读一次请求并应答一次。
fn serve(
    mut stream: TcpStream,
    replies: &Arc<Mutex<VecDeque<Response>>>,
    recorded: &Arc<Mutex<Vec<Recorded>>>,
) {
    let Ok(clone) = stream.try_clone() else {
        return;
    };
    let mut reader = BufReader::new(clone);
    let Some(request) = read_request(&mut reader) else {
        return;
    };
    recorded.lock().unwrap().push(request);
    let response = replies.lock().unwrap().pop_front();
    write_response(&mut stream, response);
}

/// 读请求行 + 头 + body（按 `Content-Length`）。
fn read_request(reader: &mut BufReader<TcpStream>) -> Option<Recorded> {
    let mut line = String::new();
    if reader.read_line(&mut line).ok()? == 0 {
        return None;
    }
    let mut parts = line.split_whitespace();
    let method = parts.next()?.to_string();
    let target = parts.next()?.to_string();
    let (path, query) = match target.split_once('?') {
        Some((path, query)) => (path.to_string(), Some(query.to_string())),
        None => (target.clone(), None),
    };
    let mut headers: Vec<(String, String)> = Vec::new();
    let mut length = 0usize;
    loop {
        let mut header = String::new();
        if reader.read_line(&mut header).ok()? == 0 {
            break;
        }
        let header = header.trim_end();
        if header.is_empty() {
            break;
        }
        if let Some((key, value)) = header.split_once(':') {
            let key = key.trim().to_ascii_lowercase();
            let value = value.trim().to_string();
            if key == "content-length" {
                length = value.parse().unwrap_or(0);
            }
            headers.push((key, value));
        }
    }
    let mut body = vec![0u8; length];
    if length > 0 {
        reader.read_exact(&mut body).ok()?;
    }
    Some(Recorded {
        method,
        target,
        path,
        query,
        headers,
        body,
    })
}

/// 写一次应答（`None` ⇒ `404`）。
fn write_response(stream: &mut TcpStream, response: Option<Response>) {
    match response {
        Some(Response::Status {
            code,
            headers,
            body,
        }) => {
            let mut head = format!("HTTP/1.1 {code} {}\r\n", reason(code));
            for (key, value) in headers {
                head.push_str(&format!("{key}: {value}\r\n"));
            }
            head.push_str(&format!("content-length: {}\r\n", body.len()));
            head.push_str("connection: close\r\n\r\n");
            let _ = stream.write_all(head.as_bytes());
            let _ = stream.write_all(&body);
        }
        Some(Response::Redirect { code, location }) => {
            let head = format!(
                "HTTP/1.1 {code} {}\r\nlocation: {location}\r\ncontent-length: 0\r\nconnection: close\r\n\r\n",
                reason(code)
            );
            let _ = stream.write_all(head.as_bytes());
        }
        Some(Response::Sse { chunks, gap }) => {
            let head = "HTTP/1.1 200 OK\r\ncontent-type: text/event-stream\r\ntransfer-encoding: chunked\r\nconnection: close\r\n\r\n";
            let _ = stream.write_all(head.as_bytes());
            for chunk in chunks {
                let framed = format!("{:x}\r\n", chunk.len());
                let _ = stream.write_all(framed.as_bytes());
                let _ = stream.write_all(&chunk);
                let _ = stream.write_all(b"\r\n");
                let _ = stream.flush();
                thread::sleep(gap);
            }
            let _ = stream.write_all(b"0\r\n\r\n");
        }
        None => {
            let head = "HTTP/1.1 404 Not Found\r\ncontent-length: 0\r\nconnection: close\r\n\r\n";
            let _ = stream.write_all(head.as_bytes());
        }
    }
    let _ = stream.flush();
}

/// 状态码短语。
fn reason(code: u16) -> &'static str {
    match code {
        200 => "OK",
        201 => "Created",
        204 => "No Content",
        302 => "Found",
        400 => "Bad Request",
        401 => "Unauthorized",
        404 => "Not Found",
        409 => "Conflict",
        415 => "Unsupported Media Type",
        500 => "Internal Server Error",
        502 => "Bad Gateway",
        503 => "Service Unavailable",
        _ => "Status",
    }
}

/// 指向本 mock 的客户端配置。
///
/// `Config` 六字段全私有 ⇒ 测试只能经 `Deserialize` 构造（`allow_hosts` 收
/// `["127.0.0.0/8"]`，白名单先判 ⇒ 环回放行，§6.8）。**不声明凭据变量**
/// （`api_key_env` 缺省 `None` ⇒ 不带 `Authorization` 头）。
pub(crate) fn config(port: u16) -> llm_client::client::Config {
    serde_json::from_value(serde_json::json!({
        "scheme": "http",
        "host": "127.0.0.1",
        "port": port,
        "timeout_s": 5u64,
        "allow_hosts": ["127.0.0.0/8"],
    }))
    .unwrap()
}

/// 指向本 mock 的传输对象（HTTP 客户端建一次，禁重定向，地址钉定，§11.7.6 / §6.8）。
pub(crate) fn transport(mock: &Mock) -> llm_client::transport::Transport {
    let cfg = config(mock.port());
    let client = llm_client::transport::build_http_client(&cfg).unwrap();
    llm_client::transport::Transport::new(&client, cfg).unwrap()
}
