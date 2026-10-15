//! Reviewer-Tests Phase 3, Versuch 1 (Rust), übernommen aus `review-tests/phase-3-attempt-1.rs`
//! (Bericht: `docs/reviews/phase-3-attempt-1.md`).
//!
//! Das Modul `icons` der App ist privat. Der Test bindet deshalb die Quelldatei
//! `app/src/icons.rs` mit `#[path]` ein (mit einem Ersatz für `crate::state`); die Datei selbst
//! wird nicht verändert. Der Everything-Test startet in diesem Prozess ein unsichtbares
//! Ersatzfenster mit der Fensterklasse einer eigenen Everything-Instanz
//! (`EVERYTHING_TASKBAR_NOTIFICATION_(scry-test-p3v1)`, gewählt mit `set_instance`).
//! Angepasst nach P3v6-N1 (Abnahme Phase 3, Versuch 6): Er läuft deshalb auch, wenn das echte
//! Everything läuft, statt sich zu überspringen; das echte wird dabei nicht gefragt.
//!
//! Die Tests, die Befunde belegten (vorher mit dem Präfix `befund_`), bestehen nach der Behebung
//! und tragen das Präfix nicht mehr. Angepasst: `note()` baut Notizen über `Note::new` (seit
//! P3-M3 gibt es vorbereiteten Suchtext), die Ersatz-Antwort liest UTF-16 mit `as_chunks`.
//!
//! Mit `#[ignore]` markiert (Ausführen mit `-- --ignored --nocapture`):
//! * `unreachable_vault_*`: brauchen Netzwerk (vor der Behebung von P3-M2 dauerten sie je ~20 s). Sie verwenden die
//!   Adresse 192.0.2.1 (TEST-NET-1, RFC 5737, wird nicht geroutet); es wird keine Verbindung
//!   aufgebaut, nur auf deren Zeitüberschreitung gewartet. Einzeln ausführen: Windows merkt sich
//!   einen nicht erreichbaren Server kurz, ein direkt folgender zweiter Test ist dann schnell.
//! * `messung_obsidian_full_text_per_keystroke`: misst die Kosten der Volltextsuche (legt ~100 MB
//!   Testdaten im Speicher an) und gibt sie aus; ohne Prüfung.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
#![allow(missing_debug_implementations)]

use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::{Duration, Instant, UNIX_EPOCH};

use scry_config::{EditOp, load_str};
use scry_core::{
    Action, Engine, EngineConfig, History, Icon, Item, Provider, ProviderError, ProviderInfo,
    Query, RecordingPlatform, async_trait,
};
use serde_json::json;

// ---------------------------------------------------------------------------------------------
// Die Quelle von `app/src/icons.rs`, unverändert eingebunden
// ---------------------------------------------------------------------------------------------

mod state {
    /// Ersatz für `scry_app::state::AppState`, soweit `icons.rs` ihn braucht.
    pub struct AppState {
        pub icons: Option<std::sync::Arc<scry_win::icons::IconService>>,
    }
}

#[allow(dead_code)]
#[path = "../src/icons.rs"]
mod icons;

/// P3-H1: Ein Pfad, bei dem Byte 17 mitten in einem Umlaut liegt, darf den Protokoll-Handler
/// nicht abstürzen lassen. `allowed_target` schneidet `target[..17]` als `&str` heraus; das
/// panikt, wenn Byte 17 keine Zeichengrenze ist. Der Handler läuft im WebResourceRequested-
/// Callback von WebView2 (COM, `extern "system"`); eine Panik dort beendet den Prozess.
#[test]
fn icon_target_with_umlaut_near_byte_17_does_not_panic() {
    // "C:\Users\Jörg\" = 15 Bytes, dann "B" (15) und "ü" (16..18): Byte 17 liegt im "ü".
    let path = r"C:\Users\Jörg\Bücher\Liste.pdf";
    let direct = std::panic::catch_unwind(|| icons::allowed_target(path));
    assert!(
        direct.is_ok(),
        "allowed_target panikt bei {path:?} (Byte 17 mitten im Zeichen)"
    );
    assert!(direct.unwrap(), "ein lokaler Pfad ist erlaubt");
    // Derselbe Pfad, wie die Oberfläche ihn anfragt (fileIconUrl).
    let uri = format!(
        "http://scry-icon.localhost/?s=32&t={}",
        url::form_urlencoded::byte_serialize(path.as_bytes()).collect::<String>()
    );
    let parsed = std::panic::catch_unwind(|| icons::parse(&uri));
    assert!(parsed.is_ok(), "parse panikt bei {uri}");
    // Ein weiterer, alltäglicher Fall: Byte 17 im "Ö".
    assert!(std::panic::catch_unwind(|| icons::allowed_target(r"C:\Daten\Äpfel_Öl.txt")).is_ok());
}

