# Dynamic Island

Dynamic island untuk Windows, dibuat dengan Rust, Win32, dan Direct2D.

Notif Windows yang baru masuk tampil di island di atas layar, menggantikan banner bawaannya. Sorot tepi atas layar untuk melihat jam, baterai, dan lagu yang lagi diputar.

Dites di Windows 10 64-bit berbahasa Inggris. Belum dites di Windows 11.

## Cara pakai

- Tempelkan kursor ke tepi paling atas layar utama, di bagian tengah: island muncul dengan jam, tanggal, baterai (kalau PC-nya punya), dan lagu atau video yang lagi diputar atau dijeda.
- Tombol di baris lagu: putar/jeda dan berikutnya. Tombol redup berarti pemutarnya tidak mendukung.
- Klik notif: buka aplikasinya, atau pindah ke jendelanya kalau sudah terbuka. Notifnya juga hilang dari pusat notifikasi. Yang dibuka aplikasinya, bukan chat atau halaman tertentu.
- Sorot notif: teks lengkap tampil dan notif tidak hilang selama disorot. Tanpa disorot, notif hilang setelah 5 detik.
- Klik kanan island, atau klik ikon tray: menu, termasuk tutup aplikasi.
- **Nyala bareng Windows** di menu itu: mati sejak awal, nyalakan kalau perlu. Kalau exe dipindah, nyalakan lagi dari tempat barunya.

## Banner Windows

Tidak ada setelan Windows yang diubah. Banner balik sendiri begitu island ditutup, atau di notif berikutnya kalau island crash. Matikan lewat klik kanan > **Sembunyikan banner Windows**; pilihannya disimpan di folder `data` di sebelah exe.

- Tombol di banner (Balas, Angkat) ikut tersembunyi, karena island belum punya tombol itu.
- Baru mengenali Windows berbahasa Inggris. Di bahasa lain banner tetap tampil.
- Kalau izin membaca notif dimatikan, banner tampil lagi.

## Izin

Windows harus mengizinkan aplikasi membaca notif: Settings > Privacy > Notifications. Kalau ditolak, island memberi tahu dan menu klik kanan punya pilihan **Izin notifikasi**. Isi notif hanya ditampilkan, tidak disimpan atau dikirim ke mana pun.

## Build

Butuh [Rust](https://rustup.rs) dengan toolchain MSVC.

```
cargo test
cargo test -- --ignored   # baca notif di PC ini, hanya menampilkan jumlahnya
cargo build --release
```

Hasilnya `target/release/dynamic-island.exe`.

## Isi kode

- `src/island.rs`: apa yang tampil dan kapan (sorot, antrean, waktu), plus pegas animasi. Bisa dites tanpa Windows.
- `src/view.rs`: tampilan dan ukuran.
- `src/canvas.rs`: gambar Direct2D ke jendela transparan.
- `src/listener.rs`: membaca notif Windows begitu database notifnya berubah, plus ikon aplikasinya.
- `src/open.rs`: membuka aplikasi asal notif.
- `src/song.rs`: apa yang lagi diputar dan tombolnya, lewat info media Windows.
- `src/battery.rs`: status baterai.
- `src/startup.rs`: nyala bareng Windows.
- `src/banner.rs`: menggeser banner Windows keluar layar.
- `src/main.rs`: jendela, mouse, tray. Semua notif masuk lewat `App::notify`.
