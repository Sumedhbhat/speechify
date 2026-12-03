use super::*;
use crate::testing::{temp_dir, Reply, Server};

#[test]
fn catalog_is_consistent() {
    let all = models();
    assert_eq!(all.len(), 2);
    for model in &all {
        assert_eq!(model.sha256.len(), 64);
        assert!(model.url.starts_with("https://huggingface.co/handy-computer/") && model.url.ends_with(&model.file));
        assert!(
            model.url.contains("/resolve/") && !model.url.contains("/main/"),
            "{} must be pinned",
            model.id
        );
        assert!(model.bytes > 100_000_000 && !model.notes.is_empty());
    }
    assert_eq!(find("whisper-large-v3").unwrap().name, "Whisper large-v3");
    assert_eq!(find("nope").unwrap_err(), "Unknown speech model \"nope\"");

    // Dictation streams; the teacher wants the most accurate model.
    assert!(dictation().streaming);
    assert_eq!(dictation().id, "parakeet-unified-en-0.6b");
    assert!(!teacher().streaming);
    assert_eq!(teacher().id, "whisper-large-v3");
}

fn device(class: DeviceClass, memory_mb: u64, name: &str) -> Device {
    Device {
        name: name.into(),
        kind: "vulkan".into(),
        memory_mb,
        class,
    }
}

#[test]
fn only_a_graphics_card_gets_the_cleanup_model() {
    let cpu = device(DeviceClass::Cpu, 16_000, "AMD Ryzen 5 3500U");
    let igpu = device(DeviceClass::IntegratedGpu, 8000, "AMD Radeon Vega 8");
    let small = device(DeviceClass::Gpu, 2048, "GeForce MX150");
    let rtx = device(DeviceClass::Gpu, 8188, "NVIDIA GeForce RTX 4060 Laptop GPU");
    let bigger = device(DeviceClass::Gpu, 12_288, "NVIDIA GeForce RTX 4070");
    let laptop = plan(&[cpu.clone(), rtx.clone()]);
    assert!(laptop.rewrite);
    assert_eq!(
        laptop.reason,
        format!(
            "Found NVIDIA GeForce RTX 4060 Laptop GPU with 8 GB: running {} and the cleanup model on it",
            dictation().name
        )
    );
    assert!(plan(&[rtx, bigger]).reason.contains("RTX 4070"));
    // Integrated graphics, a small card or no card at all: no cleanup model.
    for machine in [vec![cpu.clone()], vec![cpu.clone(), igpu], vec![cpu, small], vec![]] {
        let chosen = plan(&machine);
        assert!(!chosen.rewrite);
        assert!(chosen.reason.starts_with("No graphics card"));
    }
    // Devices travel as JSON from the probe process.
    let json = serde_json::to_string(&[device(DeviceClass::Gpu, 8188, "RTX")]).unwrap();
    assert_eq!(
        serde_json::from_str::<Vec<Device>>(&json).unwrap()[0].class,
        DeviceClass::Gpu
    );
    let codes: Vec<DeviceClass> = (0..5).map(DeviceClass::from_code).collect();
    assert_eq!(
        codes,
        [
            DeviceClass::Cpu,
            DeviceClass::Gpu,
            DeviceClass::IntegratedGpu,
            DeviceClass::Other,
            DeviceClass::Other
        ]
    );
}

#[test]
fn the_first_start_chooses_cleanup_and_later_starts_keep_it() {
    let store = crate::store::Store::memory();
    let chosen = first_run(&store, &[]).unwrap().unwrap();
    assert!(!chosen.rewrite && !store.settings().rewrite.enabled);
    // The user changes their mind; a later start must not undo that.
    let mut changed = store.settings();
    changed.rewrite.enabled = true;
    store.save_settings(&changed).unwrap();
    assert_eq!(
        first_run(&store, &[device(DeviceClass::Gpu, 8000, "RTX")]).unwrap(),
        None
    );
    assert!(store.settings().rewrite.enabled);
}

fn tiny(server: &Server, sha256: &str) -> Model {
    Model {
        id: "tiny".into(),
        name: "Tiny".into(),
        file: "tiny.gguf".into(),
        url: server.url("/tiny.gguf"),
        sha256: sha256.into(),
        bytes: 5,
        notes: String::new(),
        wants_gpu: false,
        streaming: false,
    }
}

#[test]
fn downloads_verify_the_checksum() {
    let dir = temp_dir("catalog").join("models");
    let server = Server::start(vec![Reply::json("hello"), Reply::json("hellp")]);
    let good = tiny(
        &server,
        "2cf24dba5fb0a30e26e83b2ac5b9e29e1b161e5c1fa7425e73043362938b9824",
    );
    assert!(!installed(&dir, &good));
    let mut seen = (0, 0);
    let dest = download(&dir, &good, &mut |done, total| {
        seen = (done, total);
        true
    })
    .unwrap();
    assert_eq!(std::fs::read_to_string(&dest).unwrap(), "hello");
    assert_eq!(seen, (5, 5));
    assert!(installed(&dir, &good));
    // Already there: no request is made.
    download(&dir, &good, &mut |_, _| true).unwrap();
    assert_eq!(server.requests().len(), 1);

    std::fs::remove_file(&dest).unwrap();
    assert_eq!(
        download(&dir, &good, &mut |_, _| true).unwrap_err(),
        "Tiny arrived damaged. Download it again."
    );
    assert!(!dest.exists());
    assert!(sha256(&dest).unwrap_err().starts_with("Could not read"));
    let blocked = dest.parent().unwrap().join("blocked");
    std::fs::write(&blocked, "file").unwrap();
    assert!(download(&blocked.join("sub"), &good, &mut |_, _| true)
        .unwrap_err()
        .starts_with("Could not create"));
}