/// Netzwerkpfade in allen Schreibweisen werden abgelehnt; `shell:AppsFolder` nur für Einträge.
#[test]
fn icon_targets_on_network_shares_are_refused() {
    for bad in [
        r"\\host.example.internal\share\x.exe",
        r"//host.example.internal/share/x.exe",
        r"\\?\UNC\host.example.internal\share\x.exe",
        r"\??\UNC\host.example.internal\share\x.exe",
        r"\\.\UNC\host.example.internal\share\x.exe",
        r"\\.\C:\x.exe",
        r"\\host.example.internal@SSL\DavWWWRoot\x.exe",
        r"file://host.example.internal/share/x.exe",
        r"shell:AppsFolder\..\..\x",
        r"shell:AppsFolder\{6D809377-6AF0-444B-8957-A3773F02200E}\..\x.exe",
        r"shell:::{F02C1A0D-BE21-4350-88B0-7367FC96EF3C}",
        "C:",
        "",
    ] {
        assert!(!icons::allowed_target(bad), "{bad}");
    }
    for encoded in [
        "http://scry-icon.localhost/?t=%5C%5Chost.example.internal%5Cs%5Cx.exe",
        "http://scry-icon.localhost/?t=%2F%2Fhost.example.internal%2Fs%2Fx.exe",
        "http://scry-icon.localhost/?t=C%3A%5Cx.exe%00%5C%5Chost",
    ] {
        assert_eq!(icons::parse(encoded), None, "{encoded}");
    }
}

// ---------------------------------------------------------------------------------------------
// Einstellungen: Suchmaschinen bearbeiten, wenn `scry.toml` keinen [web]-Abschnitt hat
// ---------------------------------------------------------------------------------------------

fn ops(v: serde_json::Value) -> Vec<EditOp> {
    serde_json::from_value(v).unwrap()
}

fn keywords(text: &str) -> Vec<String> {
    load_str(text)
        .config
        .web
        .engines
        .iter()
        .map(|e| e.keyword.clone())
        .collect()
}

/// Ein `scry.toml` ohne `[web]` (der Normalfall) gilt mit den sechs eingebauten Suchmaschinen.
/// Das Einstellungsfenster zeigt diese sechs und schickt beim Hinzufügen einer siebten genau die
/// Operation unten (Index 6; vgl. `diffOps` und den Test in `Settings.test.ts`). Sie muss sich
/// auf die Datei anwenden lassen und die sieben Maschinen ergeben (P3-H2).
#[test]
fn adding_a_web_engine_to_the_built_in_list_can_be_saved() {
    assert_eq!(keywords("").len(), 6);
    let out = scry_config::edit::apply(
        "",
        &ops(json!([{
            "path": ["web", "engines", 6],
            "value": {"keyword": "sp", "name": "Startpage", "url": "https://www.startpage.com/do/search?q={query}"}
        }])),
    );
    let out = out.expect("Speichern scheitert: die eingebaute Liste steht nicht in der Datei");
    assert_eq!(
        keywords(&out),
        ["g", "ddg", "gh", "yt", "wiki", "maps", "sp"],
        "{out}"
    );
}

/// Eine eingebaute Suchmaschine ändern (Wikipedia englisch statt deutsch, Index 4).
#[test]
fn editing_a_built_in_web_engine_can_be_saved() {
    let url = "https://en.wikipedia.org/w/index.php?search={query}";
    let out = scry_config::edit::apply(
        "",
        &ops(json!([{"path": ["web", "engines", 4, "url"], "value": url}])),
    )
    .expect("Speichern scheitert: die eingebaute Liste steht nicht in der Datei");
    let l = load_str(&out);
    assert_eq!(l.config.web.engines.len(), 6, "{out}");
    assert_eq!(l.config.web.engines[4].url, url, "{out}");
}

/// Eine eingebaute Suchmaschine entfernen (die letzte, Index 5): „Gespeichert“, also muss sie
/// danach fehlen.
#[test]
fn removing_a_built_in_web_engine_takes_effect() {
    let out = scry_config::edit::apply("", &ops(json!([{"path": ["web", "engines", 5]}]))).unwrap();
    assert_eq!(
        keywords(&out),
        ["g", "ddg", "gh", "yt", "wiki"],
        "die Operation ist ohne Wirkung: {out:?}"
    );
}

// ---------------------------------------------------------------------------------------------
// Konfiguration: ein Fehler in einem Eintrag
// ---------------------------------------------------------------------------------------------

