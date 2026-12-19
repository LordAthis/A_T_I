# A_T_I – Egységes Rendszerterv és Specifikáció

> Állapot: **v0.11.0** kész. A projekt végig a **v0.x** tartományban marad; a v1.0 -ra emelésről a tulajdonos dönt.
> Jelölések: ✅ kész · 🟡 részben kész · ⬜ tervezett

## 1. Projektcél és alapelvek

Az **a_t_i** (All Tests Informatical Pieces) egy többplatformos (Windows, Linux, macOS) natív hardverdiagnosztikai csomag, grafikus (`GUI`) és parancssori (`--cli`) módban is.

* **2009-es örökség (`_old/optical_2009/`):** a régi optikai leírások, teszt-image-ek (`CdRomTeszt.zip`, `DVDRomTeszt.zip`) és képek változatlanul megőrződnek; régi gépeken Total Commanderrel és Nero/PowerISO íróval továbbra is használhatók.
* **Ismétlésmentesség (DRY):** a közös elemek egyszer vannak megírva a `base` rétegben, a tesztmodulok erre épülnek.
* **Biztonság elöl:** alapból semmi sem ír nyers eszközre. Destruktív művelet csak külön megerősítéssel (lásd 4. szakasz).
* **Őszinte eredmények:** egy gomb csak azt jelentheti, hogy „OK”, amit tényleg megmért. Ami nem mérhető az adott rendszeren, arról a program ezt írja ki (nem hallgat, nem hamisít).
* **Nem terjesztünk licencelt rendszereket:** Windows/WinXP/WinPE képeket a program nem csomagol és nem tölt le; a felhasználó saját forrásfájlt ad meg (lásd 3/D).

## 2. Mappaszerkezet

```text
A_T_I/
├── README.md                  # Felhasználói ismertető, telepítés, changelog
├── terv.md                    # Ez a dokumentum
├── .gitignore
├── .github/workflows/build.yml
├── _old/optical_2009/         # 2009-es anyagok (csak megőrzés)
└── tests/drives/optical/      # A teljes Rust alkalmazás (a helye marad)
    ├── Cargo.toml / Cargo.lock
    └── src/
        ├── main.rs            # Belépési pont, parancssori kapcsolók elosztása
        ├── app.rs             # GUI keret, fülek, feladatindító (start_task)
        ├── cli.rs             # --cli mód és súgó
        ├── base/              # KÖZÖS ALAPRÉTEG (✅ v0.9.0)
        │   ├── state.rs       #   SharedState, napló (log_msg), CardAvailability
        │   ├── sys_exec.rs    #   run_cmd / run_ps / log_output, has_word, collect_files, eszközút
        │   ├── report.rs      #   MD / JSON / TXT riportmotor
        │   └── download.rs    #   letöltő + kicsomagoló
        ├── optical.rs         # optikai olvasás/MD5, boot-szekció, firmware/cache, image-gyártás, írás
        ├── storage.rs         # háttértár sebességmérés
        ├── cpu_ram.rs         # RAM bitminta teszt, CPU/FPU terhelés
        ├── sysinfo.rs         # alaplap / BIOS / szenzor lekérdezés
        ├── cards.rs           # kártyák és portok felderítése + állapotlekérdezés
        ├── lan.rs             # LAN sebességmérés, port/tűzfal ellenőrzés
        └── boot.rs            # bootolható eszköz, Memtest86+, GRUB menü
```

> Megjegyzés: a közös réteg modulneve `base` (nem `core`), mert a `core` név a Rust szabványkönyvtár egyik crate-jével ütközne.

## 3. Funkcionális terv

