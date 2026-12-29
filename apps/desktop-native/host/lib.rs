// The few things the engine asks of the app around it: shared state, telling
// the window something changed, a channel to report through, the system's
// folders, opening links, and notifications.

use std::any::{Any, TypeId};
use std::collections::HashMap;
use std::ops::Deref;
use std::path::PathBuf;
use std::sync::{Arc, OnceLock, RwLock};

pub use kontinue_host_macros::command;
use serde::Serialize;
use serde_json::Value;
pub use url::Url;

type Listener = Box<dyn Fn(&str, Value) + Send + Sync>;

#[derive(Debug, Clone, PartialEq)]
pub struct Error(String);

impl std::fmt::Display for Error {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.0)
    }
}

impl std::error::Error for Error {}

pub type Result<T> = std::result::Result<T, Error>;

#[derive(Default)]
struct Shared {
    states: RwLock<HashMap<TypeId, &'static (dyn Any + Send + Sync)>>,
    listener: OnceLock<Listener>,
    notifier: OnceLock<Box<dyn Fn(&str, &str) + Send + Sync>>,
}

#[derive(Clone, Default)]
pub struct AppHandle(Arc<Shared>);

impl AppHandle {
    /// Keeps `state` for as long as the app runs.
    pub fn manage<T: Send + Sync + 'static>(&self, state: T) {
        self.0.states.write().unwrap().entry(TypeId::of::<T>()).or_insert_with(|| Box::leak(Box::new(state)));
    }

    /// Hears every event the engine sends the window.
    pub fn on_event(&self, listener: impl Fn(&str, Value) + Send + Sync + 'static) {
        let _ = self.0.listener.set(Box::new(listener));
    }

    pub fn on_notify(&self, notifier: impl Fn(&str, &str) + Send + Sync + 'static) {
        let _ = self.0.notifier.set(Box::new(notifier));
    }

    pub fn window(&self) -> WebviewWindow {
        WebviewWindow(self.clone())
    }
}

pub trait Manager {
    fn handle(&self) -> &AppHandle;

    fn state<T: Send + Sync + 'static>(&self) -> State<'_, T> {
        self.try_state().expect("the engine's state is set up at the start")
    }

    fn try_state<T: Send + Sync + 'static>(&self) -> Option<State<'_, T>> {
        let states = self.handle().0.states.read().unwrap();
        states.get(&TypeId::of::<T>()).and_then(|state| state.downcast_ref()).map(State)
    }

    fn path(&self) -> Paths {
        Paths
    }
}

pub trait Emitter: Manager {
    fn emit<S: Serialize + Clone>(&self, event: &str, payload: S) -> Result<()> {
        let payload = serde_json::to_value(payload).map_err(|error| Error(error.to_string()))?;
        if let Some(listener) = self.handle().0.listener.get() {
            listener(event, payload);
        }
        Ok(())
    }

    /// There is one window, so naming it changes nothing.
    fn emit_to<S: Serialize + Clone>(&self, _: &str, event: &str, payload: S) -> Result<()> {
        self.emit(event, payload)
    }
}

impl Manager for AppHandle {
    fn handle(&self) -> &AppHandle {
        self
    }
}
impl Emitter for AppHandle {}

/// The app has one window.
#[derive(Clone)]
pub struct WebviewWindow(AppHandle);

impl WebviewWindow {
    pub fn label(&self) -> &str {
        "main"
    }

    pub fn app_handle(&self) -> &AppHandle {
        &self.0
    }
}

impl Manager for WebviewWindow {
    fn handle(&self) -> &AppHandle {
        &self.0
    }
}
impl Emitter for WebviewWindow {}

pub struct State<'r, T>(&'r T);

impl<T> Clone for State<'_, T> {
    fn clone(&self) -> Self {
        *self
    }
}
impl<T> Copy for State<'_, T> {}

impl<'r, T> State<'r, T> {
    pub fn inner(&self) -> &'r T {
        self.0
    }
}