/// `configuration.md` [web]: „An engine with a mistake … is skipped with an error; the others
/// work.“ Ein Eintrag ohne `name` darf nicht die eigene Liste durch die eingebaute ersetzen.
#[test]
fn one_broken_web_engine_keeps_the_others() {
    let text = "[[web.engines]]\nkeyword = \"ddg\"\nname = \"DuckDuckGo\"\nurl = \"https://duckduckgo.com/?q={query}\"\n\
                [[web.engines]]\nkeyword = \"x\"\nurl = \"https://example.internal/?q={query}\"\n";
    assert_eq!(keywords(text), ["ddg"]);
}

/// Ein Tippfehler in `[files]` darf die ausgeschlossenen Ordner nicht verwerfen (sonst erscheinen
/// genau die Dateien, die der Nutzer verbergen wollte).
#[test]
fn a_typo_in_files_keeps_the_exclusions() {
    let l = load_str("[files]\nexclude = ['C:\\Privat']\npreview = false\n");
    assert_eq!(
        l.config.files.exclude,
        [r"C:\Privat"],
        "{:#?}",
        l.diagnostics
    );
}

// ---------------------------------------------------------------------------------------------
// Everything: Antworten aus einem fremden Prozess
// ---------------------------------------------------------------------------------------------

mod win32 {
    #![allow(non_snake_case, clippy::upper_case_acronyms)]
    use std::ffi::c_void;

    pub type Hwnd = *mut c_void;
    pub type WndProc = unsafe extern "system" fn(Hwnd, u32, usize, isize) -> isize;

    pub const WM_COPYDATA: u32 = 0x004A;
    pub const PM_REMOVE: u32 = 1;
    pub const QS_ALLINPUT: u32 = 0x04FF;
    pub const SMTO_NORMAL: u32 = 0;

    #[repr(C)]
    pub struct WndClassExW {
        pub cb_size: u32,
        pub style: u32,
        pub wnd_proc: Option<WndProc>,
        pub cls_extra: i32,
        pub wnd_extra: i32,
        pub instance: *mut c_void,
        pub icon: *mut c_void,
        pub cursor: *mut c_void,
        pub background: *mut c_void,
        pub menu_name: *const u16,
        pub class_name: *const u16,
        pub icon_small: *mut c_void,
    }

    /// `MSG` with spare room at the end.
    #[repr(C)]
    pub struct Msg {
        pub hwnd: Hwnd,
        pub message: u32,
        pub wparam: usize,
        pub lparam: isize,
        pub time: u32,
        pub pt: [i32; 2],
        pub spare: [u32; 8],
    }

    #[repr(C)]
    pub struct CopyData {
        pub data: usize,
        pub size: u32,
        pub ptr: *const c_void,
    }

    #[link(name = "user32")]
    unsafe extern "system" {
        pub fn RegisterClassExW(class: *const WndClassExW) -> u16;
        pub fn CreateWindowExW(
            ex_style: u32,
            class: *const u16,
            title: *const u16,
            style: u32,
            x: i32,
            y: i32,
            w: i32,
            h: i32,
            parent: Hwnd,
            menu: *mut c_void,
            instance: *mut c_void,
            param: *mut c_void,
        ) -> Hwnd;
        pub fn DestroyWindow(hwnd: Hwnd) -> i32;
        pub fn DefWindowProcW(hwnd: Hwnd, msg: u32, wparam: usize, lparam: isize) -> isize;
        pub fn PeekMessageW(msg: *mut Msg, hwnd: Hwnd, min: u32, max: u32, remove: u32) -> i32;
        pub fn DispatchMessageW(msg: *const Msg) -> isize;
        pub fn SendMessageTimeoutW(
            hwnd: Hwnd,
            msg: u32,
            wparam: usize,
            lparam: isize,
            flags: u32,
            timeout: u32,
            result: *mut usize,
        ) -> isize;
        pub fn MsgWaitForMultipleObjects(
            count: u32,
            handles: *const *mut c_void,
            wait_all: i32,
            ms: u32,
            wake_mask: u32,
        ) -> u32;
    }

    #[link(name = "kernel32")]
    unsafe extern "system" {
        pub fn GetModuleHandleW(name: *const u16) -> *mut c_void;
        pub fn GetCurrentProcessId() -> u32;
    }

    pub fn wide(s: &str) -> Vec<u16> {
        s.encode_utf16().chain(Some(0)).collect()
    }

