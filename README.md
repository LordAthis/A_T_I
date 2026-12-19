# All Tests Informatical Pieces (`a_t_i`)

**Jelenlegi verzió:** `v0.11.0`

Átfogó, többplatformos hardverdiagnosztikai és tesztelő csomag számítógépes alkatrészek állapotfelméréséhez. A projekt célja, hogy külső segédprogramok (pl. Total Commander, Nero Speed Test, Rufus) nélkül, egyetlen natív alkalmazásban (`a_t_i` / `a_t_i.exe`) egyesítse a legfontosabb hardverteszteket – grafikus felületen (GUI) és parancssorból (`--cli`) egyaránt.

---

## Gyors indítás és futtatás

### Windows
1. Töltsd le az `a_t_i-v0.11.0-windows10-11-x64` csomagot a GitHub **Actions -> Artifacts** fülről.
   * **Windows 7 / 8 / 8.1:** a normál build Windows 10+ igényű (régin `ProcessPrng ... bcryptprimitives.dll` hibát ad). Ide a `a_t_i-v0.11.0-windows7-x64` (vagy `-x86`) artifactot használd. Ez kísérleti build; a grafikus módhoz OpenGL 2.0+ képes videódriver kell, egyébként `a_t_i --cli`.
2. Csomagold ki, majd kattints jobb gombbal az **`a_t_i.exe`** fájlra -> **Futtatás rendszergazdaként** (a nyers meghajtó-eléréshez szükséges).

### Linux (Debian / Ubuntu / Linux Mint)
1. Töltsd le és csomagold ki az `a_t_i-v0.11.0-linux-debian-ubuntu-mint-x64` fájlt.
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
* `a_t_i --cli summary` / `sensors` / `smart` – Gépadatok, szenzorok és akkumulátor, S.M.A.R.T./NVMe állapot.
* `a_t_i --cli` – Indítás interaktív konzolos (szöveges) módban, grafikus ablak nélkül.

---

## Verziótörténet (Changelog)

* **`v0.11.0` (Jelenlegi kiadás):**
  * **`settings.inf`**: a beállítások (kinézet/skin, napló-nézet) két helyre mentődnek: a rendszer ideiglenes mappájába (`<TMP>/a_t_i/settings.inf`, ez az alapértelmezett forrás) és a program mellé. Induláskor a TMP példány töltődik be, és átmásolódik a program mellé; ha a TMP példány hiányzik (pl. újraindítás után), a program melletti állítja vissza.
  * **Windows összeomlás-védelem:** a grafikus felület külön folyamatban indul; ha a videódriver miatt összeomlik (pl. régi gépen OpenGL hiány), a program érthető üzenetet ad, naplóz (`a_t_i_error.log`), és szöveges módban kiírja a gép adatait.
  * A Windows 10/11 build külön neve: `windows10-11-x64`.
* **`v0.10.0`:**
  * **Új felület:** erősebb körvonalú dobozok, átméretezhető oldalsáv és napló-panel (a napló alapból nagyobb, a státusz/folyamatjelző feljebb került).
  * **Napló szűrő:** „Összes napló” pipa; kikapcsolva csak az aktuális fül utolsó tesztjének naplója látszik. Mellette gomb a látható napló külön fájlként (TXT / JSON / MD) megnyitásához.
  * **Három téma:** Sötét 🌙, Világos ☀ és Egyedi 🌿 (sötét alap, zöld árnyalatok).
  * **„Ez a gép” panel:** operációs rendszer, CPU (mag/szál/GHz), RAM, háttértárak (HDD/SSD), videókártya, hálózat.
  * **Szenzorréteg:** hőmérséklet, ventilátor, feszültség, teljesítmény (Linux sysfs/hwmon, Windows ACPI best effort), laptop-akkumulátor kopás.
  * **S.M.A.R.T. / NVMe** állapotértékelés (OK / Figyelmeztetés / Kritikus), `smartctl` szükséges (Windowson a beépített tárolási számlálók).
  * **Riport-fejléc:** a mentett riport elején rendszerleltár.
  * `a_t_i_error.log`: indítási hibák és összeomlások fájlba is kerülnek.
  * Kísérleti Windows 7/8 build a CI-ban.
* **`v0.9.0`:** Mapparendezés (`_old/`), modulokra bontás, `base` alapréteg, egységtesztek.
* **`v0.5.0`:**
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
├── README.md, terv.md, .gitignore
├── .github/workflows/build.yml        <-- Automata többplatformos fordítás
├── _old/optical_2009/                 <-- 2009-es optikai anyagok (leírás, teszt-image-ek, képek)
└── tests/drives/optical/              <-- A Rust program (GUI + CLI)
    └── src/ (main, app, cli, optical, storage, cpu_ram, sysinfo, cards, lan, boot, base/)
```

A részletes terv és a kiadási ütemezés a [`terv.md`](terv.md) fájlban van.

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
