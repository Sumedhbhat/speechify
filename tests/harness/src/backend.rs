use crate::model::{self, ModelServer};
use crate::{Clip, Desk, FakeChat, Seed};
use serde_json::{Value, json};
use speechify_app::{Computer, EVENT, Folders};
use speechify_core::{Key, Library, ModelFile, Result};
use std::path::{Path, PathBuf};
use std::sync::mpsc::{Receiver, Sender, channel};
use std::sync::{Arc, Mutex};
use tauri::ipc::{CallbackFn, InvokeBody};
use tauri::test::{INVOKE_KEY, MockRuntime, get_ipc_response};
use tauri::webview::InvokeRequest;
use tauri::{AppHandle, Listener, Manager, RunEvent};

struct Fixture {
    folders: Folders,
    model: ModelFile,
    desk: Desk,
    keyboard_fails: Option<String>,
}

impl Computer<MockRuntime> for Fixture {
    type Platform = Desk;

    fn folders(&self, _: &AppHandle<MockRuntime>) -> tauri::Result<Folders> {
        Ok(self.folders.clone())
    }

    fn speech_model(&self) -> ModelFile {
        self.model.clone()
    }

    fn platform(&self) -> Result<Desk> {
        match &self.keyboard_fails {
            Some(reason) => Err(reason.clone().into()),
            None => Ok(self.desk.clone()),
        }
    }
}

type Subscribers = Arc<Mutex<Vec<Sender<String>>>>;

pub struct Backend {
    app: AppHandle<MockRuntime>,
    data: PathBuf,
    desk: Desk,
    chat: Option<FakeChat>,
    download: Option<ModelServer>,
    subscribers: Subscribers,
}

impl Backend {
    pub fn start(seed: &Seed, dir: &Path) -> Result<Backend> {
        let _ = std::fs::remove_dir_all(dir);
        let data = dir.join("data");
        let chat = seed.language_model.clone().map(crate::LanguageModel::serve);
        seed.plant(&data, chat.as_ref())?;
        let download = seed.download.then(|| ModelServer::serving(model::path()));
        let (models, model) = match &download {
            Some(server) => {
                let model = ModelFile {
                    url: server.url.clone(),
                    ..ModelFile::reference()
                };
                (dir.join("models"), model)
            }
            None => (model::folder(), ModelFile::reference()),
        };
        let desk = Desk::default();
        let fixture = Fixture {
            folders: Folders {
                data: data.clone(),
                models,
            },
            model,
            desk: desk.clone(),
            keyboard_fails: seed.keyboard_fails.clone(),
        };
        let subscribers = Subscribers::default();
        let app = run(fixture, Arc::clone(&subscribers))?;
        Ok(Backend {
            app,
            data,
            desk,
            chat,
            download,
            subscribers,
        })
    }

    pub fn invoke(&self, label: &str, cmd: &str, args: Value) -> std::result::Result<Value, Value> {
        let webview = self
            .app
            .get_webview_window(label)
            .ok_or_else(|| json!(format!("there is no window {label}")))?;
        let url = webview.url().map_err(|error| json!(error.to_string()))?;
        let request = InvokeRequest {
            cmd: cmd.to_string(),
            callback: CallbackFn(0),
            error: CallbackFn(1),
            url,
            body: InvokeBody::Json(args),
            headers: tauri::http::HeaderMap::default(),
            invoke_key: INVOKE_KEY.to_string(),
        };
        let body = get_ipc_response(&webview, request)?;
        Ok(body.deserialize::<Value>().unwrap_or(Value::Null))
    }

    pub fn events(&self) -> Receiver<String> {
        let (sender, events) = channel();
        self.subscribers.lock().unwrap().push(sender);
        events
    }

    fn key(&self) -> Key {
        self.app.state::<Library>().settings().key
    }

    pub fn press(&self) {
        self.desk.press(self.key());
    }

    pub fn release(&self) {
        self.desk.release(self.key());
    }

    pub fn speak(&self, clip: &Clip) {
        self.desk.speak_into_this_press(&clip.samples());
    }

    pub fn finish_download(&self) {
        if let Some(server) = &self.download {
            server.let_through();
        }
    }

    pub fn unplug_microphone(&self) {
        self.desk.unplug_microphone();
    }

    pub fn pasted(&self) -> Vec<String> {
        self.desk.pasted()
    }

    pub fn chats(&self) -> Vec<Value> {
        self.chat.as_ref().map(FakeChat::chats).unwrap_or_default()
    }

    pub fn saved(&self, file: &str) -> Option<String> {
        let name = Path::new(file).file_name()?;
        std::fs::read_to_string(self.data.join(name)).ok()
    }
}

fn run(fixture: Fixture, subscribers: Subscribers) -> Result<AppHandle<MockRuntime>> {
    let (handle, started) = channel();
    std::thread::spawn(move || {
        let built = speechify_app::app(tauri::test::mock_builder(), fixture).build(speechify_app::context());
        let app = match built {
            Ok(app) => app,
            Err(error) => {
                let _ = handle.send(Err(error.to_string()));
                return;
            }
        };
        app.listen_any(EVENT, move |event| {
            let payload = event.payload().to_string();
            subscribers
                .lock()
                .unwrap()
                .retain(|sender| sender.send(payload.clone()).is_ok());
        });
        let mut handle = Some(handle);
        app.run(move |app, event| {
            if let (RunEvent::Ready, Some(handle)) = (event, handle.take()) {
                let _ = handle.send(Ok(app.clone()));
            }
        });
    });
    Ok(started.recv()??)
}