impl<T> Deref for State<'_, T> {
    type Target = T;
    fn deref(&self) -> &T {
        self.0
    }
}

pub struct Paths;

impl Paths {
    fn some(path: Option<PathBuf>) -> Result<PathBuf> {
        path.ok_or_else(|| Error("This system has no such folder.".into()))
    }
    pub fn home_dir(&self) -> Result<PathBuf> {
        Self::some(dirs::home_dir())
    }
    pub fn app_cache_dir(&self) -> Result<PathBuf> {
        Self::some(dirs::cache_dir().map(|folder| folder.join("ai.kontinue.desktop")))
    }
    pub fn app_data_dir(&self) -> Result<PathBuf> {
        Self::some(dirs::data_dir().map(|folder| folder.join("ai.kontinue.desktop")))
    }
}

pub mod ipc {
    use super::{Error, Result};
    use serde::Serialize;
    use std::marker::PhantomData;
    use std::sync::Arc;

    pub enum InvokeResponseBody {
        Json(String),
        Raw(Vec<u8>),
    }

    pub trait IpcResponse {
        fn body(self) -> Result<InvokeResponseBody>;
    }

    impl<T: Serialize> IpcResponse for T {
        fn body(self) -> Result<InvokeResponseBody> {
            serde_json::to_string(&self).map(InvokeResponseBody::Json).map_err(|error| Error(error.to_string()))
        }
    }

    pub struct Channel<T = InvokeResponseBody> {
        send: Arc<dyn Fn(InvokeResponseBody) -> Result<()> + Send + Sync>,
        kind: PhantomData<fn(T)>,
    }

    impl<T> Clone for Channel<T> {
        fn clone(&self) -> Self {
            Self { send: self.send.clone(), kind: PhantomData }
        }
    }

    impl<T> Channel<T> {
        pub fn new(send: impl Fn(InvokeResponseBody) -> Result<()> + Send + Sync + 'static) -> Self {
            Self { send: Arc::new(send), kind: PhantomData }
        }

        /// One that hands over each message as JSON.
        pub fn json(hear: impl Fn(serde_json::Value) + Send + Sync + 'static) -> Self {
            Self::new(move |body| {
                if let InvokeResponseBody::Json(text) = body {
                    hear(serde_json::from_str(&text).unwrap_or_default());
                }
                Ok(())
            })
        }

        pub fn send(&self, message: T) -> Result<()>
        where
            T: IpcResponse,
        {
            (self.send)(message.body()?)
        }
    }

    pub struct Response(pub Vec<u8>);

    impl Response {
        pub fn new(bytes: Vec<u8>) -> Self {
            Self(bytes)
        }
    }
}

pub mod async_runtime {
    use std::future::Future;
    use std::sync::OnceLock;

    static RUNTIME: OnceLock<tokio::runtime::Handle> = OnceLock::new();

    /// The app's own runtime, so there is only one.
    pub fn set(handle: tokio::runtime::Handle) {
        let _ = RUNTIME.set(handle);
    }

    fn handle() -> tokio::runtime::Handle {
        tokio::runtime::Handle::try_current().ok().or_else(|| RUNTIME.get().cloned()).expect("the runtime starts before the engine")
    }

    pub type JoinHandle<T> = tokio::task::JoinHandle<T>;

    pub fn spawn<F>(work: F) -> JoinHandle<F::Output>
    where
        F: Future + Send + 'static,
        F::Output: Send + 'static,
    {
        handle().spawn(work)
    }

    pub fn spawn_blocking<F, R>(work: F) -> JoinHandle<R>
    where
        F: FnOnce() -> R + Send + 'static,
        R: Send + 'static,
    {
        handle().spawn_blocking(work)
    }

