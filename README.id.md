# Dynamic Island untuk Windows

[English](README.md) · **Bahasa Indonesia**

Dynamic Island gratis dan open source untuk Windows. Notifikasi Windows tampil di island kecil di atas layar, menggantikan banner bawaan di pojok. Satu file exe portabel sekitar 400 KB, tanpa instalasi, dibuat dengan Rust.

**[Download untuk Windows](https://github.com/muhakbarcom/dynamic-island/releases/latest/download/dynamic-island.exe)** · [Halaman web](https://muhakbarcom.github.io/dynamic-island/id/)

Dites di Windows 10 64-bit berbahasa Inggris. Belum dites di Windows 11. Teks di aplikasinya berbahasa Inggris.

![Notifikasi Windows di dynamic island di atas layar](docs/id/notif.png)

## Fitur

- **Notifikasi Windows di island**, lengkap dengan ikon aplikasinya. Klik untuk membuka aplikasinya, sorot untuk membaca lebih lengkap.
- **Kontrol media**: lihat lagu atau video yang lagi diputar, lalu jeda, putar, atau lewati.
- **Jam, tanggal, dan baterai** saat tepi atas layar disorot.
- **Mengikuti Focus Assist**: island ikut diam saat Windows senyap.
- **Setelan Windows tetap utuh**: banner bawaan hanya digeser keluar layar, dan balik lagi begitu island ditutup.
- **Privat**: isi notifikasi hanya ditampilkan, tidak disimpan atau dikirim ke mana pun.

## Pasang

1. Unduh `dynamic-island.exe` dari [halaman webnya](https://muhakbarcom.github.io/dynamic-island/id/) atau dari Releases, lalu taruh di folder tersendiri. Pilihan disimpan di folder `data` di sebelah file itu.
2. Jalankan. File ini belum ditandatangani, jadi Windows bisa menampilkan peringatan SmartScreen. Pilih **More info**, lalu **Run anyway**.

## Cara pakai

- Tempelkan kursor ke tepi paling atas layar utama, di bagian tengah: island muncul dengan jam, tanggal, baterai (kalau PC-nya punya), dan lagu atau video yang lagi diputar atau dijeda.
- Tombol di baris lagu: putar/jeda dan berikutnya. Tombol redup berarti pemutarnya tidak mendukung.
- Klik notif: buka aplikasinya, atau pindah ke jendelanya kalau sudah terbuka. Notifnya juga hilang dari pusat notifikasi. Yang dibuka aplikasinya, bukan chat atau halaman tertentu.
- Sorot notif: teks lengkap tampil dan notif tidak hilang selama disorot. Tanpa disorot, notif hilang setelah 5 detik.
- Klik kanan island, atau klik ikon tray: menu, termasuk tutup aplikasi.
- **Start with Windows** (nyala bareng Windows) di menu itu: mati sejak awal, nyalakan kalau perlu. Kalau exe dipindah, nyalakan lagi dari tempat barunya.

## Banner Windows

Tidak ada setelan Windows yang diubah. Banner balik sendiri begitu island ditutup, atau di notif berikutnya kalau island crash. Matikan lewat klik kanan > **Hide the Windows banner** (sembunyikan banner Windows); pilihannya disimpan di folder `data` di sebelah exe.

- Tombol di banner (Balas, Angkat) ikut tersembunyi, karena island belum punya tombol itu.
- Baru mengenali Windows berbahasa Inggris. Di bahasa lain banner tetap tampil.
- Kalau izin membaca notif dimatikan, banner tampil lagi.

## Focus Assist

Selama Focus Assist nyala, island tidak menampilkan notif. Notif yang tetap diloloskan Windows, seperti alarm atau aplikasi prioritas, muncul sebagai banner biasa. Yang terlewat ada di pusat notifikasi dan tidak ditampilkan ulang. Panel jam dan lagu tetap bisa dibuka.

Windows tidak punya cara resmi untuk menanyakan status ini, jadi island membacanya dari status internal Windows. Kalau tidak terbaca, notif tampil seperti biasa.

## Izin

Windows harus mengizinkan aplikasi membaca notif: Settings > Privacy > Notifications. Kalau ditolak, island memberi tahu dan menu klik kanan punya pilihan **Notification access** (izin notifikasi). Isi notif hanya ditampilkan, tidak disimpan atau dikirim ke mana pun.

## Build

Butuh [Rust](https://rustup.rs) dengan toolchain MSVC.

```
cargo test
cargo test -- --ignored   # baca notif di PC ini, hanya menampilkan jumlahnya
cargo build --release
```

Hasilnya `target/release/dynamic-island.exe`.

## Rilis

Naikkan `version` di `Cargo.toml`, jalankan `cargo build` supaya `Cargo.lock` ikut, commit, lalu push tag dengan versi yang sama, misalnya `v0.1.0`. GitHub Actions menjalankan test, membuat exe, dan menerbitkannya.

## Isi kode

- `docs/`: halaman web, tampil lewat GitHub Pages.
- `src/island.rs`: apa yang tampil dan kapan (sorot, antrean, waktu), plus pegas animasi. Bisa dites tanpa Windows.
- `src/view.rs`: tampilan dan ukuran.
- `src/canvas.rs`: gambar Direct2D ke jendela transparan.
- `src/listener.rs`: membaca notif Windows begitu database notifnya berubah, plus ikon aplikasinya.
- `src/open.rs`: membuka aplikasi asal notif.
- `src/song.rs`: apa yang lagi diputar dan tombolnya, lewat info media Windows.
- `src/battery.rs`: status baterai.
- `src/quiet.rs`: membaca status Focus Assist.
- `src/startup.rs`: nyala bareng Windows.
- `src/banner.rs`: menggeser banner Windows keluar layar.
- `src/main.rs`: jendela, mouse, tray. Semua notif masuk lewat `App::notify`.

## Lisensi

[MIT](LICENSE)