### A. Háttértárak és optikai meghajtók
* ✅ Túlírt CD/DVD/BD image + MD5 generátor, olvasási sebességgörbe, MD5-ellenőrzés, 0–19. szektoros boot-elemző, firmware/cache teszt, lemezíró (Windows `isoburn`, Linux `xorriso`, macOS `hdiutil`).
* ⬜ Írás utáni kötelező bitpontos visszaellenőrzés, újraírható korongok kezelése.
* ⬜ Gyorsított teszt: véletlenszerű olvasás, fej kimozgatása a korong szélére.
* ✅ HDD/SSD/Flash: 128 MB írás/flush/olvasás fájlalapú mérés.
* ✅ **S.M.A.R.T. / NVMe egészség** (v0.10.0): hőmérséklet, üzemóra, hibás szektorok, kopás, OK/Figyelmeztetés/Kritikus értékelés (`smartctl`, Windowson tárolási számlálók).
* ⬜ **Nyers szektor-teszt** csak „Biztonsági szabályok” szerint (4. szakasz).

### B. Processzor, memória, grafika
* ✅ RAM bitminta (0x00/0xFF/0xAA/0x55), ✅ többmagos CPU/FPU terhelés.
* ⬜ RAM: Walking 1s/0s, checkerboard, véletlen minta; CPU Teszt 1 (egész/logikai) és Teszt 2 (FPU/vektor) külön profilként.
* ⬜ **GPU:** Teszt 1 (számítási/shader terhelés), Teszt 2 (VRAM és képkockaidő). Döntés kell a grafikus API-ról: `wgpu` (nagyobb bináris, de egységes) vagy platformspecifikus. A VRAM teljes lefedése API-n át nem garantálható, ezt a riportban jelezni kell. GPU-teszt csak GUI módban érhető el.
* ⬜ **Túlmelegedés elleni leállítás** minden terhelési modulnál. Függ a 3. lépés szenzorrétegétől. Ha a hőmérséklet nem olvasható, a program figyelmeztet, és csak megerősítés után fut tovább.

### C. Alaplap és bővítőkártyák
* ✅ Alaplap/BIOS/CPU/RAM leltár (Linuxon sysfs/DMI, Windows WMI, macOS `system_profiler`).
* ✅ Szenzorok (v0.10.0, best effort): Linux sysfs/hwmon (lm-sensors nem kell), Windows ACPI; macOS még nincs. Eredeti terv: Linux `lm-sensors`, Windows WMI, macOS. Feszültségek és ventilátor-fordulat sok gépen nem érhető el az operációs rendszeren át, ez „best effort”. **A „POST állapot” kikerült a tervből**, mert operációs rendszerből nem olvasható; helyette SMBIOS/DMI adatok és esemény-naplók kerülnek be.
* ✅ Laptop akkumulátor-elhasználódás (v0.10.0, Linux sysfs / Windows).
* 🟡 Kártyák/portok: felderítés (LPT, COM, SATA/SAS/NVMe, optikai NIC) és állapot-lekérdezés kész; ⬜ LPT/COM **loopback** teszt (külön hardveres csatlakozót igényel, opcionális), USB sebességmérés, hang/PCIe detektálás.
* 🟡 LAN: kétoldali sebességmérés és port/tűzfal ellenőrzés kész; ⬜ késleltetés (min/átlag/jitter) és csomagvesztés mérés (UDP), optikai NIC külön profil.

