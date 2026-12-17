# Lunar GCS — Linux Paketleme / Linux Packaging

## Türkçe

### Sistem bağımlılıkları (Debian / Ubuntu)

Derleme için gereken paketler:

```sh
sudo apt-get update
sudo apt-get install -y --no-install-recommends \
  libgtk-3-dev libxkbcommon-dev libwayland-dev libx11-dev libxcursor-dev \
  libxrandr-dev libxi-dev libgl1-mesa-dev libasound2-dev \
  libssl-dev libudev-dev libspeechd-dev libclang-dev clang pkg-config build-essential
```

### AppImage oluşturma

1. Sisteminizde `appimagetool` kurulu olmalı veya `APPIMAGETOOL=/yol/appimagetool` ayarlanmalıdır (betik otomatik indirme yapmaz).
2. Depo kök dizininden çalıştırın:
   ```sh
   sh scripts/linux/build-appimage.sh
   ```
3. Çıktı: `dist/LunarGCS-<sürüm>-x86_64.AppImage`.

### `.deb` paketi oluşturma

1. `cargo-deb` aracını kurun:
   ```sh
   cargo install cargo-deb --locked
   ```
2. Depo kök dizininden çalıştırın:
   ```sh
   sh scripts/linux/build-deb.sh
   ```
3. Çıktı: `dist/lunar-gcs_<sürüm>_*.deb`. Paket masaüstü kısayolunu, simgeyi ve udev kurallarını (`99-lunar-gcs.rules`) otomatik yükler.

### Arch Linux paketi

Hazır paket: Releases sayfasındaki `lunar-gcs-<sürüm>-1-x86_64.pkg.tar.zst`.

```sh
sudo pacman -U lunar-gcs-*.pkg.tar.zst
sudo usermod -aG uucp $USER   # Arch'ta seri portlar uucp grubunda; sonra oturumu kapatıp açın
```

Kaynaktan derlemek için `scripts/linux/arch/` klasöründe `makepkg -si` çalıştırın (etiketli sürümü GitHub'dan indirir). Paketteki udev kuralı Arch için `uucp` grubunu kullanır.

### Seri port erişimi (`dialout` grubu)

USB üzerinden uçuş kontrolcüsüne (CubePilot, Pixhawk, ArduPilot, Holybro) bağlanabilmek için kullanıcınızın `dialout` grubunda olması gerekir:

```sh
sudo usermod -aG dialout $USER
```

`.deb` paketi kurulumunda veya `scripts/linux/99-lunar-gcs.rules` dosyasını `/etc/udev/rules.d/` altına elle kopyaladıktan sonra udev kurallarını yenileyin ve oturumu kapatıp tekrar açın:

```sh
sudo udevadm control --reload-rules && sudo udevadm trigger
```

---

## English

### System dependencies (Debian / Ubuntu)

Build dependencies:

```sh
sudo apt-get update
sudo apt-get install -y --no-install-recommends \
  libgtk-3-dev libxkbcommon-dev libwayland-dev libx11-dev libxcursor-dev \
  libxrandr-dev libxi-dev libgl1-mesa-dev libasound2-dev \
  libssl-dev libudev-dev libspeechd-dev libclang-dev clang pkg-config build-essential
```

### Building an AppImage

1. Ensure `appimagetool` is on `PATH` or set `APPIMAGETOOL=/path/to/appimagetool` (the script never downloads it).
2. Run from the repository root:
   ```sh
   sh scripts/linux/build-appimage.sh
   ```
3. Output: `dist/LunarGCS-<version>-x86_64.AppImage`.

### Building a `.deb` package

1. Install `cargo-deb`:
   ```sh
   cargo install cargo-deb --locked
   ```
2. Run from the repository root:
   ```sh
   sh scripts/linux/build-deb.sh
   ```
3. Output: `dist/lunar-gcs_<version>_*.deb`. The package installs the desktop entry, application icon, and udev rules (`99-lunar-gcs.rules`).

### Arch Linux package

Prebuilt: `lunar-gcs-<version>-1-x86_64.pkg.tar.zst` on the Releases page.

```sh
sudo pacman -U lunar-gcs-*.pkg.tar.zst
sudo usermod -aG uucp $USER   # serial ports belong to uucp on Arch; log out and back in
```

To build from source, run `makepkg -si` in `scripts/linux/arch/` (downloads the tagged release from GitHub). The packaged udev rule uses the `uucp` group on Arch.

### Serial port permissions (`dialout` group)

To access USB flight controllers (CubePilot, Pixhawk, ArduPilot, Holybro) without root privileges, add your user to the `dialout` group:

```sh
sudo usermod -aG dialout $USER
```

After installing the `.deb` package (or manually copying `scripts/linux/99-lunar-gcs.rules` to `/etc/udev/rules.d/`), reload udev rules and log out and back in:

```sh
sudo udevadm control --reload-rules && sudo udevadm trigger
```
