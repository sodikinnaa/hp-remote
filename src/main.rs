// Di Windows: jangan munculin jendela console hitam di belakang GUI.
#![cfg_attr(windows, windows_subsystem = "windows")]
//! HP Remote — GUI kecil buat buka layar HP Android lewat Tailscale pakai scrcpy.
//! Butuh: adb, scrcpy di PATH (atau satu folder dengan hp-remote). Tailscale opsional.
//! Jalan di Linux & Windows.

use eframe::egui;
use std::io::{BufRead, BufReader};
use std::path::PathBuf;
use std::process::{Child, Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{mpsc, Arc, Mutex};
use std::thread;
use std::time::Duration;

// ---------------------------------------------------------------- config

#[derive(Clone, Copy, PartialEq)]
enum Quality {
    Ringan,
    Sedang,
    Tajam,
}

impl Quality {
    const ALL: [Quality; 3] = [Quality::Ringan, Quality::Sedang, Quality::Tajam];

    fn name(self) -> &'static str {
        match self {
            Quality::Ringan => "Ringan",
            Quality::Sedang => "Sedang",
            Quality::Tajam => "Tajam",
        }
    }

    fn hint(self) -> &'static str {
        match self {
            Quality::Ringan => "800px, 1.5 Mbps, 30 fps (data seluler)",
            Quality::Sedang => "1024px, 4 Mbps, 45 fps",
            Quality::Tajam => "1600px, 8 Mbps (WiFi)",
        }
    }

    fn from_name(s: &str) -> Self {
        match s {
            "Sedang" => Quality::Sedang,
            "Tajam" => Quality::Tajam,
            _ => Quality::Ringan,
        }
    }

    fn args(self) -> &'static [&'static str] {
        match self {
            Quality::Ringan => &["-m", "800", "-b", "1500K", "--max-fps", "30"],
            Quality::Sedang => &["-m", "1024", "-b", "4M", "--max-fps", "45"],
            Quality::Tajam => &["-m", "1600", "-b", "8M"],
        }
    }
}

#[derive(Clone)]
struct Config {
    ip: String,
    port: String,
    quality: Quality,
}

impl Config {
    /// Linux: ~/.config/hp-remote.conf (sama dengan versi bash)
    /// Windows: %APPDATA%\hp-remote\hp-remote.conf
    fn path() -> PathBuf {
        if cfg!(windows) {
            let base = std::env::var("APPDATA").unwrap_or_else(|_| ".".into());
            PathBuf::from(base).join("hp-remote").join("hp-remote.conf")
        } else {
            let home = std::env::var("HOME").unwrap_or_else(|_| ".".into());
            PathBuf::from(home).join(".config").join("hp-remote.conf")
        }
    }

    fn load() -> Self {
        let mut c = Config {
            ip: String::new(),
            port: "5555".into(),
            quality: Quality::Ringan,
        };
        if let Ok(text) = std::fs::read_to_string(Self::path()) {
            for line in text.lines() {
                if let Some((k, v)) = line.split_once('=') {
                    let v = v.trim().trim_matches('"').to_string();
                    match k.trim() {
                        "HP_IP" if !v.is_empty() => c.ip = v,
                        "PORT" if !v.is_empty() => c.port = v,
                        "QUALITY" => c.quality = Quality::from_name(&v),
                        _ => {}
                    }
                }
            }
        }
        c
    }

    fn save(&self) {
        let p = Self::path();
        if let Some(dir) = p.parent() {
            let _ = std::fs::create_dir_all(dir);
        }
        let _ = std::fs::write(
            p,
            format!(
                "HP_IP=\"{}\"\nPORT=\"{}\"\nQUALITY=\"{}\"\n",
                self.ip.trim(),
                self.port.trim(),
                self.quality.name()
            ),
        );
    }

    fn target(&self) -> String {
        format!("{}:{}", self.ip.trim(), self.port.trim())
    }
}

// ---------------------------------------------------------------- helpers

