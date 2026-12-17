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


All-Tests-Informatical-Pieces/
├── README.md                                 <-- [Forrás 1] Fő README (az előbb elkészített verzió)
├── automation/
│   └── 01_automation_concept.md              <-- [Forrás 7] GitHub auto-pull és frissítési komponensek
├── boot/
│   └── 02_boot_menu_concept.md               <-- [Forrás 6] Boot menü elemei, választható komponensek
├── live_systems/
│   └── 03_live_os_concept.md                 <-- [Forrás 8] Linux, WinXP, Win7/10, DOS, Unix Live listák
├── tests/
│   ├── drives/
│   │   ├── 04_drives_overview_concept.md     <-- [Forrás 4] Háttértár tesztek gyűjtője (ODD, HDD, SSD, Flash)
│   │   └── optical/
│   │       ├── 05_optical_quickstart.md      <-- [Forrás 2] Rövid használati útmutató (kicsomagolás, túlírás)
│   │       ├── 06_optical_conception.md      <-- [Forrás 3] Részletes működési elv és hibakeresés
│   │       └── src/                          <-- Ide kerül a saját fejlesztésű program kódja!
│   ├── motherboard/
│   │   └── 07_motherboard_concept.md         <-- [Forrás 9] Chip, POST, szenzorok, BIOS, port tesztek
│   ├── ram_cpu_gpu/
│   │   └── 08_ram_cpu_gpu_concept.md         <-- [Forrás 10] Memtest86, CPU, GPU, FPU tesztek
│   └── expansion_cards/
│       └── 09_cards_concept.md               <-- [Forrás 5] LAN, Optikai, LPT, COM, USB, SATA/M.2 kártyák


A projekt folyamatos fejlesztés alatt áll. Minden ötletet, hibajelentést vagy fejlesztési javaslatot szívesen fogadok!
