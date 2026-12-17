# All Tests Informatical Pieces

Átfogó, hardveres diagnosztikai és tesztelő csomag számítógépes alkatrészek állapotfelméréséhez. 

A projekt célja, hogy egyetlen, folyamatosan karbantartott repóban gyűjtse össze a legmegbízhatóbb hardverteszteket, és saját fejlesztésű, külső szoftverektől független (standalone) tesztprogramokkal váltsa ki a régi, körülményes megoldásokat.

---

## 🎯 Fő célkitűzések

* **Saját, független tesztmotor (Fejlesztés alatt):** A jelenlegi külső segédprogramok (pl. Total Commander, Nero Speed Test) kiváltása saját fejlesztésű, natív alkalmazással (`Rust`, `Python`, `C/C#` alapokon, önálló `.exe` és bootolható formátumban).
* **OS-független (Bare-metal) és Live futtatás:** A tesztek operációs rendszer telepítése nélkül, közvetlenül bootolható környezetből (ISO / Pendrive – pl. Rufus segítségével) és minimális Live rendszerek alól is futtathatóak lesznek.
* **Teljes körű hardverlefedettség:** A háttértáraktól az alaplapokig minden kritikus komponens vizsgálata.

---

## 📂 Projekt felépítése és modulok

A repó az alábbi fő területekre tagolódik (a részletes tervek a megfelelő mappák koncepciófájljaiban találhatók):

### 1. Háttértár és adathordozó tesztek (`Drive Test`)
* **Optikai meghajtók (CD / DVD / Blu-Ray):** *(Aktív modul)*
  * **Működési elv:** Speciálisan generált, ismétlődő adatstruktúrájú, **enyhén túlírt** lemezképek (`.zip`-ben tömörítve minimális méretűek, kicsomagolva teljes kapacitású szabványos image-ek).
  * **Mit vizsgál?** 
    * *Adatintegritás (Hash / CRC-MD5):* Bitre pontos visszaolvasás a lemez legkülső szektoráig (fejmozgató mechanika és lézerfej tesztelése).
    * *Olvasási sebesség-görbe:* A sebesség ingadozásainak és a puffer (cache) működésének mérése, a telepítések közbeni fagyások okainak kiszűrésére.
    * *Boot-képesség:* Külön CD és DVD boot teszt.
  * *Megjegyzés:* A tesztek megbízhatóságához karcmentes, jó minőségű tesztkorongok használata szükséges. (Blu-Ray image fejlesztés alatt).
* **HDD / SSD / Flash kártyák:** *(Tervezett)* – Szektorhibák, írási/olvasási sebesség és vezérlő tesztek.

### 2. Alaplap és Rendszer (`Motherboard`) *(Koncepció)*
* Chipset és POST állapot lekérdezése.
* Feszültség- és hőmérséklet-szenzorok kiolvasása.
* BIOS / Firmware verziók lekérdezése.
* Alaplapi portok (LAN, USB) sebességmérése.

### 3. Memória, CPU és GPU (`RAM / CPU / GPU`) *(Koncepció)*
* Memóriatesztek (Memtest86 integráció és saját fejlesztésű memória-ellenőrző algoritmusok).
* Processzor (CPU, FPU) és grafikus vezérlő (GPU) terheléses és stabilitási tesztjei.

### 4. Bővítőkártyák (`Other Cards`) *(Koncepció)*
* Hálózati kártyák (LAN, Optikai).
* Kommunikációs portok (LPT, COM, USB).
* Vezérlőkártyák (SATA, SAS, M.2).

### 5. Boot környezet és Live rendszerek (`Boot & Live`) *(Koncepció)*
* Saját boot menü a tesztmodulok közvetlen elindításához (újraindítás nélküli tesztváltással).
* Minimál Live környezetek (Linux disztribúciók, DOS, Unix, valamint régebbi/újabb Windows PE környezetek a hardvergenerációknak megfelelően).

### 6. Automatizáció (`Automation`)
* GitHub frissítések automatikus kezelése és a tesztkörnyezet naprakészen tartása.

---

## 🛠️ Fejlesztési ütemterv (Roadmap)

1. **[Folyamatban] Optikai meghajtó tesztelő alkalmazás (`.exe`):** 
   * Beépített MD5/SHA hash-ellenőrző modul (Total Commander kiváltása).
   * Valós idejű szektorolvasási sebességmérő és grafikonrajzoló (Nero Speed Test kiváltása).
   * Gyorsított teszt mód (véletlenszerű szektorok, boot szektor és a lemez legkülső peremének célzott olvasása).
   * Meghajtó Firmware verzió lekérdezése.
2. **[Tervezett] Blu-Ray túlírt teszt-image elkészítése.**
3. **[Tervezett] Bootolható ISO generátor:** A kész tesztprogramok és Live rendszerek egyetlen, pendrive-ra írható csomagba rendezése.