/// Cari program: di folder yang sama dengan hp-remote dulu, lalu PATH,
/// lalu (Windows) lokasi install bawaan Tailscale.
fn program(name: &str) -> PathBuf {
    let exe = if cfg!(windows) {
        format!("{name}.exe")
    } else {
        name.to_string()
    };
    if let Some(dir) = std::env::current_exe()
        .ok()
        .and_then(|p| p.parent().map(|d| d.to_path_buf()))
    {
        let local = dir.join(&exe);
        if local.is_file() {
            return local;
        }
    }
    if cfg!(windows) && name == "tailscale" {
        let p = PathBuf::from(r"C:\Program Files\Tailscale\tailscale.exe");
        if p.is_file() {
            return p;
        }
    }
    PathBuf::from(exe)
}

/// Command tanpa jendela console nyembul di Windows.
fn cmd(name: &str) -> Command {
    #[allow(unused_mut)]
    let mut c = Command::new(program(name));
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        c.creation_flags(CREATE_NO_WINDOW);
    }
    c
}

fn run(name: &str, args: &[&str]) -> (bool, String) {
    run_timeout(name, args, 60)
}

/// Jalankan program, bunuh kalau lewat `secs` detik (pengganti `timeout` Linux).
fn run_timeout(name: &str, args: &[&str], secs: u64) -> (bool, String) {
    let child = cmd(name)
        .args(args)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn();
    let mut child = match child {
        Ok(c) => c,
        Err(e) => return (false, format!("{name}: {e}")),
    };
    // baca output di thread lain biar pipe nggak penuh
    let mut out_pipe = child.stdout.take();
    let mut err_pipe = child.stderr.take();
    let reader = thread::spawn(move || {
        use std::io::Read;
        let mut s = String::new();
        if let Some(p) = out_pipe.as_mut() {
            let _ = p.read_to_string(&mut s);
        }
        if let Some(p) = err_pipe.as_mut() {
            let _ = p.read_to_string(&mut s);
        }
        s
    });
    let deadline = std::time::Instant::now() + Duration::from_secs(secs);
    let status = loop {
        match child.try_wait() {
            Ok(Some(st)) => break Some(st),
            Ok(None) if std::time::Instant::now() >= deadline => {
                let _ = child.kill();
                let _ = child.wait();
                break None;
            }
            Ok(None) => thread::sleep(Duration::from_millis(100)),
            Err(_) => break None,
        }
    };
    let out = reader.join().unwrap_or_default();
    match status {
        Some(st) => (st.success(), out),
        None => (false, format!("{name}: timeout {secs} detik. {out}")),
    }
}

/// HP yang nyambung lewat USB: (serial, state)
fn usb_device() -> Option<(String, String)> {
    let (_, out) = run("adb", &["devices"]);
    out.lines().skip(1).find_map(|l| {
        let mut p = l.split_whitespace();
        let serial = p.next()?;
        let state = p.next()?;
        if serial.contains(':') || serial.starts_with("emulator-") {
            None
        } else {
            Some((serial.to_string(), state.to_string()))
        }
    })
}

// ---------------------------------------------------------------- worker

#[derive(Clone, Copy, PartialEq)]
enum Tone {
    Normal,
    Ok,
    Err,
}

enum Msg {
    Log(String),
    Status(String, Tone),
    Running(bool),
    Done,
    Peers(Result<Vec<Peer>, String>),
}

// ---------------------------------------------------------------- tailscale peers

#[derive(Clone)]
struct Peer {
    name: String,
    os: String,
    ip: String,
    online: bool,
}

impl Peer {
    fn is_android(&self) -> bool {
        self.os.eq_ignore_ascii_case("android")
    }
}