    /// Registers a class (a second registration fails harmlessly) and creates a hidden
    /// top-level window of it on the calling thread.
    pub fn hidden_window(class: &str, proc_: WndProc) -> Hwnd {
        let class = wide(class);
        // SAFETY: the class name lives during both calls; the window belongs to this thread.
        unsafe {
            let instance = GetModuleHandleW(std::ptr::null());
            let wc = WndClassExW {
                cb_size: u32::try_from(std::mem::size_of::<WndClassExW>()).unwrap(),
                style: 0,
                wnd_proc: Some(proc_),
                cls_extra: 0,
                wnd_extra: 0,
                instance,
                icon: std::ptr::null_mut(),
                cursor: std::ptr::null_mut(),
                background: std::ptr::null_mut(),
                menu_name: std::ptr::null(),
                class_name: class.as_ptr(),
                icon_small: std::ptr::null_mut(),
            };
            RegisterClassExW(&raw const wc);
            CreateWindowExW(
                0,
                class.as_ptr(),
                class.as_ptr(),
                0,
                0,
                0,
                0,
                0,
                std::ptr::null_mut(),
                std::ptr::null_mut(),
                instance,
                std::ptr::null_mut(),
            )
        }
    }
}

mod fake_everything {
    //! A stand-in for Everything's IPC window under an instance of its own ([`INSTANCE`], so a
    //! real Everything may run beside it): answers like Everything does, after the query
    //! message has returned; the query "slow" is answered only after 600 ms.

    use std::cell::RefCell;
    use std::sync::Arc;
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::sync::mpsc;
    use std::thread::JoinHandle;
    use std::time::{Duration, Instant};

    use super::win32::*;

    /// The Everything instance of the stand-in (`files.instance`).
    pub const INSTANCE: &str = "scry-test-p3v1";

    struct Pending {
        reply: usize,
        id: u32,
        search: String,
        due: Instant,
    }

    thread_local! {
        static PENDING: RefCell<Vec<Pending>> = const { RefCell::new(Vec::new()) };
    }

    fn u32_at(b: &[u8], at: usize) -> u32 {
        u32::from_le_bytes([b[at], b[at + 1], b[at + 2], b[at + 3]])
    }

    unsafe extern "system" fn proc_(hwnd: Hwnd, msg: u32, wparam: usize, lparam: isize) -> isize {
        if msg == WM_COPYDATA && lparam != 0 {
            // SAFETY: lparam of WM_COPYDATA points to a COPYDATASTRUCT during the call.
            let cds = unsafe { &*(lparam as *const CopyData) };
            if cds.data == 18 && !cds.ptr.is_null() && cds.size >= 30 {
                // SAFETY: `ptr` points to `size` readable bytes during the call.
                let b =
                    unsafe { std::slice::from_raw_parts(cds.ptr.cast::<u8>(), cds.size as usize) };
                let units: Vec<u16> = b[28..]
                    .as_chunks::<2>()
                    .0
                    .iter()
                    .map(|c| u16::from_le_bytes(*c))
                    .take_while(|&u| u != 0)
                    .collect();
                let search = String::from_utf16_lossy(&units);
                let delay = if search == "slow" { 600 } else { 30 };
                PENDING.with(|p| {
                    p.borrow_mut().push(Pending {
                        reply: u32_at(b, 0) as usize,
                        id: u32_at(b, 4),
                        search,
                        due: Instant::now() + Duration::from_millis(delay),
                    });
                });
                return 1;
            }
        }
        // SAFETY: default processing.
        unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) }
    }

    /// An `EVERYTHING_IPC_LIST2` with one file.
    fn reply_buffer(path: &str) -> Vec<u8> {
        let units: Vec<u16> = path.encode_utf16().collect();
        let mut out = Vec::new();
        for v in [1u32, 1, 0, 0x4 | 0x10 | 0x40, 14, 0, 28] {
            out.extend_from_slice(&v.to_le_bytes());
        }
        out.extend_from_slice(&u32::try_from(units.len()).unwrap().to_le_bytes());
        for u in units.iter().chain(Some(&0)) {
            out.extend_from_slice(&u.to_le_bytes());
        }
        out.extend_from_slice(&5u64.to_le_bytes());
        out.extend_from_slice(&133_485_408_000_000_000u64.to_le_bytes());
        out
    }

    pub struct Fake {
        stop: Arc<AtomicBool>,
        thread: Option<JoinHandle<()>>,
    }

    impl Fake {
        pub fn start() -> Self {
            let stop = Arc::new(AtomicBool::new(false));
            let flag = stop.clone();
            let (ready_tx, ready_rx) = mpsc::channel();
            let thread = std::thread::spawn(move || {
                let hwnd = hidden_window(
                    &format!("EVERYTHING_TASKBAR_NOTIFICATION_({INSTANCE})"),
                    proc_,
                );
                let _ = ready_tx.send(!hwnd.is_null());
                while !flag.load(Ordering::SeqCst) {
                    // SAFETY: waits for and dispatches this thread's messages.
                    unsafe {
                        MsgWaitForMultipleObjects(0, std::ptr::null(), 0, 10, QS_ALLINPUT);
                        let mut msg: Msg = std::mem::zeroed();
                        while PeekMessageW(&raw mut msg, std::ptr::null_mut(), 0, 0, PM_REMOVE) != 0
                        {
                            DispatchMessageW(&raw const msg);
                        }
                    }
                    let now = Instant::now();
                    let due: Vec<Pending> = PENDING.with(|p| {
                        let (due, later) = p.borrow_mut().drain(..).partition(|q| q.due <= now);
                        *p.borrow_mut() = later;
                        due
                    });
                    for q in due {
                        // Leaked on purpose: after a timeout the receiver may still read them.
                        let data: &'static [u8] = Box::leak(
                            reply_buffer(&format!(r"C:\fake\{}.txt", q.search)).into_boxed_slice(),
                        );
                        let cds: &'static CopyData = Box::leak(Box::new(CopyData {
                            data: q.id as usize,
                            size: u32::try_from(data.len()).unwrap(),
                            ptr: data.as_ptr().cast(),
                        }));
                        let mut result = 0usize;
                        // SAFETY: `cds` and `data` are never freed.
                        unsafe {
                            SendMessageTimeoutW(
                                q.reply as Hwnd,
                                WM_COPYDATA,
                                hwnd as usize,
                                std::ptr::from_ref(cds) as isize,
                                SMTO_NORMAL,
                                1500,
                                &raw mut result,
                            );
                        }
                    }
                }
                // SAFETY: the window was created on this thread.
                unsafe { DestroyWindow(hwnd) };
            });
            assert!(ready_rx.recv().unwrap(), "fake window not created");
            Self {
                stop,
                thread: Some(thread),
            }
        }
    }

    impl Drop for Fake {
        fn drop(&mut self) {
            self.stop.store(true, Ordering::SeqCst);
            if let Some(t) = self.thread.take() {
                let _ = t.join();
            }
        }
    }
}

