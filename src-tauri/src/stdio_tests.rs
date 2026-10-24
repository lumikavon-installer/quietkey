//! Opt-in React -> JSON stdio -> the SAME AppService::dispatch -> encrypted disk.
//!
//! This module exists only under cfg(test). It introduces no production command,
//! feature, capability, dependency, or path-taking endpoint. Only native dialogs
//! and clipboard are replaced. Every ordinary request goes directly to the
//! production AppService dispatcher, including its errors and emitted events.
//! This exercises neither Tauri IPC serialization nor native GUI/OS behavior.
//!
//! Launch the compiled headless test binary with:
//! --ignored --exact stdio_tests::real_rust_stdio_driver --nocapture --test-threads=1
//! stdin: {"id":1,"command":"create_vault","request":{...}} plus newline.
//! stdout: QUIETKEY_JSON:{"id":1,"ok":true,"value":...,"events":[...]}
//! or {"id":1,"ok":false,"error":{"code":...,"message":...},"events":[...]}.
//! A {"ready":true,"protocol":1} message precedes requests. Ignore unprefixed
//! libtest harness output. Deliver events before resolving/rejecting the request.
//! Only fictional data belongs here. EOF drops all state and the owned TempDir.

use crate::{
    clipboard::ClipboardBackend,
    service::{AppService, DialogBackend},
};
use quietkey_core::{
    error::{Result, VaultError},
    import::ImportFormat,
};
use serde::{de::DeserializeOwned, Deserialize};
use serde_json::{json, Value};
use std::{
    fs,
    io::{self, BufRead, Write},
    path::{Path, PathBuf},
    sync::{Arc, Mutex},
};
use zeroize::{Zeroize, ZeroizeOnDrop, Zeroizing};

const PREFIX: &str = "QUIETKEY_JSON:";
const MAX_REQUEST_BYTES: usize = 256 * 1024;
const CSV: &str = "Title,Username,Password,URL,Notes,Group,ExpiresAt\nFictional Mail,sample@example.invalid,fictional-sample-mail-7!Q,https://mail.example.invalid,Public fictional test only,Personal,\nFictional Forum,reader@example.invalid,fictional-sample-mail-7!Q,https://forum.example.invalid,Public fictional test only,Learning,\n\"Fictional, quoted title\",visitor@example.invalid,fictional-short-only,https://example.invalid,Public fictional test only,Work,\n";
const EMPTY_XML: &str = r#"<?xml version="1.0" encoding="utf-8"?>
<KeePassFile><Root><Group><Name>Fictional archive</Name>
<Group><Name>Empty shelf</Name></Group></Group></Root></KeePassFile>"#;
const NESTED_XML: &str = r#"<?xml version="1.0" encoding="utf-8"?>
<KeePassFile><Root><Group><Name>Fictional Root</Name>
<Group><Name>Nested Local</Name><Entry>
<String><Key>Title</Key><Value>Fictional XML account</Value></String>
<String><Key>UserName</Key><Value>sample@example.invalid</Value></String>
<String><Key>Password</Key><Value>fictional-xml-only-6!</Value></String>
<String><Key>URL</Key><Value>https://example.invalid</Value></String>
</Entry></Group><Group><Name>Empty shelf</Name></Group>
</Group></Root></KeePassFile>"#;

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Envelope {
    id: u64,
    command: String,
    #[serde(default)]
    request: Value,
}

#[derive(Clone, Copy, Deserialize)]
#[serde(rename_all = "snake_case")]
enum FixtureId {
    SampleCsv,
    NestedXml,
    EmptyGroupsXml,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct SelectFixture {
    fixture: FixtureId,
}
#[derive(Deserialize, Zeroize, ZeroizeOnDrop)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct VerifyPersisted {
    master_password: String,
}
fn failure(message: &str) -> VaultError {
    VaultError::new("TEST_DRIVER", message)
}
fn parse<T: DeserializeOwned>(input: Value) -> Result<T> {
    // serde's detailed errors may include input values, so never forward them.
    serde_json::from_value(input).map_err(|_| failure("Invalid test request shape."))
}

