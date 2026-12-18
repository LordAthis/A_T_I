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

**Jelenlegi verzió:** `v0.4.0`

Átfogó, hardveres diagnosztikai és tesztelő csomag számítógépes alkatrészek állapotfelméréséhez, natív grafikus felülettel (GUI), többplatformos (Windows, Linux és régi/új macOS) támogatással.

---

## Verziótörténet és beépített funkciók (Changelog)

### `v0.4.0` (Jelenlegi kiadás)
* **Natív Grafikus Felület (GUI – `eframe` / `egui`):**
  * Ablakos, gombokkal, fülekkel és élő sebességgrafikonnal ellátott diagnosztikai felület.
  * **Alapértelmezett Dark Skin (Sötét téma)**, gombnyomással váltható világos mód (Light Mode).
  * Háttérszálon (non-blocking) futó tesztek, így a felület mérés közben is reszponzív marad.
* **RAM és CPU Terheléses Stabilitási Teszt (Új modul):**
  * **RAM Minta-teszt:** Saját memóriablokk-allokáció és bit-szintű visszaellenőrzés (`0x00`, `0xFF`, `0xAA`, `0x55` és futó bitmintázatokkal) a memóriahibák kiszűrésére.
  * **CPU / FPU Többmagos Terhelés:** Összes elérhető processzorszál egyidejű terhelése lebegőpontos (FPU) és egészszámos (ALU) műveletekkel, valós idejű művelet/mp (MOPS) méréssel.
* **macOS Támogatás (Régi és Új Mac gépekre is):**
  * A GitHub Actions mostantól automatikusan fordít **macOS Intel (`x86_64-apple-darwin` – régebbi Mac gépekhez)** és **macOS Apple Silicon (`aarch64-apple-darwin` – M1/M2/M3/M4)** binárisokat is.

### `v0.3.0`
* **Többplatformos (Cross-Platform) fordítás:** Párhuzamos fordítás Windows (`.exe`) és Linux (Debian / Ubuntu / Linux Mint `x86_64`) rendszerekre.
* **LAN Hálózati Sebességmérő (Kétoldali Kliens/Szerver) & Port/Tűzfal Diagnosztika:** Automatikus UDP Broadcast felderítés, oda-vissza sebességmérés, valamint `SSH`, `HTTP`, `HTTPS`, `SMB`, `RDP` portok tűzfal- és átjáró-ellenőrzése.
* **USB Port és Eszköz Sebességmérő:** Külső meghajtók és USB portok írási/olvasási sebességének és generációjának (USB 2.0 / 3.0 / 3.1+) mérése.
* **Bootolható Pendrive / HDD / SSD Készítő ("Rufus-szerű" eszköz):** Automatikus **Memtest86+** letöltés és bővíthető GRUB boot menü (`boot/grub/grub.cfg`) létrehozása.

### `v0.2.0`
* **Optikai Meghajtó Firmware és Cache diagnosztika:** Gyártó, modell, Firmware verzió lekérdezése és belső olvasási puffer (RAM cache) méret- és sebességbecslés.
* **HDD / SSD / Flash Kártya tesztelő:** Szekvenciális nyers szektorolvasás, véletlenszerű elérési idő (Seek) és cache-flush írási sebességmérés.
* **Alaplap, BIOS, CPU, RAM és Szenzor lekérdező:** Hardverazonosítók és ACPI/rendszer szenzorok kiolvasása.

### `v0.1.0`
* **Optikai Meghajtó Alapmodul:** Túlírt teszt-image generátor (CD / DVD / Blu-Ray) + `.md5` fájl készítés, beépített lemezíró, teljes olvasási sebesség-görbe ("EKG" ingadozás-detektálással), MD5 ellenőrzés és `0–19.` szektoros Boot-szekció elemző.

---

## Tervezett fejlesztések (Roadmap – Későbbi megvalósításra felírva)

1. **Boot Menü bővítése:** További Live rendszerek (Linux, Windows PE, DOS) és hardvertesztek közvetlen integrálása a bootolható pendrive menüjébe.
2. **Bővítőkártyák és Alaplapi Portok mélytesztje:** LPT, COM, SATA/SAS/M.2 és optikai hálózati kártyák célzott diagnosztikája.
3. **Konzolos (CLI) mód kapcsoló (`--cli`):** A grafikus felület mellett parancssori mód támogatása minimális/szerver környezetekhez.
4. **Részletes tesztriport exportálás:** Mérési eredmények és grafikonok mentése `.txt` / `.json` jegyzőkönyvbe használt alkatrészek értékesítéséhez.

---

## Projekt felépítése és GitHub Automata Fordítás

* `.github/workflows/build.yml` – Automatikus fordítás **Windows (`x64`)**, **Linux (`Debian/Ubuntu/Mint x64`)**, **macOS Intel (`x86_64`)** és **macOS Apple Silicon (`aarch64`)** platformokra.
* `tests/drives/optical/Cargo.toml` – Rust projekt konfiguráció (`eframe`, `egui`, `md5`).
* `tests/drives/optical/src/main.rs` – Teljes grafikus (GUI) és hardverdiagnosztikai forráskód.