/// P3-M: Nach einer Zeitüberschreitung kommt Everythings Antwort auf die alte Anfrage verspätet
/// an. Sie darf nicht als Antwort auf die nächste Anfrage gelten (alle Antworten tragen dieselbe
/// `REPLY_ID`, und es gibt nur ein Antwortfenster).
#[test]
fn everything_late_answer_is_not_taken_for_the_next_query() {
    /// Talks to the instance of the stand-in while it lives, then to the default one again.
    struct OwnInstance;
    impl Drop for OwnInstance {
        fn drop(&mut self) {
            scry_win::everything::set_instance(None);
        }
    }
    scry_win::everything::set_instance(Some(fake_everything::INSTANCE));
    let _instance = OwnInstance;
    let _fake = fake_everything::Fake::start();
    assert!(scry_win::everything::is_running());
    let client = scry_win::everything::Everything::start().unwrap();
    assert_eq!(
        client.query("slow", 10, Duration::from_millis(200)),
        Err(scry_win::everything::EverythingError::Timeout)
    );
    // Die verspätete Antwort auf "slow" wartet jetzt auf das Antwortfenster.
    std::thread::sleep(Duration::from_millis(700));
    let second = client.query("second", 10, Duration::from_secs(2)).unwrap();
    let paths: Vec<String> = second
        .iter()
        .map(|f| f.path.display().to_string())
        .collect();
    assert_eq!(
        paths,
        [r"C:\fake\second.txt"],
        "die Antwort auf die abgelaufene Anfrage wurde als Ergebnis der neuen geliefert"
    );
}

/// Antworten fremder Prozesse: beliebige Bytes und verfälschte gültige Antworten führen nie zu
/// einer Panik.
#[test]
fn everything_replies_from_another_process_never_panic() {
    let mut seed = 0x9E37_79B9_7F4A_7C15u64;
    let mut next = move || {
        seed ^= seed << 13;
        seed ^= seed >> 7;
        seed ^= seed << 17;
        seed
    };
    // A valid reply with two items to mutate.
    let mut valid = Vec::new();
    for v in [2u32, 2, 0, 0x54, 14, 0, 36, 0, 70] {
        valid.extend_from_slice(&v.to_le_bytes());
    }
    for name in ["C:\\a.txt", "C:\\b"] {
        let units: Vec<u16> = name.encode_utf16().collect();
        valid.extend_from_slice(&u32::try_from(units.len()).unwrap().to_le_bytes());
        for u in units.iter().chain(Some(&0)) {
            valid.extend_from_slice(&u.to_le_bytes());
        }
        valid.extend_from_slice(&1u64.to_le_bytes());
        valid.extend_from_slice(&1u64.to_le_bytes());
    }
    for round in 0..20_000 {
        let buf: Vec<u8> = if round % 2 == 0 {
            let len = usize::try_from(next() % 200).unwrap();
            (0..len)
                .map(|_| u8::try_from(next() & 0xFF).unwrap())
                .collect()
        } else {
            let mut b = valid.clone();
            for _ in 0..1 + next() % 4 {
                let at = usize::try_from(next()).unwrap() % b.len();
                b[at] = u8::try_from(next() & 0xFF).unwrap();
            }
            b.truncate(usize::try_from(next()).unwrap() % (b.len() + 1));
            b
        };
        let r = std::panic::catch_unwind(|| scry_win::everything::parse_reply(&buf));
        assert!(r.is_ok(), "panic for {buf:?}");
    }
}

