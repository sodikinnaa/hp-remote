<p align="center">
  <img src="assets/hp-remote.svg" width="96" alt="HP Remote icon">
</p>

<h1 align="center">HP Remote</h1>

<p align="center">
  Buka & kontrol layar HP Android dari jauh lewat <b>Tailscale</b>, tanpa kabel.<br>
  GUI kecil untuk <a href="https://github.com/Genymobile/scrcpy">scrcpy</a> + adb, ditulis pakai Rust.
</p>

<p align="center">
  <a href="https://github.com/sodikinnaa/hp-remote/releases/latest"><img alt="Release" src="https://img.shields.io/github/v/release/sodikinnaa/hp-remote"></a>
  <a href="https://github.com/sodikinnaa/hp-remote/actions/workflows/ci.yml"><img alt="CI" src="https://github.com/sodikinnaa/hp-remote/actions/workflows/ci.yml/badge.svg"></a>
  <img alt="Platform" src="https://img.shields.io/badge/platform-Linux%20%7C%20Windows-blue">
  <a href="LICENSE"><img alt="License" src="https://img.shields.io/badge/license-MIT-green"></a>
</p>

---

## Kenapa?

scrcpy bisa nampilin layar Android lewat jaringan, tapi ADB-nya harus bisa diakses dulu. Kalau HP ada di jaringan lain (pakai data seluler, beda WiFi, beda kota), **Tailscale** bikin PC dan HP seolah-olah satu jaringan lokal, jadi ADB bisa nyambung dari mana saja.

HP Remote ngerapihin semua langkahnya jadi satu jendela:

- **Pilih HP dari dropdown**: daftar perangkat diambil otomatis dari Tailscale (`tailscale status`), lengkap dengan status online. Nggak perlu ngetik IP.
- **Sambung & buka layar**: cek HP terjangkau lewat Tailscale, `adb connect`, lalu jalankan scrcpy.
- **Buka port via USB**: kalau port ADB di HP tertutup (habis restart / USB debugging baru dinyalakan), tinggal colok kabel sebentar. App otomatis jalankan `adb tcpip`, nyambung lewat Tailscale, dan kasih tahu kapan kabel boleh dicabut.
- **Auto-reconnect** kalau koneksi putus di tengah jalan.
- **Preset kualitas**: Ringan (data seluler), Sedang, Tajam (WiFi).
- **Log** output adb & scrcpy langsung di aplikasi.
- Jalan di **Linux** dan **Windows**.

## Download