---

## 🤝 Közreműködés


# All Tests Informatical Pieces

**Jelenlegi verzió:** `v0.3.0`

Átfogó, hardveres diagnosztikai és tesztelő csomag számítógépes alkatrészek állapotfelméréséhez, többplatformos (Windows és Linux) támogatással, külső segédprogramok nélkül.

---

## Verziótörténet és beépített funkciók (Changelog)

### `v0.3.0` (Jelenlegi kiadás)
* **Többplatformos (Cross-Platform) fordítás:** A program mostantól párhuzamosan fordul **Windows (`.exe`)** és **Linux (Debian / Ubuntu / Linux Mint x86_64 bináris)** rendszerekre a GitHub Actions segítségével.
* **LAN Hálózati Sebességmérő és Port/Tűzfal Diagnosztika (Kétoldali Kliens/Szerver):**
  * Automatikus hálózati felderítés (UDP Broadcast) a helyi hálózaton futó másik `All Tests` példány megtalálásához.
  * Kétirányú (oda-vissza) sávszélesség- és késleltetésmérés két gép között.
  * Port- és protokoll-ellenőrzés (`SSH:22`, `HTTP:80`, `HTTPS:443`, `SMB:445`, `RDP:3389`, valamint egyedi portok) tűzfal- és átjáró-blokkolás detektálásával.
* **USB Port és Eszköz Sebességmérő:** Külső meghajtók és USB portok írási/olvasási átviteli sebességének mérése.
* **Bootolható Pendrive / HDD / SSD Készítő ("Rufus-szerű" eszköz):**
  * Célmeghajtó kiválasztása és előkészítése bootolható GRUB/Syslinux alapú boot menüvel (`boot/grub/grub.cfg`).
  * Automatikus **Memtest86+** letöltés és integrálás a boot menübe (bővíthető struktúrával további Live/diagnosztikai eszközökhöz).

### `v0.2.0`
* **Optikai Meghajtó Firmware és Cache diagnosztika:** Gyártó, modell, Firmware verzió lekérdezése, valamint belső olvasási puffer (RAM cache) méret- és sebességbecslés.
* **HDD / SSD / Flash Kártya tesztelő:** Szekvenciális nyers szektorolvasás, véletlenszerű elérési idő (Seek) mérés, valamint valós fizikai írási (cache-flush) és visszaolvasási sebességmérés.
* **Alaplap, BIOS, CPU, RAM és Szenzor lekérdező:** Hardverazonosítók, memóriamodulok kiosztása és ACPI hőmérséklet-szenzorok kiolvasása.

### `v0.1.0`
* **Optikai Meghajtó Alapmodul:** Túlírt teszt-image generátor (CD / DVD / Blu-Ray) + `.md5` fájl készítés.
* **Beépített Lemezíró:** Külső program nélküli ISO kiírás.
* **Teljes Olvasási Sebesség és Integritás Teszt:** Valós idejű sebességgörbe ("EKG" ingadozás-detektálással) és bitpontos MD5 ellenőrzés.
* **Speciális Boot-szekció Elemző:** `0–19.` szektorok (MBR / ISO9660 / El Torito Boot Record) közvetlen olvasása és ellenőrzése.

---

## Tervezett fejlesztések (Roadmap – Későbbi megvalósításra felírva)

1. **RAM és CPU terheléses / stabilitási teszt:** Saját fejlesztésű memóriablokk-ellenőrző algoritmusok (írás-olvasás mintázatokkal) és többmagos CPU/FPU terheléses stabilitási teszt.
2. **macOS támogatás (Régi és új gépekre is):** Külön macOS verziók fordítása, beleértve a régebbi Intel-alapú (és akár PowerPC / korai 64-bites) Mac gépeken is natívan futó kiadásokat.
3. **Natív Grafikus Felület (GUI):** Platformfüggetlen vagy rendszer-natív ablakos felület kialakítása a konzolos menü mellé/helyett.
4. **Boot Menü bővítése:** További Live rendszerek (Linux, Windows PE, DOS) és hardvertesztek integrálása a bootolható pendrive menüjébe.
5. **Bővítőkártyák és Alaplapi Portok mélytesztje:** LPT, COM, SATA/SAS/M.2 és optikai hálózati kártyák célzott tesztjei.

---

## Projekt felépítése és GitHub Automata Fordítás

* `.github/workflows/build.yml` – Automatikus fordítás **Windows (`optical_tester.exe`)** és **Linux (`optical_tester-linux-x64`)** platformokra.
* `tests/drives/optical/Cargo.toml` – Rust projekt konfiguráció.
* `tests/drives/optical/src/main.rs` – Teljes többplatformos forráskód.


