use crate::model::{self, ModelServer};
use crate::{Clip, Desk, FakeChat, Hold, ReleaseServer, Seed};
use serde_json::{Value, json};
use speechify_app::{Computer, EVENT, Folders, Updates};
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
    releases: ReleaseServer,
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

    fn updates(&self) -> Updates<MockRuntime> {
        self.releases.updates()
    }
}

type Subscribers = Arc<Mutex<Vec<Sender<String>>>>;

pub struct Backend {
    app: AppHandle<MockRuntime>,
    data: PathBuf,
    desk: Desk,
    chat: Option<FakeChat>,
    answer: Hold,
    download: Option<ModelServer>,
    releases: ReleaseServer,
    subscribers: Subscribers,
}

impl Backend {
    pub fn serve(seed: &Seed, dir: &Path, work: impl FnOnce(Arc<Backend>) + Send + 'static) -> Result<()> {
        let _ = std::fs::remove_dir_all(dir);
        let data = dir.join("data");
        let (chat, answer) = match seed.language_model.clone().map(crate::LanguageModel::serve) {
            Some((chat, answer)) => (Some(chat), answer),
            None => (None, Hold::open()),
        };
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
        let releases = ReleaseServer::serving(seed.releases.clone());
        let fixture = Fixture {
            folders: Folders {
                data: data.clone(),
                models,
            },
            model,
            desk: desk.clone(),
            keyboard_fails: seed.keyboard_fails.clone(),
            releases: releases.clone(),
        };
        let mut context = speechify_app::context();
        if let Some(version) = &seed.installed {
            context.package_info_mut().version = version.parse()?;
        }
        context
            .config_mut()
            .plugins
            .0
            .insert("updater".to_string(), releases.plugin_config());
        let app = speechify_app::app(tauri::test::mock_builder(), fixture).build(context)?;
        let subscribers = Subscribers::default();
        let heard = Arc::clone(&subscribers);
        app.listen_any(EVENT, move |event| {
            let payload = event.payload().to_string();
            heard
                .lock()
                .unwrap()
                .retain(|sender| sender.send(payload.clone()).is_ok());
        });
        let mut waiting = Some((work, data, desk, chat, answer, download, releases, subscribers));
        app.run(move |app, event| {
            if let (RunEvent::Ready, Some((work, data, desk, chat, answer, download, releases, subscribers))) =
                (event, waiting.take())
            {
                let backend = Backend {
                    app: app.clone(),
                    data,
                    desk,
                    chat,
                    answer,
                    download,
                    releases,
                    subscribers,
                };
                std::thread::spawn(move || work(Arc::new(backend)));
            }
        });
        Ok(())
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

    pub fn speak(&self, clip: &Clip) -> Result<()> {
        self.desk.speak_into_this_press(&clip.samples())
    }

    pub fn let_the_model_answer(&self) {
        self.answer.release();
    }

    pub fn finish_download(&self) {
        if let Some(server) = &self.download {
            server.let_through();
        }
    }

    pub fn release_pages(&self) -> Vec<Option<u32>> {
        self.releases.pages()
    }

    pub fn installs(&self) -> Vec<String> {
        self.releases.installs()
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
