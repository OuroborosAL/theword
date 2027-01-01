//! 进程内 HTTP/1.1 客户端：钉定地址、禁重定向、禁系统代理、rustls TLS。
//!
//! 只服务本 crate 的推理传输面：`GET` / `POST`、固定头、正文流。不跟随跳转，
//! 不读系统代理，连接只打到构造期已经校验过的 `SocketAddr`。

use std::fmt;
use std::net::SocketAddr;
use std::sync::Arc;

use futures_util::stream::{self, Stream};
use rustls::pki_types::ServerName;
use tokio::io::{AsyncRead, AsyncReadExt, AsyncWrite, AsyncWriteExt};
use tokio::net::TcpStream;
use tokio_rustls::TlsConnector;

/// HTTP 客户端失败面。
#[derive(Debug)]
pub struct Error {
    kind: ErrorKind,
    message: String,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum ErrorKind {
    Connect,
    Timeout,
    Other,
}

impl Error {
    fn new(kind: ErrorKind, message: impl Into<String>) -> Self {
        Self {
            kind,
            message: message.into(),
        }
    }

    fn connect(message: impl Into<String>) -> Self {
        Self::new(ErrorKind::Connect, message)
    }

    fn other(message: impl Into<String>) -> Self {
        Self::new(ErrorKind::Other, message)
    }

    /// 连接失败。
    #[must_use]
    pub fn is_connect(&self) -> bool {
        self.kind == ErrorKind::Connect
    }

    /// 超时。
    #[must_use]
    pub fn is_timeout(&self) -> bool {
        self.kind == ErrorKind::Timeout
    }
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.message)
    }
}

impl std::error::Error for Error {}

/// 仅 `http` / `https` 的基址。
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Url {
    scheme: String,
    host: String,
    port: u16,
    path: String,
}

impl Url {
    /// 解析 `<scheme>://<host>:<port>/...`。
    pub fn parse(text: &str) -> Result<Self, Error> {
        let Some((scheme, rest)) = text.split_once("://") else {
            return Err(Error::other("url missing scheme"));
        };
        if scheme != "http" && scheme != "https" {
            return Err(Error::other("url scheme is not http or https"));
        }
        let (authority, path) = match rest.split_once('/') {
            Some((authority, path)) => (authority, format!("/{path}")),
            None => (rest, "/".to_owned()),
        };
        let (host, port) = split_authority(authority, scheme)?;
        Ok(Self {
            scheme: scheme.to_owned(),
            host,
            port,
            path,
        })
    }

    /// 用绝对路径替换当前 path。
    pub fn join(&self, path: &str) -> Result<Self, Error> {
        if !path.starts_with('/') {
            return Err(Error::other("joined path must be absolute"));
        }
        let mut next = self.clone();
        next.path = path.to_owned();
        Ok(next)
    }

    /// URL scheme。
    #[must_use]
    pub fn scheme(&self) -> &str {
        &self.scheme
    }

    fn request_target(&self) -> &str {
        if self.path.is_empty() {
            "/"
        } else {
            &self.path
        }
    }

    fn host_header(&self) -> String {
        let default_port = if self.scheme == "https" { 443 } else { 80 };
        if self.port == default_port {
            self.host.clone()
        } else if self.host.contains(':') {
            format!("[{}]:{}", self.host, self.port)
        } else {
            format!("{}:{}", self.host, self.port)
        }
    }
}

fn split_authority(authority: &str, scheme: &str) -> Result<(String, u16), Error> {
    let default_port = if scheme == "https" { 443 } else { 80 };
    if let Some(rest) = authority.strip_prefix('[') {
        let Some((host, tail)) = rest.split_once(']') else {
            return Err(Error::other("invalid ipv6 authority"));
        };
        let port = if let Some(port) = tail.strip_prefix(':') {
            port.parse::<u16>()
                .map_err(|_err| Error::other("invalid url port"))?
        } else if tail.is_empty() {
            default_port
        } else {
            return Err(Error::other("invalid ipv6 authority"));
        };
        return Ok((host.to_owned(), port));
    }
    match authority.rsplit_once(':') {
        Some((host, port)) if !host.contains(':') => {
            let port = port
                .parse::<u16>()
                .map_err(|_err| Error::other("invalid url port"))?;
            Ok((host.to_owned(), port))
        }
        _ => Ok((authority.to_owned(), default_port)),
    }
}