/// Ambil daftar perangkat dari `tailscale status --json`.
/// Urutan: online dulu, Android dulu, lalu nama.
fn scan_tailscale_peers() -> Result<Vec<Peer>, String> {
    let (ok, out) = run_timeout("tailscale", &["status", "--json"], 10);
    if !ok {
        let msg = out.lines().next().unwrap_or("").trim().to_string();
        return Err(if msg.is_empty() {
            "tailscale status gagal".into()
        } else {
            msg
        });
    }
    let json: serde_json::Value =
        serde_json::from_str(&out).map_err(|e| format!("output tailscale tidak terbaca: {e}"))?;
    let Some(peers) = json.get("Peer").and_then(|p| p.as_object()) else {
        return Ok(Vec::new());
    };

    let mut list: Vec<Peer> = peers
        .values()
        .filter_map(|p| {
            let ip = p
                .get("TailscaleIPs")?
                .as_array()?
                .iter()
                .filter_map(|v| v.as_str())
                .find(|s| s.contains('.'))? // IPv4 saja
                .to_string();
            // DNSName "rmx2020-2.tailnet.ts.net." -> "rmx2020-2" (sama dengan `tailscale status`)
            let name = p
                .get("DNSName")
                .and_then(|v| v.as_str())
                .and_then(|d| d.split('.').next())
                .filter(|s| !s.is_empty())
                .or_else(|| p.get("HostName").and_then(|v| v.as_str()))
                .unwrap_or("?")
                .to_string();
            Some(Peer {
                name,
                os: p
                    .get("OS")
                    .and_then(|v| v.as_str())
                    .unwrap_or("")
                    .to_string(),
                ip,
                online: p.get("Online").and_then(|v| v.as_bool()).unwrap_or(false),
            })
        })
        .collect();

    list.sort_by(|a, b| {
        b.online
            .cmp(&a.online)
            .then(b.is_android().cmp(&a.is_android()))
            .then(a.name.to_lowercase().cmp(&b.name.to_lowercase()))
    });
    Ok(list)
}

#[derive(Clone, Copy)]
enum Mode {
    Tailscale,
    Usb,
}

#[derive(Clone)]
struct Worker {
    tx: mpsc::Sender<Msg>,
    ctx: egui::Context,
    stop: Arc<AtomicBool>,
    child: Arc<Mutex<Option<Child>>>,
    cfg: Config,
}

impl Worker {
    fn send(&self, m: Msg) {
        let _ = self.tx.send(m);
        self.ctx.request_repaint();
    }
    fn log(&self, s: impl Into<String>) {
        self.send(Msg::Log(s.into()));
    }
    fn status(&self, s: impl Into<String>, t: Tone) {
        let s = s.into();
        self.log(format!("» {s}"));
        self.send(Msg::Status(s, t));
    }
    fn stopped(&self) -> bool {
        self.stop.load(Ordering::SeqCst)
    }

    fn run_flow(&self, mode: Mode) {
        match mode {
            Mode::Tailscale => self.flow_tailscale(),
            Mode::Usb => self.flow_usb(),
        }
        self.send(Msg::Done);
    }

    /// Cek HP terjangkau lewat Tailscale. Kalau CLI tailscale nggak ada,
    /// lewati cek ini (anggap terjangkau) biar adb yang nentuin.
    fn reachable(&self) -> bool {
        let (ok, out) = run_timeout(
            "tailscale",
            &["ping", "-c", "1", "--timeout", "5s", self.cfg.ip.trim()],
            10,
        );
        if !ok && out.starts_with("tailscale: ") && !out.contains("timeout") {
            self.log("CLI tailscale tidak ditemukan, cek ping dilewati.");
            return true;
        }
        if !ok {
            self.log(out.trim().to_string());
        }
        ok
    }

    fn try_connect(&self, tries: u32) -> bool {
        let t = self.cfg.target();
        for i in 0..tries {
            if self.stopped() {
                return false;
            }
            let (_, out) = run_timeout("adb", &["connect", &t], 10);
            self.log(format!("adb connect: {}", out.trim()));
            if out.contains("connected to") {
                let (_, st) = run("adb", &["-s", &t, "get-state"]);
                if st.trim() == "device" {
                    return true;
                }
                self.log(format!("state: {}", st.trim()));
            }
            run("adb", &["disconnect", &t]);
            if i + 1 < tries {
                thread::sleep(Duration::from_secs(2));
            }
        }
        false
    }