### D. Boot menü, Live rendszerek, önfrissítés
* 🟡 Boot-készítő: Memtest86+ letöltése, `EFI/BOOT/BOOTX64.EFI` (UEFI), `grub.cfg` elkészül. A **Legacy BIOS** boothoz a GRUB-ot külön kell telepíteni.
* ⬜ **Hibrid menü:** többrendszeres menünél a `BOOTX64.EFI` egy GRUB EFI kép legyen, amely a Memtestet és a többi rendszert töltheti be (a mostani „közvetlenül Memtest” csak egyetlen eszköznél jó). Secure Boot működését külön ellenőrizni kell.
* ⬜ Választható tartalom: Linux Live disztribúciók, **FreeDOS**, Unix alapú eszközök, saját minimál tesztrendszer (távlati cél).
* ⬜ **Windows/WinXP/WinPE:** a program nem terjeszti. A felhasználó megadja a saját ISO/WIM fájlt, a program csak beilleszti a menübe. Windows PE-hez az ingyenes Windows ADK használható.
* ⬜ Minden környezet mellé a friss `a_t_i` futtatható elhelyezése.
* ⬜ **Önfrissítő:** GitHub Releases ellenőrzés, letöltés, **SHA-256 ellenőrzés**, csere. Windowson futó exe-t nem lehet felülírni, ezért átnevezés + újraindítás kell. Frissítés csak a felhasználó jóváhagyásával. Ehhez a CI-nak **Release-t** kell publikálnia (ma csak Artifact van, az bejelentkezés nélkül nem tölthető le).

## 4. Biztonsági szabályok destruktív műveletekhez

1. Alapértelmezett: csak fájlalapú vagy csak olvasó teszt.
2. Nyers írás előtt: a program kiírja a cél modelljét, méretét, csatolási pontjait, és a felhasználónak be kell gépelnie az eszköz nevét.
3. A rendszerlemezt és minden csatolt (mounted) kötetet visszautasítja.
4. A teszt írás nem indulhat, ha a S.M.A.R.T. állapot kritikus; ilyenkor adatmentési figyelmeztetés jelenik meg.
5. Minden ilyen művelet megszakítható, és a riportba bekerül, mit írt.

## 5. Kiadási terv

| Kiadás | Tartalom |
|---|---|
| **v0.9.0** | Mapparendezés (`_old/`), modulokra bontás, `base` alaprétegű szerkezet, modulonkénti egységtesztek |
| **v0.10.0** ✅ | Új GUI (témák, átméretezhető panelek, naplószűrő, gépadat-panel), Windows 7 kísérleti build; (a `DiagTest` trait és a biztonsági szabályok a v0.11.0-ra csúsztak). Eredeti tartalom: közös tesztinterfész (`DiagTest`), szenzorréteg, S.M.A.R.T./NVMe, riport-fejléc (rendszerleltár, tesztösszegzés), biztonsági szabályok (4. szakasz), induló-hibanapló |
| **v0.11.0** ✅ | `settings.inf` (TMP + program mellett, skin és napló-nézet), Windows összeomlás-védelem (GUI külön folyamatban, szöveges tartalék), Win10/11 és Win7 build külön nevekkel |
| **v0.12.0** | Közös tesztinterfész (`DiagTest`), biztonsági szabályok (4. szakasz), RAM/CPU profilok, túlmelegedés-védelem, további beállítások a `settings.inf`-be |
| **v0.13.0** | GPU/VRAM teszt, LAN késleltetés/csomagvesztés, USB/LPT/COM bővítések |
| **v0.14.0** | Natív letöltő (HTTP, ellenőrzőösszeg), GitHub Release a CI-ból, önfrissítő |
| **v0.15.0** | Hibrid boot menü és Live rendszerek (saját ISO/WIM támogatás) |
| **később** | **Windows XP** támogatás (lásd 7. szakasz) |
| **v1.0.0** | Stabil kiadás: teljes dokumentáció, tesztelés valódi hardveren minden platformon |

Megjegyzés: a 0.x számozásban a `0.10` nagyobb, mint a `0.9`; a Cargo és a GitHub is így kezeli.

## 6. Lépésenkénti megvalósítás