#[derive(Default)]
struct MemoryClipboard(Zeroizing<String>);
impl ClipboardBackend for MemoryClipboard {
    fn write(&mut self, text: &str) -> Result<()> {
        self.0 = Zeroizing::new(text.to_owned());
        Ok(())
    }
    fn read(&mut self) -> Result<String> {
        Ok(self.0.to_string())
    }
    fn clear(&mut self) -> Result<()> {
        self.0 = Zeroizing::new(String::new());
        Ok(())
    }
}

struct FixedDialogs {
    csv: PathBuf,
    nested_xml: PathBuf,
    empty_xml: PathBuf,
    backup: PathBuf,
    fixture: Mutex<Option<FixtureId>>,
}
impl DialogBackend for FixedDialogs {
    fn import(&self, format: ImportFormat) -> Result<Option<PathBuf>> {
        let selected = *self
            .fixture
            .lock()
            .map_err(|_| failure("Fixture selection unavailable."))?;
        let path = match (format, selected) {
            (ImportFormat::Csv, None | Some(FixtureId::SampleCsv)) => &self.csv,
            (ImportFormat::Xml, None | Some(FixtureId::NestedXml)) => &self.nested_xml,
            (ImportFormat::Xml, Some(FixtureId::EmptyGroupsXml)) => &self.empty_xml,
            _ => return Err(failure("No matching fictional fixture is selected.")),
        };
        Ok(Some(path.clone()))
    }
    fn backup(&self) -> Result<Option<PathBuf>> {
        Ok(Some(self.backup.clone()))
    }
    fn restore(&self) -> Result<Option<PathBuf>> {
        Ok(Some(self.backup.clone()))
    }
}

struct Driver {
    // Drop the service (and its filesystem lock) before removing its directory.
    service: AppService,
    dialogs: Arc<FixedDialogs>,
    events: Arc<Mutex<Vec<Value>>>,
    root: tempfile::TempDir,
}
impl Driver {
    fn new() -> Result<Self> {
        let root = tempfile::Builder::new()
            .prefix("quietkey-recovered-rtl-")
            .tempdir()
            .map_err(|_| failure("Cannot create isolated test directory."))?;
        let dialogs = Arc::new(FixedDialogs {
            csv: root.path().join("fictional-sample.csv"),
            nested_xml: root.path().join("fictional-nested.xml"),
            empty_xml: root.path().join("fictional-empty-groups.xml"),
            backup: root.path().join("fictional-backup.qkv"),
            fixture: Mutex::new(None),
        });
        for (path, text) in [
            (&dialogs.csv, CSV),
            (&dialogs.nested_xml, NESTED_XML),
            (&dialogs.empty_xml, EMPTY_XML),
        ] {
            fs::write(path, text).map_err(|_| failure("Cannot write isolated fixture."))?;
        }
        let events = Arc::new(Mutex::new(Vec::new()));
        let output = events.clone();
        let service = AppService::new(
            root.path().join("vault"),
            Box::<MemoryClipboard>::default(),
            dialogs.clone(),
            Arc::new(move |name, payload| {
                output
                    .lock()
                    .unwrap()
                    .push(json!({"name":name,"payload":payload}));
            }),
        )?;
        Ok(Self {
            service,
            dialogs,
            events,
            root,
        })
    }
    fn dispatch(&self, command: &str, input: Value) -> Result<Value> {
        match command {
            // These two operations exist ONLY in this cfg(test) harness, and
            // accept an enum/password rather than caller-specified host paths.
            "test_select_fixture" => {
                let request: SelectFixture = parse(input)?;
                *self
                    .dialogs
                    .fixture
                    .lock()
                    .map_err(|_| failure("Fixture selection unavailable."))? =
                    Some(request.fixture);
                Ok(Value::Null)
            }
            "test_verify_persisted" => {
                let request: VerifyPersisted = parse(input)?;
                let mut report = self.persisted_report(
                    &self.root.path().join("vault/vault.qkv"),
                    &request.master_password,
                )?;
                report["backup"] = if self.dialogs.backup.exists() {
                    self.persisted_report(&self.dialogs.backup, &request.master_password)?
                } else {
                    Value::Null
                };
                Ok(report)
            }
            // No mirrored switch/engine logic: exactly the route Tauri calls.
            _ => self.service.dispatch(command, input),
        }
    }
    fn take_events(&self) -> Vec<Value> {
        std::mem::take(&mut *self.events.lock().unwrap())
    }
    fn persisted_report(&self, source: &Path, password: &str) -> Result<Value> {
        let bytes = quietkey_core::persistence::read_encrypted_file(source)?;
        quietkey_core::crypto::parse_header(&bytes)?;
        // Open an exact copy of the actual saved ciphertext in a fresh service.
        // Never inspect the live in-memory snapshot or bypass its file lock.
        let copy = tempfile::Builder::new()
            .prefix("quietkey-recovered-reopen-")
            .tempdir()
            .map_err(|_| failure("Cannot create isolated reopen directory."))?;
        fs::write(copy.path().join("vault.qkv"), &bytes)
            .map_err(|_| failure("Cannot prepare encrypted reopen copy."))?;
        let reopened = AppService::new(
            copy.path(),
            Box::<MemoryClipboard>::default(),
            self.dialogs.clone(),
            Arc::new(|_, _| {}),
        )?;
        let snapshot = reopened.dispatch("unlock_vault", json!({"masterPassword":password}))?;
        let entries = snapshot["entries"]
            .as_array()
            .ok_or_else(|| failure("Invalid snapshot shape."))?
            .len();
        let groups = snapshot["groups"]
            .as_array()
            .ok_or_else(|| failure("Invalid snapshot shape."))?
            .len();
        let contains_master_password = !password.is_empty()
            && bytes
                .windows(password.len())
                .any(|w| w == password.as_bytes());
        Ok(
            json!({"snapshot":snapshot,"entryCount":entries,"groupCount":groups,
            "byteLength":bytes.len(),"validEncryptedEnvelope":true,"containsMasterPassword":contains_master_password}),
        )
    }
}