    fn flow_tailscale(&self) {
        self.status("Mengecek HP lewat Tailscale...", Tone::Normal);
        if !self.reachable() {
            self.status(
                format!(
                    "HP ({}) tidak terjangkau. Pastikan Tailscale di HP nyala & ada internet.",
                    self.cfg.ip.trim()
                ),
                Tone::Err,
            );
            return;
        }
        self.status("Menyambung ADB...", Tone::Normal);
        if !self.try_connect(2) {
            self.status(
                "Port ADB di HP tertutup. Nyalakan USB debugging, colok kabel, lalu klik \"Buka port via USB\".",
                Tone::Err,
            );
            return;
        }
        self.scrcpy_loop();
    }

    fn flow_usb(&self) {
        self.status(
            "Menunggu HP dicolok lewat USB (maks 2 menit). Mode USB: File transfer.",
            Tone::Normal,
        );
        let mut serial = None;
        let mut warned = false;
        for _ in 0..120 {
            if self.stopped() {
                self.status("Dibatalkan.", Tone::Normal);
                return;
            }
            match usb_device() {
                Some((s, st)) if st == "device" => {
                    serial = Some(s);
                    break;
                }
                Some((_, st)) if st == "unauthorized" && !warned => {
                    self.status("Ketuk \"Allow\" di popup USB debugging pada HP.", Tone::Normal);
                    warned = true;
                }
                _ => {}
            }
            thread::sleep(Duration::from_secs(1));
        }
        let Some(serial) = serial else {
            self.status(
                "HP tidak terbaca lewat USB. Cek kabel, USB debugging, dan mode File transfer.",
                Tone::Err,
            );
            return;
        };
        self.log(format!("USB: {serial}"));
        self.status("Membuka port ADB di HP...", Tone::Normal);
        let (_, out) = run("adb", &["-s", &serial, "tcpip", self.cfg.port.trim()]);
        self.log(out.trim().to_string());
        thread::sleep(Duration::from_secs(3));
        self.status("Menyambung lewat Tailscale...", Tone::Normal);
        if !self.try_connect(6) {
            self.status(
                "Port terbuka tapi gagal nyambung lewat Tailscale. Cek Tailscale di HP.",
                Tone::Err,
            );
            return;
        }
        self.status("Port terbuka. Kabel USB boleh dicabut.", Tone::Ok);
        thread::sleep(Duration::from_secs(1));
        self.scrcpy_loop();
    }