Ambil file terbaru di halaman **[Releases](https://github.com/sodikinnaa/hp-remote/releases/latest)**:

| File | Untuk |
|---|---|
| `hp-remote_<versi>_amd64.deb` | Ubuntu / Debian / Linux Mint (x86_64) |
| `hp-remote-linux-x86_64.tar.gz` | Linux lain (binary saja) |
| `hp-remote-windows-x64.zip` | Windows 10/11, **sudah termasuk scrcpy + adb** |
| `hp-remote-windows-x64.exe` | Windows, exe saja (scrcpy & adb harus sudah ada di PATH) |
| `SHA256SUMS.txt` | Checksum untuk verifikasi |

### Linux (.deb)

```bash
sudo apt install ./hp-remote_*_amd64.deb
```

`adb` dan `scrcpy` ikut terpasang sebagai rekomendasi. Versi scrcpy di repo Ubuntu kadang sudah tua; kalau bermasalah, pasang versi terbaru dari [rilis scrcpy](https://github.com/Genymobile/scrcpy/releases). Setelah itu buka **HP Remote** dari menu aplikasi, atau jalankan `hp-remote` di terminal.

### Windows

1. Extract `hp-remote-windows-x64.zip`.
2. Jalankan `hp-remote.exe` (scrcpy & adb sudah ada di folder yang sama).
3. Pasang [Tailscale untuk Windows](https://tailscale.com/download/windows) kalau belum.

## Persiapan HP (sekali saja)

1. Pasang aplikasi **Tailscale** di HP, login ke akun yang sama dengan PC. Catat IP-nya (`100.x.y.z`).
2. Aktifkan **Developer options** (ketuk *Build number* 7x), lalu nyalakan **USB debugging**.
3. Matikan *battery optimization* untuk Tailscale biar nggak dimatikan sistem.

## Cara pakai

1. Buka HP Remote, pilih HP di dropdown **Perangkat** (HP Android yang online dipilih otomatis; klik **Scan** untuk memindai ulang, centang **Semua OS** untuk menampilkan perangkat non-Android). Kalau Tailscale CLI tidak tersedia, isi **IP Tailscale HP** manual. Cek **Port ADB** (default `5555`) dan pilih **Kualitas**.
2. Klik **Sambung & buka layar**.
3. Kalau muncul *"Port ADB di HP tertutup"*:
   - klik **Buka port via USB**,
   - colok HP ke PC, mode USB pilih **File transfer**, ketuk **Allow** di popup,
   - tunggu sampai muncul *"Kabel USB boleh dicabut"*.
4. Selesai pakai: tutup jendela scrcpy atau klik **Hentikan**. **Putuskan ADB** untuk melepas koneksi sepenuhnya.

Pengaturan disimpan di:

- Linux: `~/.config/hp-remote.conf`
- Windows: `%APPDATA%\hp-remote\hp-remote.conf`

## Batasan & tips

- **Android 10 ke bawah**: port ADB over network (`adb tcpip`) **reset setiap HP restart**. Pakai tombol *Buka port via USB* sekali setelah restart. Android 11+ juga bisa memakai *Wireless debugging* bawaan.
- **Lag?** HP yang pakai data seluler upload-nya terbatas. Pakai preset **Ringan**, atau sambungkan HP ke WiFi. Cek `tailscale status`: koneksi `direct` jauh lebih cepat daripada lewat relay `DERP`.
- **Audio** hanya didukung scrcpy di Android 11+.
- **Keamanan**: port ADB terbuka di semua jaringan yang dipakai HP, bukan cuma Tailscale. PC baru tetap harus di-*Allow* di HP, jadi **jangan sembarang ketuk Allow**. Beberapa aplikasi m-banking menolak jalan saat USB debugging aktif; matikan dulu kalau perlu.
- iPhone **tidak didukung** (iOS tidak punya ADB / scrcpy).

## Build dari source

Butuh Rust stable ([rustup.rs](https://rustup.rs)).

```bash
# Linux: dependency GUI
sudo apt install libxkbcommon-dev libgl1-mesa-dev libwayland-dev libx11-dev

git clone https://github.com/sodikinnaa/hp-remote
cd hp-remote
cargo build --release
./target/release/hp-remote
```

Bikin paket `.deb` sendiri:

```bash
cargo install cargo-deb
cargo deb
```

Hasil build Rust lumayan besar (±750 MB di `target/`). Kalau disk sistem sempit, arahkan ke drive lain dengan `CARGO_TARGET_DIR=/path/lain cargo build --release`.

## Rilis (maintainer)

CI/CD di `.github/workflows/`:

- `ci.yml`: build + clippy di Linux & Windows setiap push / PR ke `main`.
- `release.yml`: dijalankan saat push tag `v*`. Membuat `.deb`, tarball Linux, zip Windows (dibundel dengan scrcpy), checksum, lalu publish ke GitHub Releases.

```bash
# naikkan versi di Cargo.toml dulu, lalu:
git tag v0.2.0
git push origin v0.2.0
```

## Kredit

- [scrcpy](https://github.com/Genymobile/scrcpy) oleh Genymobile (Apache-2.0), dibundel di paket Windows.
- [egui / eframe](https://github.com/emilk/egui) untuk GUI.
- [Tailscale](https://tailscale.com) untuk jaringannya.

## Lisensi

[MIT](LICENSE)
