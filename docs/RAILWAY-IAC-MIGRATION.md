# Migrasi Railway Config-as-Code ke Infrastructure as Code

**Status per 5 Desember 2026:** Railway telah mendeprekasi Config-as-Code (`railway.json` / `railway.toml`). Service yang sudah memakai konfigurasi lama tetap didukung sampai **31 Desember 2026**; mulai **1 Januari 2027**, Railway berhenti membacanya. Service baru tidak dapat memakai format legacy. Sistem penggantinya adalah project-level Infrastructure as Code melalui `.railway/railway.ts`.

Dokumentasi resmi: [Infrastructure as Code](https://docs.railway.com/infrastructure-as-code), [Config-as-Code migration](https://docs.railway.com/config-as-code), dan [CLI](https://docs.railway.com/guides/cli).

> **Penting untuk repo ini:** jangan membuat satu konfigurasi generik lalu langsung menerapkannya. Repo ini dipakai oleh tiga Railway service berbeda—Dashboard, Variables, dan Ubuntu—dengan Dockerfile, Watch Paths, domain, volume, dan Variables yang tidak sama. Konfigurasi project yang benar harus ditarik dari project Railway aktual yang ingin dimigrasikan.

## 1. Yang harus dipertahankan

| Service | Build/Dockerfile | Variables utama | Penyimpanan dan jaringan |
| --- | --- | --- | --- |
| Dashboard | Root `Dockerfile` | `DEPLOY_MODE=dashboard`, `USERNAME`, `PASSWORD`, `SECRET` | Volume sendiri di `/opt/data`; domain hanya setelah autentikasi publik/OIDC/access gateway benar |
| Variables | Root `Dockerfile` | `DEPLOY_MODE=variables`, minimal satu provider key, token bot bila dipakai | Volume sendiri di `/opt/data`; domain publik biasanya tidak diperlukan |
| Ubuntu Terminal | `ubuntu/Dockerfile`; Root Directory kosong | `TERMINAL_USER`, `TERMINAL_PASSWORD`, `HERMES_AUTOSTART` | Volume sendiri di `/opt/data`; volume berbeda di `/data` bila file terminal perlu persisten; domain target port 8080 |

Jangan berbagi volume antarservice. Jangan menjalankan token Telegram/Discord yang sama pada lebih dari satu Gateway. Secrets tetap berada di Railway Variables—jangan menyalinnya ke file IaC, Git, issue, atau screenshot.

## 2. Backup dan identifikasi project

1. Pastikan project dan environment Railway yang dipilih benar.
2. Identifikasi ketiga service: Dashboard, Variables, dan Ubuntu. Catat service ID serta nama environment.
3. Periksa Dockerfile Path, Root Directory, Watch Paths, restart policy, port/domain, volume mount, healthcheck, dan nama Variables pada tiap service. Catat nama variabel saja; jangan menyalin nilainya.
4. Backup file konfigurasi lokal serta data penting pada volume. Volume Railway bukan pengganti backup.
5. Pasang atau perbarui Railway CLI dan login.

Jangan menerapkan perubahan sebelum semua service dan volume yang aktif sudah diidentifikasi.

## 3. Tarik konfigurasi project yang sebenarnya

Dari direktori repository, tautkan CLI ke project dan environment yang benar:

```bash
railway login
railway link
railway config pull --force
```

Periksa file yang dihasilkan, termasuk `.railway/railway.ts`. Gunakan konfigurasi yang ditarik sebagai dasar migrasi; jangan membuat service ID, domain, volume, atau setting rahasia berdasarkan perkiraan.

**Berhenti bila hasil pull tidak mewakili ketiga service yang ingin dikelola.** Pastikan project/environment yang dipilih benar. Jangan menerapkan IaC yang hanya memuat satu service jika dua service lain masih harus dipertahankan.

## 4. Tinjau konfigurasi IaC

1. Buka `.railway/railway.ts` dan seluruh file pendukung yang dihasilkan oleh perintah pull.
2. Pastikan definisi project dan seluruh service yang dituju tetap ada.
3. Pertahankan Dockerfile root untuk Dashboard/Variables dan `ubuntu/Dockerfile` untuk Ubuntu. Root Directory harus tetap kosong karena Docker build context memakai root repository.
4. Pertahankan volume terpisah pada `/opt/data` untuk setiap service. Untuk Ubuntu, pertahankan volume kedua yang terpisah pada `/data` bila memang sudah dipakai.
5. Pertahankan port/domain, restart policy, Watch Paths, dan nama konfigurasi non-rahasia. Jangan masukkan nilai API key, token, password, atau secret ke file IaC.
6. Jalankan plan:

```bash
railway config plan
```

Periksa semua operasi sebelum apply. **Jangan lanjut** jika plan menampilkan penghapusan service, perubahan service ID, volume dilepas/dipindah, Dockerfile berubah, domain atau port berubah, atau setting environment berpindah tanpa disengaja.

Railway tidak mengizinkan satu service dikelola bersamaan oleh Config-as-Code dan Infrastructure as Code. Migrasikan konfigurasi service mengikuti alur resmi Railway dan pastikan plan menunjukkan state yang dimaksud sebelum menerapkan perubahan.

## 5. Terapkan dan verifikasi

Setelah plan sesuai dengan konfigurasi yang ingin dipertahankan:

```bash
railway config apply
```

Setelah apply, periksa kembali di Railway Dashboard:

- ketiga service masih ada dan menunjuk ke service ID/environment yang benar;
- Dockerfile Path dan Root Directory sesuai;
- setiap service memiliki volume sendiri pada mount path yang benar;
- Variables dan secrets masih terpasang pada service/environment yang tepat;
- domain, target port, Watch Paths, dan restart policy tetap sesuai;
- Deploy Logs tidak menunjukkan perubahan konfigurasi atau startup yang tidak diharapkan.

Lakukan tes per service: Dashboard harus bisa login dan dibatasi aksesnya, Variables harus menjalankan Gateway yang dipilih, dan Ubuntu harus membuka terminal serta hanya menyalakan Gateway otomatis bila `HERMES_AUTOSTART=true`.

## 6. Hapus konfigurasi legacy setelah seluruh migrasi selesai

Jangan menghapus `railway.json` hanya karena satu service sudah berhasil dimigrasikan. Repo ini dipakai oleh beberapa service; pastikan tidak ada service yang masih bergantung pada Config-as-Code sebelum menghapus file tersebut dari branch yang dipakai untuk deploy.

Setelah seluruh service sudah dikelola IaC dan verifikasi selesai:

1. Simpan dan commit `.railway/railway.ts` beserta file IaC pendukung yang memang diperlukan.
2. Hapus `railway.json` hanya setelah tidak ada lagi service yang membacanya.
3. Hapus pola `/railway.json` dari Watch Paths tiap service.
4. Untuk perubahan selanjutnya, jalankan `railway config plan` sebelum `railway config apply`.
5. Simpan backup konfigurasi dan data volume.

## 7. Jika belum siap migrasi

Sampai migrasi selesai, pertahankan `railway.json` untuk service lama yang masih menggunakannya. Untuk service baru, atur build/deploy melalui Railway Dashboard atau gunakan project-level IaC. Selesaikan migrasi sebelum **1 Januari 2027**, ketika Railway berhenti membaca format Config-as-Code lama.