    /// For threads outside the runtime.
    pub fn block_on<F: Future>(work: F) -> F::Output {
        match RUNTIME.get() {
            Some(handle) => handle.block_on(work),
            None => tokio::runtime::Builder::new_current_thread().enable_all().build().expect("a runtime").block_on(work),
        }
    }
}

// Opening things.

pub struct Opener;

impl Opener {
    pub fn open_path(&self, path: impl Into<String>, _: Option<&str>) -> Result<()> {
        open_path(path.into(), None)
    }
    pub fn open_url(&self, url: impl AsRef<str>, _: Option<&str>) -> Result<()> {
        open::that_detached(url.as_ref()).map_err(|error| Error(error.to_string()))
    }
}

pub fn open_path(path: impl AsRef<std::path::Path>, _: Option<&str>) -> Result<()> {
    open::that_detached(path.as_ref()).map_err(|error| Error(error.to_string()))
}

pub trait OpenerExt: Manager {
    fn opener(&self) -> Opener {
        Opener
    }
}
impl<T: Manager> OpenerExt for T {}

pub trait NotificationExt: Manager {
    fn notification(&self) -> Notification {
        Notification { app: self.handle().clone(), title: String::new(), body: String::new() }
    }
}
impl<T: Manager> NotificationExt for T {}

pub struct Notification {
    app: AppHandle,
    title: String,
    body: String,
}

impl Notification {
    pub fn builder(self) -> Self {
        self
    }
    pub fn title(mut self, title: impl Into<String>) -> Self {
        self.title = title.into();
        self
    }
    pub fn body(mut self, body: impl Into<String>) -> Self {
        self.body = body.into();
        self
    }
    pub fn show(self) -> Result<()> {
        if let Some(notify) = self.app.0.notifier.get() {
            notify(&self.title, &self.body);
        }
        Ok(())
    }
}

// The browser coming back after signing in to an MCP server.

#[derive(Default)]
pub struct OauthConfig {
    pub response: Option<std::borrow::Cow<'static, str>>,
    pub ports: Option<Vec<u16>>,
}

static WAITING: RwLock<Vec<(u16, tokio::task::AbortHandle)>> = RwLock::new(Vec::new());

/// Answers one visit on this computer only, and hands over the address.
pub fn start_with_config(config: OauthConfig, came: impl Fn(String) + Send + Sync + 'static) -> std::io::Result<u16> {
    use tokio::io::{AsyncReadExt, AsyncWriteExt};
    let listener = std::net::TcpListener::bind(("127.0.0.1", 0))?;
    listener.set_nonblocking(true)?;
    let port = listener.local_addr()?.port();
    let page = config.response.unwrap_or_else(|| "You can close this window.".into());
    let task = async_runtime::spawn(async move {
        let Ok(listener) = tokio::net::TcpListener::from_std(listener) else { return };
        while let Ok((mut socket, _)) = listener.accept().await {
            let mut head = Vec::new();
            let mut part = [0; 2048];
            while !head.windows(4).any(|end| end == b"\r\n\r\n") && head.len() < 32_768 {
                match socket.read(&mut part).await {
                    Ok(0) | Err(_) => break,
                    Ok(read) => head.extend_from_slice(&part[..read]),
                }
            }
            let answer = format!("HTTP/1.1 200 OK\r\nContent-Type: text/html; charset=utf-8\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{page}", page.len());
            let _ = socket.write_all(answer.as_bytes()).await;
            let path = String::from_utf8_lossy(&head).split_whitespace().nth(1).unwrap_or("/").to_string();
            // Browsers also ask for an icon.
            if path.contains('?') {
                came(format!("http://127.0.0.1:{port}{path}"));
                break;
            }
        }
    });
    WAITING.write().unwrap().push((port, task.abort_handle()));
    Ok(port)
}

pub fn cancel(port: u16) -> std::io::Result<()> {
    WAITING.write().unwrap().retain(|(waiting, task)| {
        if *waiting == port {
            task.abort();
        }
        *waiting != port
    });
    Ok(())
}
