# A_T_I – Egységes Rendszerterv és Specifikáció

## 1. Projektcél és archiválási szabályok
Az **a_t_i** (All Tests Informatical Pieces) egy többplatformos (Windows, Linux, macOS) natív hardverdiagnosztikai csomag, amely grafikus (`GUI`) és parancssori (`--cli`) módban is működik.

* **2009-es örökség megőrzése (`_old/`):** A `drive/optical/conception.md`, a `drive/optical/README.MD`, valamint a mellettük található régi teszt-image-ek (`CdRomTeszt.zip`, `DVDRomTeszt.zip`) és képek (`001.jpg`–`003.jpg`) nem törlődnek, hanem a gyökérkönyvtárban létrehozott `_old/optical_2009/` mappába kerülnek át. Ezek régi gépeken Total Commanderrel és Nero/PowerISO íróval továbbra is használhatók.
* **Jelenlegi kódstruktúra megtartása:** A `tests/drives/optical/` alatti Rust projekt és a `.github/workflows/build.yml` helye változatlan marad, a tervezési `.md` fájlok pedig ebbe az egységes `terv.md` dokumentumba olvadnak össze.
* **Ismétlésmentes felépítés (DRY):** A közös elemek (riportmotor, parancsfuttató, szenzorkiolvasó, grafikonrajzoló, letöltő) egyszer kerülnek megírásra, és minden tesztmodul ezekre támaszkodik.

---

## 2. Mappaszerkezet és takarítási lista

### Megmaradó és új mappák
```text
A_T_I/
├── README.md                  # Fő projektismertető és telepítési útmutató
├── terv.md                    # Ez az egyesített fejlesztési terv és specifikáció
├── .gitignore
├── .github/
│   └── workflows/
│       └── build.yml          # Automata többplatformos fordítás (megmarad a helyén)
├── _old/                      # Régi, 2009-es optikai tesztarchívum (megőrzésre)
│   └── optical_2009/
│       ├── conception.md
│       ├── README.MD
│       ├── CdRomTeszt.zip
│       ├── DVDRomTeszt.zip
│       ├── 001.jpg
│       ├── 002.jpg
│       └── 003.jpg
└── tests/
    └── drives/
        └── optical/           # A teljes Rust alkalmazás (megmarad a helyén)
            ├── Cargo.toml
            ├── Cargo.lock
            └── src/
                └── main.rs    # (Tervezetten belső modulokra bontva)
```

### Törölhető fájlok és mappák az összevonás után
Miután a tartalmuk bekerült a `terv.md` fájlba és a régi optikai anyagok átkerültek az `_old/` mappába, az alábbiak törölhetők:
* `Cards/` mappa és `Cards/list.md`
* `Live/` mappa és `Live/list.md`
* `boot/` mappa és `boot/README.md`
* `drive/` teljes mappa (a `drive/list.md` törlése és a `drive/optical/` tartalmának `_old/optical_2009/` alá mozgatása után)
* `git/` mappa és `git/README.md`
* `motherboard/` mappa és `motherboard/list.md`
* `priority_test/` mappa és `priority_test/list.md`

---

## 3. Összevont funkcionális terv (a régi `.md` fájlok alapján kiegészítve)

### A. Háttértárak és optikai meghajtók (forrás: `drive/list.md`, `conception.md`, `README.MD`)
* **Optikai meghajtók (CD / DVD / Blu-ray):**
  * Enyhén túlírt lemezképek használata, hogy a fejmozgató motor és az olvasófej a korong legkülső széléig is kimozduljon (így a mechanikai/elektronikai hibák is kiszűrhetők).
  * Bitpontos MD5 integritás-ellenőrzés (a korábbi `Cd_Ellenozes.md5` és `DVD_Ellenozes.md5` logikájának natív beépítése), külön CD-re, DVD-re és tervezetten Blu-ray-re.
  * Folyamatos olvasási sebességgörbe mérése (a Nero Speed Test "EKG-szerű" ingadozásainak detektálására), kiegészítve gyorsított véletlenszerű olvasással és a 0–19. boot-szektorok ellenőrzésével.
  * Firmware/Flash verzió és ideiglenes tár (Cache/puffer) méretének és működésének tesztelése.
  * Íróeszközöknél írás + kötelező bitpontos visszaellenőrzés (újraírható korongok támogatásával).
* **HDD, SSD és Flash kártyák:**
  * Nyers szektor- és cache-flush írási/olvasási sebességmérés.
  * *Kiegészítés:* S.M.A.R.T. és NVMe egészségügyi mutatók (hőmérséklet, üzemóra, hibás szektorok, TBW kopási szint) kiolvasása és adatvédelmi zárolás írási teszt előtt.