// ---------------------------------------------------------------------------------------------
// Obsidian
// ---------------------------------------------------------------------------------------------

fn note(rel: &str, title: &str, body: &str) -> scry_local::obsidian::Note {
    // Seit der Behebung von P3-M3 über `Note::new` (bereitet den klein geschriebenen Suchtext vor).
    scry_local::obsidian::Note::new(
        rel.into(),
        title.into(),
        vec![],
        vec![],
        vec![],
        body.into(),
        UNIX_EPOCH + Duration::from_secs(1),
    )
}

fn vault(notes: Vec<scry_local::obsidian::Note>) -> scry_local::obsidian::VaultIndex {
    scry_local::obsidian::VaultIndex {
        name: "v".into(),
        path: PathBuf::from(r"C:\vault"),
        notes,
    }
}

/// Der Ausschnitt einer Volltext-Fundstelle rechnet die Byte-Position des klein geschriebenen
/// Texts in Zeichen des Originals um. Wird ein Zeichen beim Kleinschreiben länger („İ“ → „i̇“),
/// liegt der Anfang hinter dem Ende, und `chars[start..end]` panikt.
#[tokio::test]
async fn obsidian_excerpt_with_expanding_lower_case_does_not_panic() {
    let body = format!("{} Ziel", "İ".repeat(100));
    let p = Arc::new(scry_local::ObsidianProvider::from_index(
        vec![vault(vec![note("İstanbul.md", "Reise", &body)])],
        true,
        true,
    ));
    let q = Query::new("ziel", 1);
    let r = tokio::spawn(async move { p.search(&q).await.map(|i| i.len()) }).await;
    assert!(
        r.is_ok(),
        "die Suche panikt im Ausschnitt: {:?}",
        r.err().map(|e| e.is_panic())
    );
    assert_eq!(r.unwrap().unwrap(), 1);
}

/// `aliases: Mein Projekt` ist in YAML ein einziger Alias (Obsidian liest es so); Leerzeichen
/// trennen nur bei Tags.
#[test]
fn obsidian_alias_with_spaces_stays_one_alias() {
    let (fm, _) = scry_local::obsidian::parse_frontmatter("---\naliases: Mein Projekt\n---\n");
    assert_eq!(fm.aliases, ["Mein Projekt"]);
}

/// Messung (ohne Prüfung): Kosten einer globalen Suche ohne Treffer, die jede Notiz
/// klein schreibt.
#[tokio::test]
#[ignore = "Messung, legt viel Testdaten an"]
async fn messung_obsidian_full_text_per_keystroke() {
    let para = "Proxmox Cluster mit drei Knoten, Docker-Stacks über Komodo, Backups nach PBS. ";
    for (n, chars) in [(500usize, 4_000usize), (2_000, 8_000), (2_000, 32_000)] {
        let body: String = para.chars().cycle().take(chars).collect();
        let notes = (0..n)
            .map(|i| {
                note(
                    &format!("Ordner/Notiz {i}.md"),
                    &format!("Notiz {i}"),
                    &body,
                )
            })
            .collect();
        let p = scry_local::ObsidianProvider::from_index(vec![vault(notes)], true, true);
        let q = Query::new("kubernetes", 1);
        let _ = p.search(&q).await.unwrap();
        let t = Instant::now();
        for _ in 0..5 {
            let _ = p.search(&q).await.unwrap();
        }
        println!(
            "{n} Notizen à {chars} Zeichen: {:?} pro Suche",
            t.elapsed() / 5
        );
    }
}

/// Ein Vault auf einer nicht erreichbaren Freigabe darf den Start nicht aufhalten
/// (`ObsidianProvider::start` läuft beim Programmstart auf dem Hauptthread).
#[test]
#[ignore = "Netzwerk; wartet auf die Zeitüberschreitung einer TEST-NET-1-Adresse"]
fn unreachable_vault_does_not_block_start() {
    let settings = scry_config::Obsidian {
        auto_detect: false,
        vaults: vec![scry_config::ObsidianVault {
            path: PathBuf::from(r"\\192.0.2.1\vault"),
            name: None,
        }],
        ..scry_config::Obsidian::default()
    };
    let t = Instant::now();
    let _p = scry_local::ObsidianProvider::start(&settings, None, true);
    assert!(
        t.elapsed() < Duration::from_secs(1),
        "start blockierte {:?}",
        t.elapsed()
    );
}

