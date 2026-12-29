// A web server for tests: gives its answers in order, remembers what it was asked.

use std::sync::{Arc, Mutex};

use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpListener;

pub struct Server {
    pub url: String,
    requests: Arc<Mutex<Vec<String>>>,
}

impl Server {
    /// Status, one extra header line, and body of each answer, in order.
    pub async fn start(answers: Vec<(u16, &'static str, String)>) -> Self {
        let mut answers = answers.into_iter();
        Self::with(move |_| answers.next()).await
    }

    /// Answers each request by what it asks for, until `answer` has none.
    pub async fn with(mut answer: impl FnMut(&str) -> Option<(u16, &'static str, String)> + Send + 'static) -> Self {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let url = format!("http://{}", listener.local_addr().unwrap());
        let requests = Arc::new(Mutex::new(Vec::new()));
        let seen = requests.clone();
        tokio::spawn(async move {
            loop {
                let (mut stream, _) = listener.accept().await.unwrap();
                let mut request = Vec::new();
                let mut chunk = [0; 4096];
                loop {
                    let text = String::from_utf8_lossy(&request).to_string();
                    if let Some((head, sent)) = text.split_once("\r\n\r\n") {
                        let length = head.lines().find_map(|line| line.to_lowercase().strip_prefix("content-length: ").and_then(|n| n.parse().ok()));
                        if sent.len() >= length.unwrap_or(0) {
                            break;
                        }
                    }
                    let read = stream.read(&mut chunk).await.unwrap();
                    if read == 0 {
                        break;
                    }
                    request.extend_from_slice(&chunk[..read]);
                }
                let request = String::from_utf8_lossy(&request).to_string();
                seen.lock().unwrap().push(request.clone());
                let Some((status, header, body)) = answer(&request) else { return };
                let header = if header.is_empty() { String::new() } else { format!("{header}\r\n") };
                let answer = format!("HTTP/1.1 {status} X\r\n{header}Content-Length: {}\r\nConnection: close\r\n\r\n{body}", body.len());
                let _ = stream.write_all(answer.as_bytes()).await;
            }
        });
        Self { url, requests }
    }

    pub fn requests(&self) -> Vec<String> {
        self.requests.lock().unwrap().clone()
    }
}
