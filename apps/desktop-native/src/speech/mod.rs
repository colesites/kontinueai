// Talking instead of typing. The microphone goes to a live transcription, so
// the words appear while you talk. The first minute is kept as well: if the
// live connection can't be made, it is transcribed in one go when you stop
// (apps/web/src/app/api/desktop/transcribe, …/live).

mod live;
mod mic;
pub mod read;
pub mod words;

use std::future::Future;
use std::pin::Pin;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use base64::Engine as _;
use serde_json::{Value, json};
use tokio::sync::mpsc::UnboundedSender;

use live::{Pass, Up};

/// Longest recording to transcribe in one go; the server takes a little more.
const MOST_RECORDED: Duration = Duration::from_secs(60);
const MOST_SAMPLES: usize = mic::RATE as usize * 65;
/// It stops by itself after this long, or after a silence.
const MOST_LIVE: Duration = Duration::from_secs(10 * 60);
const SILENCE: Duration = Duration::from_secs(60);

/// Asks our own server, as you.
pub type Post = Arc<dyn Fn(&'static str, Value) -> Pin<Box<dyn Future<Output = Result<Value, String>> + Send>> + Send + Sync>;

pub enum News {
    /// The microphone is on.
    Listening,
    Words(String),
    /// From 0 to 1, about ten times a second.
    Level(f32),
    /// The live connection is gone; words come after stopping.
    NotLive,
    /// It has run long enough, or nothing was said for a while.
    Limit,
    /// It ended: everything that was said, or why not.
    Ended(Result<String, String>),
}

/// One dictation. Dropped, it ends at once and says nothing more.
pub struct Dictation { stop: tokio::sync::watch::Sender<bool>, task: tokio::task::JoinHandle<()> }

impl Dictation {
    /// Turns the microphone off and waits for the last words.
    pub fn stop(&self) { self.stop.send_replace(true); }
}

impl Drop for Dictation {
    fn drop(&mut self) { self.task.abort(); }
}

struct Recording { kept: Vec<i16>, length: usize, spoke: Instant, live: bool }

pub fn start(runtime: &tokio::runtime::Handle, post: Post, tell: impl Fn(News) + Send + Sync + 'static) -> Dictation {
    let (stop, mut stopped) = tokio::sync::watch::channel(false);
    let task = runtime.spawn(async move {
        let tell = Arc::new(tell);
        let ended = listen(post, tell.clone(), &mut stopped).await;
        tell(News::Ended(ended));
    });
    Dictation { stop, task }
}

async fn listen(post: Post, tell: Arc<dyn Fn(News) + Send + Sync>, stopped: &mut tokio::sync::watch::Receiver<bool>) -> Result<String, String> {
    let started = Instant::now();
    let recording = Arc::new(Mutex::new(Recording { kept: Vec::new(), length: 0, spoke: started, live: true }));
    let (up, sound) = live::pipe();
    // Sound from before it is up waits in the pipe.
    let connection = tokio::spawn({
        let (post, tell, recording) = (post.clone(), tell.clone(), recording.clone());
        async move {
            let heard = {
                let (tell, recording) = (tell.clone(), recording.clone());
                move |text| {
                    recording.lock().unwrap().spoke = Instant::now();
                    tell(News::Words(text));
                }
            };
            let pass = post("/api/desktop/transcribe/live", json!({})).await.map_err(|error| tracing::warn!(error, "no pass for live dictation")).ok();
            let said = match pass.as_ref().and_then(Pass::read).filter(|pass| pass.url.starts_with("wss://")) {
                Some(pass) => live::run(pass, sound, heard).await,
                None => None,
            };
            if said.is_none() { recording.lock().unwrap().live = false; tell(News::NotLive); }
            said
        }
    });
    let connection = Aborts(connection);
    let microphone = {
        let (tell, recording, up) = (tell.clone(), recording.clone(), up.clone());
        tokio::task::spawn_blocking(move || mic::open(Box::new(move |samples, level| hear(&recording, &up, &*tell, started, samples, level)))).await.map_err(|error| error.to_string())??
    };
    tell(News::Listening);
    let _ = stopped.wait_for(|stop| *stop).await;
    drop(microphone);
    let _ = up.send(Up::Done);
    let mut connection = connection;
    if let Ok(Some(said)) = (&mut connection.0).await { return Ok(said) }
    let (kept, length) = { let mut kept = recording.lock().unwrap(); (std::mem::take(&mut kept.kept), kept.length) };
    if length > MOST_SAMPLES { return Err("The connection dropped. What was heard so far is in the message.".into()) }
    let audio = base64::engine::general_purpose::STANDARD.encode(mic::wav(&kept));
    let answer = post("/api/desktop/transcribe", json!({ "audio": audio })).await?;
    Ok(answer["text"].as_str().unwrap_or_default().into())
}

struct Aborts(tokio::task::JoinHandle<Option<String>>);
impl Drop for Aborts { fn drop(&mut self) { self.0.abort(); } }

fn hear(recording: &Mutex<Recording>, up: &UnboundedSender<Up>, tell: &(dyn Fn(News) + Send + Sync), started: Instant, samples: Vec<i16>, level: f32) {
    let over = {
        let mut now = recording.lock().unwrap();
        if now.length < MOST_SAMPLES { now.kept.extend_from_slice(&samples); }
        now.length += samples.len();
        started.elapsed() >= if now.live { MOST_LIVE } else { MOST_RECORDED } || (now.live && now.spoke.elapsed() >= SILENCE)
    };
    let _ = up.send(Up::Sound(samples));
    tell(News::Level(level));
    if over { tell(News::Limit); }
}