    fn pipe_lines<R: std::io::Read + Send + 'static>(&self, r: R) {
        let w = self.clone();
        thread::spawn(move || {
            for line in BufReader::new(r).lines().map_while(Result::ok) {
                if !line.trim().is_empty() {
                    w.log(format!("scrcpy: {line}"));
                }
            }
        });
    }

    fn scrcpy_loop(&self) {
        let target = self.cfg.target();
        loop {
            if self.stopped() {
                break;
            }
            let mut args: Vec<String> = vec![
                "-s".into(),
                target.clone(),
                format!("--window-title=HP Remote ({})", self.cfg.ip.trim()),
            ];
            args.extend(self.cfg.quality.args().iter().map(|s| s.to_string()));

            match cmd("scrcpy")
                .args(&args)
                .stdout(Stdio::piped())
                .stderr(Stdio::piped())
                .spawn()
            {
                Ok(mut c) => {
                    if let Some(o) = c.stdout.take() {
                        self.pipe_lines(o);
                    }
                    if let Some(e) = c.stderr.take() {
                        self.pipe_lines(e);
                    }
                    *self.child.lock().unwrap() = Some(c);
                }
                Err(e) => {
                    self.status(format!("Gagal menjalankan scrcpy: {e}"), Tone::Err);
                    break;
                }
            }
            self.send(Msg::Running(true));
            self.status(
                format!("Layar HP terbuka ({}).", self.cfg.quality.name()),
                Tone::Ok,
            );

            // tunggu scrcpy selesai, sambil cek tombol Hentikan
            let code: Option<i32> = loop {
                if self.stopped() {
                    if let Some(c) = self.child.lock().unwrap().as_mut() {
                        let _ = c.kill();
                        let _ = c.wait();
                    }
                    break None;
                }
                let finished = {
                    let mut g = self.child.lock().unwrap();
                    g.as_mut().and_then(|c| c.try_wait().ok().flatten())
                };
                if let Some(st) = finished {
                    break Some(st.code().unwrap_or(-1));
                }
                thread::sleep(Duration::from_millis(300));
            };
            *self.child.lock().unwrap() = None;
            self.send(Msg::Running(false));

            match code {
                None => {
                    self.status("Dihentikan.", Tone::Normal);
                    break;
                }
                Some(0) => {
                    self.status("Jendela scrcpy ditutup.", Tone::Normal);
                    break;
                }
                Some(2) => {
                    self.status("Koneksi putus, menyambung ulang...", Tone::Normal);
                    thread::sleep(Duration::from_secs(3));
                    if !self.try_connect(5) {
                        self.status("Koneksi ke HP hilang dan gagal nyambung lagi.", Tone::Err);
                        break;
                    }
                }
                Some(c) => {
                    self.status(format!("scrcpy berhenti (kode {c})."), Tone::Err);
                    break;
                }
            }
        }
    }
}

// ---------------------------------------------------------------- app

struct App {
    cfg: Config,
    tx: mpsc::Sender<Msg>,
    rx: mpsc::Receiver<Msg>,
    stop: Arc<AtomicBool>,
    child: Arc<Mutex<Option<Child>>>,
    busy: bool,
    running: bool,
    status: String,
    tone: Tone,
    logs: Vec<String>,
    peers: Vec<Peer>,
    peers_err: Option<String>,
    scanning: bool,
    scanned_once: bool,
    show_all_os: bool,
}

impl App {
    fn scan_peers(&mut self, ctx: &egui::Context) {
        if self.scanning {
            return;
        }
        self.scanning = true;
        let tx = self.tx.clone();
        let ctx = ctx.clone();
        thread::spawn(move || {
            let _ = tx.send(Msg::Peers(scan_tailscale_peers()));
            ctx.request_repaint();
        });
    }

    fn peer_ui(&mut self, ui: &mut egui::Ui, ctx: &egui::Context) {
        let current_ip = self.cfg.ip.trim().to_string();
        let selected = self
            .peers
            .iter()
            .find(|p| p.ip == current_ip)
            .map(|p| format!("{} ({})", p.name, if p.online { "online" } else { "offline" }))
            .unwrap_or_else(|| {
                if self.scanning {
                    "Memindai...".into()
                } else {
                    "Pilih perangkat...".into()
                }
            });

        let visible: Vec<Peer> = self
            .peers
            .iter()
            .filter(|p| self.show_all_os || p.is_android())
            .cloned()
            .collect();

        ui.horizontal(|ui| {
            egui::ComboBox::from_id_salt("peer")
                .selected_text(selected)
                .width(230.0)
                .show_ui(ui, |ui| {
                    if visible.is_empty() {
                        ui.weak(if self.show_all_os {
                            "Tidak ada perangkat."
                        } else {
                            "Tidak ada perangkat Android. Centang \"Semua\"."
                        });
                    }
                    for p in &visible {
                        let dot = if p.online {
                            egui::RichText::new("●").color(egui::Color32::from_rgb(60, 170, 90))
                        } else {
                            egui::RichText::new("●").color(egui::Color32::GRAY)
                        };
                        ui.horizontal(|ui| {
                            ui.label(dot);
                            let text = format!("{}  ·  {}  ·  {}", p.name, p.os, p.ip);
                            if ui.selectable_label(p.ip == current_ip, text).clicked() {
                                self.cfg.ip = p.ip.clone();
                            }
                        });
                    }
                });
            let refresh = ui
                .add_enabled(!self.scanning, egui::Button::new("Scan"))
                .on_hover_text("Pindai ulang perangkat di Tailscale");
            if refresh.clicked() {
                self.scan_peers(ctx);
            }
            if self.scanning {
                ui.spinner();
            }
        });
        ui.horizontal(|ui| {
            ui.checkbox(&mut self.show_all_os, "Semua OS");
            if let Some(e) = &self.peers_err {
                ui.colored_label(egui::Color32::from_rgb(220, 80, 70), e)
                    .on_hover_text("Isi IP manual di bawah kalau Tailscale CLI tidak tersedia.");
            } else if !self.peers.is_empty() {
                let online = self
                    .peers
                    .iter()
                    .filter(|p| p.online && (self.show_all_os || p.is_android()))
                    .count();
                ui.weak(format!("{online} online"));
            }
        });
    }