/// 钉定地址的 HTTP 客户端。
#[derive(Clone)]
pub struct Client {
    pinned: Arc<Vec<SocketAddr>>,
    authorization: Option<String>,
    tls: Arc<rustls::ClientConfig>,
}

impl fmt::Debug for Client {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Client")
            .field("pinned", &self.pinned)
            .field("authorization", &self.authorization.as_ref().map(|_| "***"))
            .finish()
    }
}

impl Client {
    /// 用已校验地址和可选 `Authorization` 值构造客户端。
    pub fn new(pinned: Vec<SocketAddr>, authorization: Option<String>) -> Result<Self, Error> {
        Ok(Self {
            pinned: Arc::new(pinned),
            authorization,
            tls: Arc::new(tls_config()?),
        })
    }

    /// `GET`。
    pub async fn get(&self, url: Url) -> Result<Response, Error> {
        self.send("GET", url, None).await
    }

    /// `POST` JSON。
    pub async fn post_json<T: serde::Serialize>(
        &self,
        url: Url,
        body: &T,
    ) -> Result<Response, Error> {
        let payload = serde_json::to_vec(body).map_err(|err| Error::other(err.to_string()))?;
        self.send("POST", url, Some(payload)).await
    }

    async fn send(&self, method: &str, url: Url, body: Option<Vec<u8>>) -> Result<Response, Error> {
        let stream = self.connect_pinned(url.port).await?;
        if url.scheme == "https" {
            let tls = tls_connect(stream, &url.host, Arc::clone(&self.tls)).await?;
            write_and_read(tls, method, &url, self.authorization.as_deref(), body).await
        } else {
            write_and_read(stream, method, &url, self.authorization.as_deref(), body).await
        }
    }

    async fn connect_pinned(&self, port: u16) -> Result<TcpStream, Error> {
        let mut last = Error::connect("no pinned address");
        let mut tried = false;
        for addr in self.pinned.iter().copied() {
            let target = if addr.port() == port {
                addr
            } else {
                SocketAddr::new(addr.ip(), port)
            };
            tried = true;
            match connect(target).await {
                Ok(stream) => return Ok(stream),
                Err(err) => last = err,
            }
        }
        if tried {
            Err(last)
        } else {
            Err(Error::connect("no pinned address"))
        }
    }
}

fn tls_config() -> Result<rustls::ClientConfig, Error> {
    let mut roots = rustls::RootCertStore::empty();
    roots.extend(webpki_roots::TLS_SERVER_ROOTS.iter().cloned());
    Ok(rustls::ClientConfig::builder_with_provider(Arc::new(
        rustls::crypto::aws_lc_rs::default_provider(),
    ))
    .with_safe_default_protocol_versions()
    .map_err(|err| Error::other(err.to_string()))?
    .with_root_certificates(roots)
    .with_no_client_auth())
}

async fn connect(addr: SocketAddr) -> Result<TcpStream, Error> {
    TcpStream::connect(addr)
        .await
        .map_err(|err| Error::connect(err.to_string()))
}

async fn tls_connect(
    stream: TcpStream,
    host: &str,
    config: Arc<rustls::ClientConfig>,
) -> Result<tokio_rustls::client::TlsStream<TcpStream>, Error> {
    let server_name = ServerName::try_from(host.to_owned())
        .map_err(|_err| Error::other("invalid tls server name"))?;
    TlsConnector::from(config)
        .connect(server_name, stream)
        .await
        .map_err(|err| Error::connect(err.to_string()))
}

async fn write_and_read<S>(
    mut stream: S,
    method: &str,
    url: &Url,
    authorization: Option<&str>,
    body: Option<Vec<u8>>,
) -> Result<Response, Error>
where
    S: AsyncRead + AsyncWrite + Unpin + Send + 'static,
{
    let mut request = String::new();
    request.push_str(method);
    request.push(' ');
    request.push_str(url.request_target());
    request.push_str(" HTTP/1.1\r\nHost: ");
    request.push_str(&url.host_header());
    request.push_str("\r\nConnection: close\r\n");
    if let Some(value) = authorization {
        request.push_str("Authorization: ");
        request.push_str(value);
        request.push_str("\r\n");
    }
    if let Some(payload) = body.as_ref() {
        request.push_str("Content-Type: application/json\r\n");
        request.push_str("Content-Length: ");
        request.push_str(&payload.len().to_string());
        request.push_str("\r\n");
    }
    request.push_str("\r\n");
    let mut wire = request.into_bytes();
    if let Some(payload) = body {
        wire.extend_from_slice(&payload);
    }
    stream
        .write_all(&wire)
        .await
        .map_err(|err| Error::other(err.to_string()))?;
    stream
        .flush()
        .await
        .map_err(|err| Error::other(err.to_string()))?;
    read_response(stream).await
}