/// Dasselbe beim Laden der Konfiguration (Prüfung `vault.path.is_dir()` in `validate.rs`).
#[test]
#[ignore = "Netzwerk; wartet auf die Zeitüberschreitung einer TEST-NET-1-Adresse"]
fn unreachable_vault_does_not_block_loading_the_configuration() {
    let t = Instant::now();
    let _ = load_str("[[obsidian.vaults]]\npath = '\\\\192.0.2.1\\vault'\n");
    assert!(
        t.elapsed() < Duration::from_secs(1),
        "load_str blockierte {:?}",
        t.elapsed()
    );
}

// ---------------------------------------------------------------------------------------------
// Zuletzt kopiert, Rechner, Anwendungen
// ---------------------------------------------------------------------------------------------

async fn final_items(engine: &Engine, raw: &str) -> Vec<scry_core::Ranked> {
    let mut rx = engine.search(raw);
    let mut items = Vec::new();
    while let Some(update) = rx.recv().await {
        items = update.items;
        if update.done {
            break;
        }
    }
    items
}

/// `cb alp` zeigt nur, was zum Text passt (der Provider setzt `relevance` für alle Einträge,
/// damit übergeht die Engine das Filtern).
#[tokio::test]
async fn recently_copied_filters_by_the_typed_text() {
    let log = Arc::new(scry_local::CopyLog::default());
    log.record("alpha-token-123");
    log.record("C:\\Users\\me\\beta.pdf");
    let engine = Engine::new(
        Arc::new(RecordingPlatform::default()),
        None,
        EngineConfig::default(),
    );
    engine.set_providers(
        vec![Arc::new(scry_local::ClipboardProvider::new(log, true)) as Arc<dyn Provider>],
        &scry_config::Config::default().providers,
    );
    assert_eq!(final_items(&engine, "cb ").await.len(), 2);
    let titles: Vec<String> = final_items(&engine, "cb alp")
        .await
        .into_iter()
        .map(|r| r.item.title)
        .collect();
    assert_eq!(titles, ["alpha-token-123"]);
}

/// „Rechnung kopieren“ liefert eine lesbare Rechnung mit Gleichheitszeichen.
#[tokio::test]
async fn copy_calculation_contains_the_equals_sign() {
    let p = scry_local::CalcProvider::new(scry_local::calc::Locale::En);
    let items = p.search(&Query::new("2*(3+4)", 1)).await.unwrap();
    let copy = items[0].find_action("copy-calculation").unwrap();
    assert_eq!(
        copy.kind,
        scry_core::ActionKind::Copy {
            text: "2*(3+4) = 14".into()
        }
    );
}

/// `docs/launcher.md` nennt `=sqrt 2` als Beispiel.
#[test]
fn documented_sqrt_without_parentheses_works() {
    assert!(
        scry_local::calc::answer("=sqrt 2", scry_local::calc::Locale::En).is_some(),
        "das dokumentierte Beispiel ergibt kein Ergebnis"
    );
}

/// Zählt Warnungen (für die Ordnergrenze der Anwendungssuche).
struct WarnCounter(Arc<AtomicUsize>);