    fn new() -> Self {
        let (tx, rx) = mpsc::channel();
        App {
            cfg: Config::load(),
            tx,
            rx,
            stop: Arc::new(AtomicBool::new(false)),
            child: Arc::new(Mutex::new(None)),
            busy: false,
            running: false,
            status: "Siap.".into(),
            tone: Tone::Normal,
            logs: Vec::new(),
            peers: Vec::new(),
            peers_err: None,
            scanning: false,
            scanned_once: false,
            show_all_os: false,
        }
    }

    fn start(&mut self, ctx: &egui::Context, mode: Mode) {
        if self.busy {
            return;
        }
        if self.cfg.ip.trim().is_empty() || self.cfg.port.trim().is_empty() {
            self.status = "Isi IP Tailscale HP dan port dulu.".into();
            self.tone = Tone::Err;
            return;
        }
        self.cfg.save();
        self.stop.store(false, Ordering::SeqCst);
        self.busy = true;
        let w = Worker {
            tx: self.tx.clone(),
            ctx: ctx.clone(),
            stop: self.stop.clone(),
            child: self.child.clone(),
            cfg: self.cfg.clone(),
        };
        thread::spawn(move || w.run_flow(mode));
    }

    fn kill_child(&self) {
        self.stop.store(true, Ordering::SeqCst);
        if let Some(c) = self.child.lock().unwrap().as_mut() {
            let _ = c.kill();
        }
    }
}

impl Drop for App {
    fn drop(&mut self) {
        self.kill_child();
    }
}

impl eframe::App for App {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        while let Ok(m) = self.rx.try_recv() {
            match m {
                Msg::Log(s) => {
                    self.logs.push(s);
                    if self.logs.len() > 500 {
                        self.logs.drain(..100);
                    }
                }
                Msg::Status(s, t) => {
                    self.status = s;
                    self.tone = t;
                }
                Msg::Running(r) => self.running = r,
                Msg::Done => {
                    self.busy = false;
                    self.running = false;
                }
                Msg::Peers(r) => {
                    self.scanning = false;
                    match r {
                        Ok(list) => {
                            self.logs.push(format!(
                                "Tailscale: {} perangkat ({} online)",
                                list.len(),
                                list.iter().filter(|p| p.online).count()
                            ));
                            // IP kosong? pilih otomatis HP Android pertama yang online
                            if self.cfg.ip.trim().is_empty() {
                                if let Some(p) = list.iter().find(|p| p.online && p.is_android()) {
                                    self.cfg.ip = p.ip.clone();
                                }
                            }
                            self.peers = list;
                            self.peers_err = None;
                        }
                        Err(e) => {
                            self.logs.push(format!("Tailscale scan gagal: {e}"));
                            self.peers_err = Some("Tailscale tidak terbaca".into());
                        }
                    }
                }
            }
        }

        if !self.scanned_once {
            self.scanned_once = true;
            self.scan_peers(ctx);
        }