/// HTTP 应答。
pub struct Response {
    status: u16,
    headers: Vec<(String, String)>,
    body: BodyState,
}

enum BodyState {
    Ready {
        leftover: Vec<u8>,
        stream: Box<dyn AsyncRead + Unpin + Send>,
        mode: BodyMode,
    },
}

impl fmt::Debug for Response {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Response")
            .field("status", &self.status)
            .field("headers", &self.headers)
            .finish()
    }
}

#[derive(Clone, Copy)]
enum BodyMode {
    Length(u64),
    Chunked,
    Close,
}

impl Response {
    /// 状态码。
    #[must_use]
    pub fn status(&self) -> u16 {
        self.status
    }

    /// `Content-Length`，没有则 `None`。
    #[must_use]
    pub fn content_length(&self) -> Option<u64> {
        header_value(&self.headers, "content-length").and_then(|value| value.parse().ok())
    }

    /// 取响应头。
    #[must_use]
    pub fn header(&self, name: &str) -> Option<&str> {
        header_value(&self.headers, name)
    }

    /// 正文流。
    pub fn bytes_stream(
        self,
    ) -> std::pin::Pin<Box<dyn Stream<Item = Result<Vec<u8>, Error>> + Send>> {
        Box::pin(stream::unfold(self.body, |state| async move {
            let BodyState::Ready {
                mut leftover,
                mut stream,
                mut mode,
            } = state;
            match read_body_chunk(&mut leftover, stream.as_mut(), &mut mode).await {
                Ok(None) => None,
                Ok(Some(chunk)) => Some((
                    Ok(chunk),
                    BodyState::Ready {
                        leftover,
                        stream,
                        mode,
                    },
                )),
                Err(err) => Some((
                    Err(err),
                    BodyState::Ready {
                        leftover,
                        stream,
                        mode,
                    },
                )),
            }
        }))
    }
}

fn header_value<'a>(headers: &'a [(String, String)], name: &str) -> Option<&'a str> {
    headers
        .iter()
        .find(|(key, _)| key.eq_ignore_ascii_case(name))
        .map(|(_, value)| value.as_str())
}

async fn read_response<S>(mut stream: S) -> Result<Response, Error>
where
    S: AsyncRead + Unpin + Send + 'static,
{
    let mut buf = Vec::new();
    let header_end = loop {
        if let Some(at) = find_header_end(&buf) {
            break at;
        }
        let mut tmp = [0u8; 1024];
        let n = stream
            .read(&mut tmp)
            .await
            .map_err(|err| Error::other(err.to_string()))?;
        if n == 0 {
            return Err(Error::other("connection closed before headers"));
        }
        buf.extend_from_slice(&tmp[..n]);
        if buf.len() > 64 * 1024 {
            return Err(Error::other("response headers too large"));
        }
    };
    let header_text = std::str::from_utf8(&buf[..header_end])
        .map_err(|_err| Error::other("response headers are not utf-8"))?;
    let (status, headers) = parse_headers(header_text)?;
    let leftover = buf[header_end + 4..].to_vec();
    let mode = body_mode(&headers);
    Ok(Response {
        status,
        headers,
        body: BodyState::Ready {
            leftover,
            stream: Box::new(stream),
            mode,
        },
    })
}

fn find_header_end(buf: &[u8]) -> Option<usize> {
    buf.windows(4).position(|window| window == b"\r\n\r\n")
}

fn parse_headers(text: &str) -> Result<(u16, Vec<(String, String)>), Error> {
    let mut lines = text.split("\r\n");
    let status_line = lines
        .next()
        .ok_or_else(|| Error::other("missing status line"))?;
    let mut parts = status_line.split_whitespace();
    let _http = parts.next();
    let status = parts
        .next()
        .ok_or_else(|| Error::other("missing status code"))?
        .parse::<u16>()
        .map_err(|_err| Error::other("invalid status code"))?;
    let mut headers = Vec::new();
    for line in lines {
        if line.is_empty() {
            continue;
        }
        let Some((name, value)) = line.split_once(':') else {
            return Err(Error::other("invalid response header"));
        };
        headers.push((name.trim().to_ascii_lowercase(), value.trim().to_owned()));
    }
    Ok((status, headers))
}

