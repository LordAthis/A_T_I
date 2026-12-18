# All Tests Informatical Pieces (`a_t_i`)

**Jelenlegi verzió:** `v0.5.0`

Átfogó, többplatformos hardverdiagnosztikai és tesztelő csomag számítógépes alkatrészek állapotfelméréséhez. A projekt célja, hogy külső segédprogramok (pl. Total Commander, Nero Speed Test, Rufus) nélkül, egyetlen natív alkalmazásban (`a_t_i` / `a_t_i.exe`) egyesítse a legfontosabb hardverteszteket – grafikus felületen (GUI) és parancssorból (`--cli`) egyaránt.

---

## Gyors indítás és futtatás

### Windows
1. Töltsd le az `a_t_i-v0.5.0-windows-x64.zip` csomagot a GitHub **Actions -> Artifacts** fülről.
2. Csomagold ki, majd kattints jobb gombbal az **`a_t_i.exe`** fájlra -> **Futtatás rendszergazdaként** (a nyers meghajtó-eléréshez szükséges).

### Linux (Debian / Ubuntu / Linux Mint)
1. Töltsd le és csomagold ki az `a_t_i-v0.5.0-linux-debian-ubuntu-mint-x64.zip` fájlt.
2. Nyiss egy terminált a kicsomagolt mappában, adj futtatási jogot, és indítsd el (figyelj a `./` perjelre!):
   ```bash
   chmod +x a_t_i
   sudo -E ./a_t_i
   ```
3. Grafikus felület nélküli (Live / szerver) környezetben használd a konzolos módot:
   ```bash
   sudo ./a_t_i --cli
   ```

### macOS (Intel és Apple Silicon)
1. Töltsd le az architektúrádnak megfelelő csomagot (`macos-intel-x86_64` vagy `macos-apple-silicon-arm64`).
2. Terminálban engedélyezd a futtatást:
   ```bash
   chmod +x a_t_i
   xattr -d com.apple.quarantine ./a_t_i
   sudo ./a_t_i
   ```

### Parancssori kapcsolók (Súgó)
* `a_t_i -?` / `a_t_i -H` / `a_t_i -Help` / `a_t_i --help` – Részletes parancssori súgó megjelenítése.
* `a_t_i --cli` – Indítás interaktív konzolos (szöveges) módban, grafikus ablak nélkül.

---

## Verziótörténet (Changelog)

* **`v0.5.0` (Jelenlegi kiadás):**
  * Egységes **`a_t_i`** projekt- és bináris elnevezés minden platformon.
  * **Konzolos mód (`--cli`) és Súgó (`-?`, `-H`, `-Help`)** minimális Live rendszerekhez.
  * **Tesztriport exportálás** választható **`MD`**, **`JSON`** és **`TXT`** formátumban.
  * **Bővítőkártyák és alaplapi portok diagnosztikája** (`LPT`, `COM`, `SATA/SAS/M.2`, `Optikai hálózati kártya`) automatikus hardverdetektálással (a nem létező portok gombjai inaktívak).
  * Javított GitHub Actions fordítás (`macos-26-intel` runner, `actions/checkout@v6`, `actions/upload-artifact@v6`).
* **`v0.4.0`:** Natív grafikus felület (`eframe` / `egui`) alapértelmezett **Dark Skin** témával, élő sebességgrafikonnal, többmagos CPU/FPU és bitmintás RAM stabilitási teszttel, valamint macOS Intel/ARM fordítással.
* **`v0.3.0`:** Kétoldali LAN sebességmérő (UDP auto-discovery + oda-vissza mérés), port/tűzfal ellenőrző (`SSH`, `HTTP`, `HTTPS`, `SMB`, `RDP`), USB port sebességmérő és bootolható Pendrive készítő (automatikus **Memtest86+** letöltéssel és GRUB menüvel).
* **`v0.2.0`:** Optikai meghajtó Firmware/Cache diagnosztika, HDD/SSD/Flash nyers szektor- és cache-flush írási sebességmérés, valamint alaplap/BIOS/szenzor lekérdezés.
* **`v0.1.0`:** Optikai meghajtó alapmodul (túlírt CD/DVD/BD teszt-image + MD5 generátor, beépített lemezíró, sebességgörbe, MD5 integritás-ellenőrzés és `0–19.` szektoros Boot-szekció elemző).

---

## Tervezett fejlesztések (Roadmap)

1. **Boot Menü bővítése:** További Live rendszerek (Linux, Windows PE, DOS) közvetlen integrálása a bootolható pendrive menüjébe.
2. **Alaplap / POST / Feszültség szenzorok mélyebb kiolvasása:** Részletesebb szenzor-támogatás Linux (`lm-sensors`) és Windows alatt.
3. **Automatizált GitHub frissítéskezelő (`git/`):** A tesztkörnyezet önálló frissítése új kiadás megjelenésekor.

---

## Mappastruktúra

```text
A_T_I/
├── README.md                          <-- Fő dokumentáció
├── .gitignore
├── .github/workflows/build.yml        <-- Automata többplatformos fordítás (Win/Linux/macOS)
├── drive/                             <-- Háttértár tesztek (koncepció: list.md)
│   └── optical/                       <-- Optikai teszt-image-ek (CdRomTeszt.zip, DVDRomTeszt.zip), leírás, képek
├── boot/README.md                     <-- Boot menü terve
├── Live/list.md                       <-- Live rendszerek listája (terv)
├── motherboard/list.md                <-- Alaplap és port tesztek terve
├── priority_test/list.md              <-- RAM / CPU / GPU tesztek terve
├── Cards/list.md                      <-- Bővítőkártyák terve
├── git/README.md                      <-- GitHub frissítéskezelő terve
└── tests/drives/optical/              <-- A teljes Rust program (GUI + CLI)
    ├── Cargo.toml                     <-- Csomagnév: a_t_i
    ├── Cargo.lock
    └── src/main.rs
```

## Fejlesztés

```bash
cd tests/drives/optical
cargo test            # egységtesztek
cargo build --release # a_t_i / a_t_i.exe
```

Linuxon a GUI-hoz (Debian/Ubuntu): `sudo apt install libxcb-render0-dev libxcb-shape0-dev libxcb-xfixes0-dev libxkbcommon-dev libssl-dev`.

## Ismert korlátok

* A Linux binárist Ubuntu 22.04 alapon fordítja a CI (glibc 2.35), hogy régebbi Mint/Ubuntu rendszeren is fusson. Ha `GLIBC_x.y not found` hibát kapsz, a csomag túl új rendszeren készült: fordítsd le helyben (`cargo build --release`) vagy töltsd le az újabb artifactot.
* A **Boot Pendrive** készítő a Memtest86+ UEFI változatát `EFI/BOOT/BOOTX64.EFI` néven másolja a (FAT32) eszközre, így UEFI alatt közvetlenül bootol. Legacy BIOS-hoz a GRUB-ot külön kell telepíteni (`grub-install`), a `grub.cfg` elkészül hozzá. A letöltés a `MEMTEST_VERSION` konstans szerinti verziót tölti le a memtest.org-ról.
* A **lemezíró** Windows alatt az `isoburn.exe`-t, Linuxon a `xorriso`-t, macOS-en a `hdiutil`-t hívja; a túlírt (overburn) image-ekhez az íróeszköznek támogatnia kell a túlírást. Valódi meghajtón nem lett tesztelve.
* A kártya-/portfülön a gombok valódi állapot-lekérdezéseket futtatnak (pl. `lsblk`/`smartctl`, `Get-PhysicalDisk`, `/sys/class/net`), nem mélyebb hardveres terhelésteszteket.