1. ✅ **Mapparendezés és dokumentáció-tisztítás** (v0.9.0). A 2009-es anyagok az `_old/optical_2009/` alatt vannak, a tervezési `.md` fájlok ebbe a dokumentumba olvadtak.
2. ✅ **Közös alapréteg és modulbontás** (v0.9.0). A `base` réteg és a tesztmodulok szét vannak választva. Még hátra van: a grafikonrajzoló (`app.rs`-ben) külön UI-modulba emelése és az egységes tesztinterfész (`DiagTest` trait: név, előfeltétel, futtatás, eredmény) a v0.10.0-ban.
3. ✅ **Háttértár és alaplapi szenzorok mélyítése** (v0.10.0; kész: szenzorréteg, S.M.A.R.T., riport-fejléc, hibanapló. Hátra: `DiagTest` trait, destruktív műveletek biztonsági szabályai → v0.11.0). Szenzorréteg, S.M.A.R.T./NVMe, biztonsági szabályok, riport-fejléc. Új: induláskor történő hibák (pl. hiányzó kijelző) kerüljenek `a_t_i_error.log` fájlba is, mert fájlkezelőből indítva a konzolüzenet elvész. (A betöltő szintű hiba, mint a `GLIBC_… not found`, programból nem kezelhető; ezt a CI Ubuntu 22.04 alapja előzi meg.)
4. ⬜ **Biztonsági szabályok, `DiagTest`, RAM/CPU profilok** (v0.12.0), majd **GPU, port/kártya tesztek** (v0.13.0).
5. ⬜ **Közös letöltő és GitHub önfrissítő** (v0.14.0). Natív HTTP-kliens (nem `curl`/`unzip`/PowerShell hívás), mert Live környezetben ezek hiányozhatnak. A boot-készítő ugyanezt használja.
6. ⬜ **Hibrid boot menü és Live rendszerek** (v0.15.0).

## 7. CI és kiadás

* **Célrendszerek:** Windows 10/11 (`windows10-11-x64`, stable Rust), Windows 7/8/8.1 (`windows7-x64` és `-x86`, kísérleti), Linux, macOS Intel/ARM.
* **Windows XP (terv):** a Rust hivatalosan nem támogatja. Lehetséges út: harmadik féles kompatibilitási rétegek (YY-Thunks / VC-LTL5) vagy régi Rust-toolchain + `i686` build, először csak `--cli` módban; a GUI (OpenGL) XP-n külön vizsgálandó. Nem ígérhető, hogy működik; előbb egy kísérleti CI-job és valódi XP-s teszt kell.
* **settings.inf:** `<TMP>/a_t_i/settings.inf` az elsődleges, a program melletti példány klón/tartalék. Új beállítások ide kerülnek.
* **Windows GUI-védelem:** a grafikus felület `--gui-child` folyamatban fut; összeomláskor a szülő szöveges módra vált.

* A Linux build **Ubuntu 22.04** alapú (régi glibc), hogy Mint/Ubuntu 22.04+ rendszeren is fusson. Az image megszűnése (2027. április) előtt át kell térni `ubuntu-24.04`-re, vagy statikus (`musl`) fordításra.
* A `build.yml` artifact-neveiben a verziószám most kézzel van beírva; a `Cargo.toml` verziójával együtt kell léptetni (v0.9.0-nál `a_t_i-v0.9.0-…`), vagy automatizálni.
* **Windows 7/8:** a stable Rust Windows 10+ API-kat használ. A `build-windows7` job nightly + `-Z build-std` + `*-win7-windows-msvc` (tier 3) célponttal épít, `continue-on-error`, valódi Windows 7-en még tesztelendő.
* ⬜ Tag-re induló Release job: bináris + `SHA256SUMS` fájl.
* Minden modul tesztjei futnak a CI-ban (`cargo test`).

## 8. Ismert eltérések és tisztázandók

* A régi lemezeken a hash-fájlok neve `CD_Ellenozes.md5` / `DVD_Ellenozes.md5` (régi írásmód), az alkalmazás `CD_Ellenorzes.md5` / `DVD_Ellenorzes.md5` néven állítja elő. A két névváltozat szándékosan külön marad (a 2009-es lemezek ne módosuljanak).
* A generált teszt-image „nyers adatkép”, nem érvényes ISO9660; adatlemezként kiírva olvasási tesztre alkalmas, bootolni nem lehet vele.