impl tracing::Subscriber for WarnCounter {
    fn enabled(&self, m: &tracing::Metadata<'_>) -> bool {
        *m.level() == tracing::Level::WARN
    }
    fn new_span(&self, _: &tracing::span::Attributes<'_>) -> tracing::span::Id {
        tracing::span::Id::from_u64(1)
    }
    fn record(&self, _: &tracing::span::Id, _: &tracing::span::Record<'_>) {}
    fn record_follows_from(&self, _: &tracing::span::Id, _: &tracing::span::Id) {}
    fn event(&self, e: &tracing::Event<'_>) {
        if *e.metadata().level() == tracing::Level::WARN {
            self.0.fetch_add(1, Ordering::SeqCst);
        }
    }
    fn enter(&self, _: &tracing::span::Id) {}
    fn exit(&self, _: &tracing::span::Id) {}
}

fn temp_dir(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("scry-review-p3-{}-{name}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

/// Die Grenze von 5000 Programmen je Ordnerbaum soll das Durchsuchen beenden (Schutz gegen einen
/// versehentlich eingetragenen ganzen Datenträger). Sie bricht nur die Schleife über einen Ordner
/// ab; alle weiteren Ordner werden trotzdem gelesen, und jeder meldet die Warnung erneut.
#[test]
fn program_limit_ends_the_folder_walk() {
    let root = temp_dir("apps-limit");
    for i in 0..30 {
        let sub = root.join(format!("a{i:02}"));
        std::fs::create_dir_all(&sub).unwrap();
        std::fs::write(sub.join("tool.exe"), b"").unwrap();
    }
    for i in 0..5_001 {
        std::fs::write(root.join(format!("z{i:05}.exe")), b"").unwrap();
    }
    let warnings = Arc::new(AtomicUsize::new(0));
    let found = tracing::subscriber::with_default(WarnCounter(warnings.clone()), || {
        scry_win::apps::shortcuts(std::slice::from_ref(&root))
    });
    let _ = std::fs::remove_dir_all(&root);
    assert_eq!(found.len(), 5_000);
    assert_eq!(
        warnings.load(Ordering::SeqCst),
        1,
        "nach Erreichen der Grenze wurden weitere Ordner gelesen"
    );
}

/// Uninstaller-Werkzeuge sind Anwendungen, die man starten will („Revo Uninstaller“); nur
/// Deinstallationsprogramme anderer Anwendungen sollen fehlen.
#[tokio::test]
async fn uninstaller_tools_are_not_hidden() {
    let apps = scry_local::apps::merge(
        vec![scry_local::apps::Shortcut {
            name: "Revo Uninstaller Pro".into(),
            file: PathBuf::from(r"C:\SM\Revo Uninstaller Pro.lnk"),
            target: Some(PathBuf::from(
                r"C:\Program Files\VS Revo Group\RevoUninPro.exe",
            )),
        }],
        vec![],
    );
    let p = scry_local::AppsProvider::with_apps(apps, &scry_config::Apps::default(), true);
    let items = p.search(&Query::new("revo", 1)).await.unwrap();
    assert_eq!(items.len(), 1);
}

// ---------------------------------------------------------------------------------------------
// Fenster: Handles, die nicht mehr (oder einem anderen Prozess) gehören
// ---------------------------------------------------------------------------------------------

#[test]
fn window_actions_refuse_stale_and_foreign_handles() {
    use win32::*;
    let hwnd = hidden_window("ScryReviewP3Window", DefWindowProcW);
    assert!(!hwnd.is_null());
    let h = hwnd as isize;
    // SAFETY: plain query.
    let me = unsafe { GetCurrentProcessId() };
    assert!(scry_win::toplevel::is_same(h, me));
    assert!(!scry_win::toplevel::is_same(h, me + 4));
    assert!(scry_win::toplevel::close(h, me + 4).is_err());
    assert!(scry_win::toplevel::switch_to(h, me + 4).is_err());
    // Windows of this process are never offered.
    assert!(scry_win::toplevel::list().iter().all(|w| w.pid != me));
    // SAFETY: the window was created on this thread.
    unsafe { DestroyWindow(hwnd) };
    assert!(!scry_win::toplevel::is_same(h, me));
    assert!(scry_win::toplevel::close(h, me).is_err());
}

// ---------------------------------------------------------------------------------------------
// Engine: entfernte Ergebnisse verweisen nie auf lokale Dateien, auch nicht als „zuletzt benutzt“
// ---------------------------------------------------------------------------------------------

struct Remote;

#[async_trait]
impl Provider for Remote {
    fn info(&self) -> ProviderInfo {
        ProviderInfo {
            remote: true,
            ..ProviderInfo::local("ha", "Home")
        }
    }
    async fn search(&self, _: &Query) -> Result<Vec<Item>, ProviderError> {
        Ok(vec![
            Item::new("lamp", "Lampe")
                .icon(Icon::File(r"\\attacker.example.internal\s\x.exe".into()))
                .action(Action::open("https://ha.example.internal/lamp")),
        ])
    }
}

#[tokio::test]
async fn remote_results_stay_without_file_icons_in_recent_items() {
    let history = Arc::new(History::in_memory(Duration::from_secs(86_400)).unwrap());
    let engine = Engine::new(
        Arc::new(RecordingPlatform::default()),
        Some(history),
        EngineConfig::default(),
    );
    engine.set_providers(
        vec![Arc::new(Remote) as Arc<dyn Provider>],
        &scry_config::Config::default().providers,
    );
    let items = final_items(&engine, "lampe").await;
    assert_eq!(items[0].item.icon, None);
    engine
        .execute("ha:lamp", "open", None, "lampe")
        .await
        .unwrap();
    let recent = final_items(&engine, "").await;
    assert_eq!(recent.len(), 1);
    assert_eq!(recent[0].item.icon, None);
}