        egui::CentralPanel::default().show(ctx, |ui| {
            ui.heading("HP Remote");
            ui.label("Layar HP Android lewat Tailscale (scrcpy)");
            ui.separator();

            ui.add_enabled_ui(!self.busy, |ui| {
                egui::Grid::new("cfg")
                    .num_columns(2)
                    .spacing([10.0, 6.0])
                    .show(ui, |ui| {
                        ui.label("Perangkat");
                        ui.vertical(|ui| self.peer_ui(ui, ctx));
                        ui.end_row();

                        ui.label("IP Tailscale HP");
                        ui.add(egui::TextEdit::singleline(&mut self.cfg.ip).hint_text("100.x.y.z"));
                        ui.end_row();

                        ui.label("Port ADB");
                        ui.text_edit_singleline(&mut self.cfg.port);
                        ui.end_row();

                        ui.label("Kualitas");
                        egui::ComboBox::from_id_salt("quality")
                            .selected_text(self.cfg.quality.name())
                            .show_ui(ui, |ui| {
                                for q in Quality::ALL {
                                    ui.selectable_value(&mut self.cfg.quality, q, q.name())
                                        .on_hover_text(q.hint());
                                }
                            });
                        ui.end_row();

                        ui.label("");
                        ui.small(self.cfg.quality.hint());
                        ui.end_row();
                    });
            });

            ui.add_space(8.0);
            ui.horizontal(|ui| {
                if ui
                    .add_enabled(!self.busy, egui::Button::new("Sambung & buka layar"))
                    .clicked()
                {
                    self.start(ctx, Mode::Tailscale);
                }
                if ui
                    .add_enabled(!self.busy, egui::Button::new("Buka port via USB"))
                    .on_hover_text("Pakai ini kalau HP baru restart / USB debugging baru dinyalakan")
                    .clicked()
                {
                    self.start(ctx, Mode::Usb);
                }
            });
            ui.horizontal(|ui| {
                if ui
                    .add_enabled(self.busy, egui::Button::new("Hentikan"))
                    .clicked()
                {
                    self.kill_child();
                }
                if ui
                    .add_enabled(!self.busy, egui::Button::new("Putuskan ADB"))
                    .clicked()
                {
                    let t = self.cfg.target();
                    let (_, out) = run("adb", &["disconnect", &t]);
                    self.logs.push(format!("adb disconnect: {}", out.trim()));
                    self.status = format!("Terputus dari {t}.");
                    self.tone = Tone::Normal;
                }
            });

            ui.add_space(8.0);
            let color = match self.tone {
                Tone::Ok => egui::Color32::from_rgb(60, 170, 90),
                Tone::Err => egui::Color32::from_rgb(220, 80, 70),
                Tone::Normal => ui.visuals().text_color(),
            };
            ui.horizontal_wrapped(|ui| {
                if self.busy && !self.running {
                    ui.spinner();
                }
                ui.colored_label(color, &self.status);
            });

            ui.separator();
            ui.label("Log");
            egui::ScrollArea::vertical()
                .stick_to_bottom(true)
                .auto_shrink([false, false])
                .show(ui, |ui| {
                    for l in &self.logs {
                        ui.monospace(l);
                    }
                });
        });
    }
}

fn main() -> eframe::Result {
    let mut viewport = egui::ViewportBuilder::default()
        .with_inner_size([460.0, 540.0])
        .with_min_inner_size([380.0, 400.0])
        .with_title("HP Remote")
        .with_app_id("hp-remote"); // cocok dengan hp-remote.desktop (Wayland)
    if let Ok(icon) =
        eframe::icon_data::from_png_bytes(include_bytes!("../assets/icons/hp-remote-256.png"))
    {
        viewport = viewport.with_icon(icon);
    }
    let options = eframe::NativeOptions {
        viewport,
        ..Default::default()
    };
    eframe::run_native(
        "HP Remote",
        options,
        Box::new(|_cc| Ok(Box::new(App::new()))),
    )
}