fn body_mode(headers: &[(String, String)]) -> BodyMode {
    if header_value(headers, "transfer-encoding")
        .is_some_and(|value| value.to_ascii_lowercase().contains("chunked"))
    {
        BodyMode::Chunked
    } else if let Some(len) = header_value(headers, "content-length").and_then(|v| v.parse().ok()) {
        BodyMode::Length(len)
    } else {
        BodyMode::Close
    }
}

async fn read_body_chunk(
    leftover: &mut Vec<u8>,
    stream: &mut (dyn AsyncRead + Unpin + Send),
    mode: &mut BodyMode,
) -> Result<Option<Vec<u8>>, Error> {
    match mode {
        BodyMode::Length(remaining) => {
            if *remaining == 0 {
                return Ok(None);
            }
            let chunk = read_some(leftover, stream).await?;
            if chunk.is_empty() {
                return Err(Error::other("connection closed before content-length"));
            }
            let take = usize::try_from(*remaining)
                .unwrap_or(usize::MAX)
                .min(chunk.len());
            *remaining = remaining.saturating_sub(u64::try_from(take).unwrap_or(u64::MAX));
            if take < chunk.len() {
                leftover.extend_from_slice(&chunk[take..]);
            }
            Ok(Some(chunk[..take].to_vec()))
        }
        BodyMode::Chunked => read_chunked(leftover, stream).await,
        BodyMode::Close => {
            let chunk = read_some(leftover, stream).await?;
            if chunk.is_empty() {
                Ok(None)
            } else {
                Ok(Some(chunk))
            }
        }
    }
}

async fn read_chunked(
    leftover: &mut Vec<u8>,
    stream: &mut (dyn AsyncRead + Unpin + Send),
) -> Result<Option<Vec<u8>>, Error> {
    let size_line = read_line(leftover, stream).await?;
    let size_text = size_line.split(';').next().unwrap_or("").trim();
    let size =
        usize::from_str_radix(size_text, 16).map_err(|_err| Error::other("invalid chunk size"))?;
    if size == 0 {
        return Ok(None);
    }
    let mut data = vec![0u8; size];
    read_exact(leftover, stream, &mut data).await?;
    let mut crlf = [0u8; 2];
    read_exact(leftover, stream, &mut crlf).await?;
    if crlf != *b"\r\n" {
        return Err(Error::other("chunk missing crlf"));
    }
    Ok(Some(data))
}

async fn read_line(
    leftover: &mut Vec<u8>,
    stream: &mut (dyn AsyncRead + Unpin + Send),
) -> Result<String, Error> {
    loop {
        if let Some(at) = leftover.windows(2).position(|window| window == b"\r\n") {
            let line = leftover.drain(..at).collect::<Vec<_>>();
            leftover.drain(..2);
            return String::from_utf8(line).map_err(|_err| Error::other("chunk size is not utf-8"));
        }
        fill(leftover, stream).await?;
        if leftover.is_empty() {
            return Err(Error::other("connection closed in chunk header"));
        }
    }
}

async fn read_exact(
    leftover: &mut Vec<u8>,
    stream: &mut (dyn AsyncRead + Unpin + Send),
    out: &mut [u8],
) -> Result<(), Error> {
    let mut filled = 0;
    while filled < out.len() {
        if leftover.is_empty() {
            fill(leftover, stream).await?;
            if leftover.is_empty() {
                return Err(Error::other("connection closed in chunk body"));
            }
        }
        let take = (out.len() - filled).min(leftover.len());
        out[filled..filled + take].copy_from_slice(&leftover[..take]);
        leftover.drain(..take);
        filled += take;
    }
    Ok(())
}

async fn read_some(
    leftover: &mut Vec<u8>,
    stream: &mut (dyn AsyncRead + Unpin + Send),
) -> Result<Vec<u8>, Error> {
    if !leftover.is_empty() {
        return Ok(std::mem::take(leftover));
    }
    let mut tmp = [0u8; 8192];
    let n = stream
        .read(&mut tmp)
        .await
        .map_err(|err| Error::other(err.to_string()))?;
    Ok(tmp[..n].to_vec())
}

async fn fill(
    leftover: &mut Vec<u8>,
    stream: &mut (dyn AsyncRead + Unpin + Send),
) -> Result<(), Error> {
    let mut tmp = [0u8; 1024];
    let n = stream
        .read(&mut tmp)
        .await
        .map_err(|err| Error::other(err.to_string()))?;
    leftover.extend_from_slice(&tmp[..n]);
    Ok(())
}