### B. Processzor, memória és grafika (forrás: `priority_test/list.md`)
* **Memória (RAM):**
  * Külső eszközök (pl. Memtest86+ és további memtest variánsok) integrálása a boot-környezetbe.
  * Natív, bitmintás RAM-stabilitási teszt (Walking 1s/0s, Checkerboard, Random) a szabad fizikai memórián.
* **Processzor (CPU / FPU):**
  * Több különböző terhelési profil (CPU Teszt 1 – egészszámos/logikai, CPU Teszt 2 – többmagos lebegőpontos FPU és egyéb kiegészítő utasításkészletek).
* **Grafikus vezérlő (GPU):**
  * Kétlépcsős vizsgálat: GPU Teszt 1 (általános számítási/shader terhelés) és GPU Teszt 2 (VRAM videómemória-ellenőrzés és képkockaidő-stabilitás).
  * *Kiegészítés:* Központi túlmelegedés elleni leállítás minden terhelési modulnál.

### C. Alaplap és bővítőkártyák (forrás: `motherboard/list.md`, `Cards/list.md`)
* **Alaplap és szenzorok:**
  * Chipset-lekérdezés, POST állapot és támogatott alaplapok azonosítása.
  * FW/BIOS verzió és rendszerleltár kiírása.
  * Tápfeszültségek (+12V, +5V, +3.3V), hőmérsékletek és ventilátor-fordulatszámok kiolvasása (Linux `lm-sensors`, Windows WMI, macOS SMC), laptopoknál akkumulátor-elhasználódás mérése.
* **Alaplapi portok és bővítőkártyák:**
  * Hálózati kártyák: réz alapú LAN és optikai hálózati kártyák kétoldali sebesség-, késleltetés- és csomagvesztés-mérése.
  * Adatátviteli portok és vezérlőkártyák: SATA, SAS, M.2, USB sebességmérés; LPT és COM portok állapot- és loopback tesztje; egyéb bővítőkártyák (pl. hang, PCIe) detektálása.

### D. Boot menü, Live rendszerek és önfrissítés (forrás: `boot/README.md`, `Live/list.md`, `git/README.md`)
* **Boot menü és Live rendszerek:**
  * Hibrid bootolható pendrive készítése (UEFI `BOOTX64.EFI` + Legacy BIOS `GRUB2`).
  * Választható rendszerek a menüben: többféle Linux Live disztribúció, WinXP (régi gépekhez optimalizált és normál verzió), Win7 / Win10 PE környezet, DOS (FreeDOS), Unix alapú eszközök, valamint távlati célként egy saját fejlesztésű minimalista tesztrendszer.
  * Minden Live környezet mellé a legfrissebb `a_t_i` futtatható állomány automatikus elhelyezése.
* **Automatizált GitHub frissítéskezelő:**
  * A GitHub kiadások (Releases / Artifacts) automatikus ellenőrzése, a frissített fájlok letöltése, hash-ellenőrzése és az automatizációs komponensek frissítése.

---

## 4. Lépésről lépésre megvalósítási sorrend (ismétlésmentes elv alapján)

1. **1. Lépés – Mapparendezés és dokumentáció-tisztítás**
   * A régi 2009-es optikai anyagok áthelyezése az `_old/optical_2009/` mappába, a `terv.md` rögzítése a gyökérben, majd a feleslegessé vált tervezési mappák törlése.
2. **2. Lépés – Közös belső alapréteg (`core`) kialakítása a Rust kódban**
   * A `tests/drives/optical/src/` alatt (helyben maradva) a közös, egyszer megírandó modulok leválasztása: egységes tesztinterfész, jogosultság- és parancsfuttató (`sys_exec`), közös szenzorolvasó, MD/JSON/TXT riportmotor és újrafelhasználható UI grafikon.
3. **3. Lépés – Háttértár és alaplapi szenzorok mélyítése**
   * A meglévő meghajtó- és alaplap-lekérdezések összekötése a S.M.A.R.T. adatokkal, a feszültség-/hőmérséklet-figyeléssel és az adatvédelmi zárolással.
4. **4. Lépés – GPU, memória és port/kártya tesztek bővítése**
   * A CPU/RAM profilok, a GPU/VRAM teszt, valamint a LAN/optikai hálózati és COM/LPT/USB/SATA tesztek beillesztése a kész alaprétegre.
5. **5. Lépés – Közös letöltő és GitHub önfrissítő**
   * A fájlletöltő és ellenőrző modul megírása, amelyet először az önfrissítő használ, majd a boot-készítő is újrahasznosít.
6. **6. Lépés – Hibrid Boot menü és Live rendszerek integrálása**
   * A több rendszeres boot menü (Linuxok, WinXP régi/normál, Win7/10, DOS, Unix, Memtest86+) és a saját `a_t_i` bináris pendrive-ra építése.
