use std::sync::Arc;
use std::time::Duration;
use tokio::io::{AsyncBufReadExt, AsyncReadExt, AsyncWriteExt, BufReader};
use tokio::net::tcp::{OwnedReadHalf, OwnedWriteHalf};
use tokio::net::TcpStream;
use tokio::sync::Mutex;

#[derive(Clone)]
pub struct RedisClient {
    inner: Arc<Inner>,
}

struct Inner {
    host: String,
    port: u16,
    db: u32,
    password: Option<String>,
    connection: Mutex<Option<Connection>>,
}

struct Connection {
    reader: BufReader<OwnedReadHalf>,
    write: OwnedWriteHalf,
}

enum Reply {
    Value(Vec<u8>),
    Nil,
    Error,
}

impl RedisClient {
    pub fn from_url(url: &str) -> Option<Self> {
        let rest = url.strip_prefix("redis://")?;
        let (authority, db) = match rest.split_once('/') {
            Some((authority, db)) => (authority, db.parse().unwrap_or(0)),
            None => (rest, 0),
        };
        let (auth, host_port) = match authority.rsplit_once('@') {
            Some((auth, host_port)) => (Some(auth), host_port),
            None => (None, authority),
        };
        let (host, port) = match host_port.rsplit_once(':') {
            Some((host, port)) => (host.to_string(), port.parse().ok()?),
            None => (host_port.to_string(), 6379),
        };
        let password = auth.map(|auth| {
            auth.split_once(':')
                .map(|(_, password)| password)
                .unwrap_or(auth)
                .to_string()
        });
        Some(Self {
            inner: Arc::new(Inner {
                host,
                port,
                db,
                password,
                connection: Mutex::new(None),
            }),
        })
    }

    async fn connect(&self) -> Option<Connection> {
        let stream = TcpStream::connect((self.inner.host.as_str(), self.inner.port))
            .await
            .ok()?;
        let _ = stream.set_nodelay(true);
        let (read, mut write) = stream.into_split();
        let mut reader = BufReader::new(read);
        if let Some(password) = &self.inner.password {
            write_command(&mut write, &[b"AUTH", password.as_bytes()])
                .await
                .ok()?;
            match read_reply(&mut reader).await? {
                Reply::Value(_) => {}
                _ => return None,
            }
        }
        if self.inner.db != 0 {
            write_command(
                &mut write,
                &[b"SELECT", self.inner.db.to_string().as_bytes()],
            )
            .await
            .ok()?;
            match read_reply(&mut reader).await? {
                Reply::Value(_) => {}
                _ => return None,
            }
        }
        Some(Connection { reader, write })
    }

    async fn execute(&self, parts: &[&[u8]]) -> Result<Reply, ()> {
        let mut guard = self.inner.connection.lock().await;
        if guard.is_none() {
            *guard = self.connect().await;
        }
        let connection = guard.as_mut().ok_or(())?;
        write_command(&mut connection.write, parts)
            .await
            .map_err(|_| ())?;
        match read_reply(&mut connection.reader).await {
            Some(Reply::Error) | None => {
                *guard = None;
                Err(())
            }
            Some(reply) => Ok(reply),
        }
    }

    async fn command(&self, parts: &[&[u8]]) -> Option<Vec<u8>> {
        let operation = async {
            match self.execute(parts).await {
                Ok(Reply::Value(value)) => Some(value),
                Ok(Reply::Nil) => None,
                Ok(Reply::Error) | Err(()) => {
                    *self.inner.connection.lock().await = None;
                    match self.execute(parts).await {
                        Ok(Reply::Value(value)) => Some(value),
                        _ => None,
                    }
                }
            }
        };
        match tokio::time::timeout(Duration::from_millis(1500), operation).await {
            Ok(value) => value,
            Err(_) => {
                *self.inner.connection.lock().await = None;
                None
            }
        }
    }

    pub async fn get(&self, key: &str) -> Option<String> {
        let value = self.command(&[b"GET", key.as_bytes()]).await?;
        String::from_utf8(value).ok()
    }

    pub async fn set_ex(&self, key: &str, value: &str, seconds: u64) -> bool {
        self.command(&[
            b"SET",
            key.as_bytes(),
            value.as_bytes(),
            b"EX",
            seconds.to_string().as_bytes(),
        ])
        .await
        .is_some()
    }

    pub async fn del(&self, key: &str) -> bool {
        self.command(&[b"DEL", key.as_bytes()]).await.is_some()
    }
}

async fn write_command(write: &mut OwnedWriteHalf, parts: &[&[u8]]) -> std::io::Result<()> {
    let mut buffer = format!("*{}\r\n", parts.len()).into_bytes();
    for part in parts {
        buffer.extend_from_slice(format!("${}\r\n", part.len()).as_bytes());
        buffer.extend_from_slice(part);
        buffer.extend_from_slice(b"\r\n");
    }
    write.write_all(&buffer).await
}

async fn read_reply(reader: &mut BufReader<OwnedReadHalf>) -> Option<Reply> {
    let mut line = String::new();
    reader.read_line(&mut line).await.ok()?;
    let line = line.trim_end_matches(['\r', '\n']);
    let mut chars = line.chars();
    match chars.next()? {
        '+' => Some(Reply::Value(chars.as_str().as_bytes().to_vec())),
        '-' => Some(Reply::Error),
        ':' => Some(Reply::Value(chars.as_str().as_bytes().to_vec())),
        '$' => {
            let length = chars.as_str().parse::<i64>().ok()?;
            if length < 0 {
                return Some(Reply::Nil);
            }
            let mut payload = vec![0u8; length as usize + 2];
            reader.read_exact(&mut payload).await.ok()?;
            payload.truncate(length as usize);
            Some(Reply::Value(payload))
        }
        _ => Some(Reply::Error),
    }
}