fn output(writer: &mut impl Write, reply: &Value) -> io::Result<()> {
    let encoded = Zeroizing::new(serde_json::to_string(reply).map_err(io::Error::other)?);
    writeln!(writer, "{PREFIX}{}", encoded.as_str())?;
    writer.flush()
}
fn run() -> io::Result<()> {
    let driver =
        Driver::new().map_err(|_| io::Error::other("Isolated driver initialization failed."))?;
    let mut input = io::stdin().lock();
    let mut writer = io::stdout().lock();
    writeln!(writer)?; // Separate our ready marker from libtest's same-line label.
    output(&mut writer, &json!({"ready":true,"protocol":1}))?;
    loop {
        let mut line = Zeroizing::new(Vec::new());
        let count = std::io::Read::take(&mut input, (MAX_REQUEST_BYTES + 1) as u64)
            .read_until(b'\n', &mut line)?;
        if count == 0 {
            return Ok(());
        }
        if count > MAX_REQUEST_BYTES {
            return Err(io::Error::other("Test request too large."));
        }
        let request: Envelope = serde_json::from_slice(&line)
            .map_err(|_| io::Error::other("Invalid test protocol envelope."))?;
        let result = driver.dispatch(&request.command, request.request);
        let events = driver.take_events();
        let reply = match result {
            Ok(value) => json!({"id":request.id,"ok":true,"value":value,"events":events}),
            Err(error) => json!({"id":request.id,"ok":false,"error":error,"events":events}),
        };
        output(&mut writer, &reply)?;
    }
}

#[test]
#[ignore = "Opt-in real-AppService React test transport; reads JSON stdin until EOF"]
fn real_rust_stdio_driver() {
    if run().is_err() {
        // Fixed metadata only. Never log payloads, secrets, paths, or serde errors.
        panic!("Isolated fictional stdio test driver failed.");
    }
}

#[test]
fn fixture_selector_cannot_open_host_paths_and_directory_is_removed() {
    let root;
    {
        let driver = Driver::new().unwrap();
        root = driver.root.path().to_owned();
        assert_eq!(
            driver
                .dispatch("test_select_fixture", json!({"fixture":"/not-accessed"}))
                .unwrap_err()
                .code,
            "TEST_DRIVER"
        );
        assert_eq!(
            driver
                .dispatch(
                    "test_select_fixture",
                    json!({"fixture":"sample_csv","path":"/not-accessed"})
                )
                .unwrap_err()
                .code,
            "TEST_DRIVER"
        );
        assert_eq!(
            driver
                .dispatch("read_file", json!({"path":"/not-accessed"}))
                .unwrap_err()
                .code,
            "UNKNOWN_COMMAND"
        );
        assert!(!root.join("vault/vault.qkv").exists());
    }
    assert!(!root.exists());
}
