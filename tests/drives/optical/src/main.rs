use std::fs::{self, File, OpenOptions};
use std::io::{self, Read, Seek, SeekFrom, Write};
use std::net::{IpAddr, SocketAddr, TcpListener, TcpStream, UdpSocket};
use std::process::Command;
use std::thread;
use std::time::{Duration, Instant};

// Szabványos optikai szektorméret (2048 byte)
const SECTOR_SIZE: usize = 2048;

// Enyhén túlírt lemezméretek szektorban megadva:
const CD_OVERBURN_SECTORS: u64 = 360_300;
const DVD_OVERBURN_SECTORS: u64 = 2_295_500;
const BD_OVERBURN_SECTORS: u64 = 12_219_800;

// Hálózati felderítő és sebességmérő portok
const DISCOVERY_PORT: u16 = 45678;
const BENCH_PORT: u16 = 45679;

fn main() {
    loop {
        let os_name = if cfg!(target_os = "windows") {
            "WINDOWS"
        } else if cfg!(target_os = "linux") {
            "LINUX (Debian/Ubuntu/Mint)"
        } else {
            "EGYÉB OS"
        };

        println!("\n============================================================");
        println!("   ALL TESTS - HARDVER & RENDSZER TESZTELŐ v0.3.0 [{}]", os_name);
        println!("============================================================");
        println!("--- OPTIKAI MEGHAJTÓ (CD / DVD / BLU-RAY) ---");
        println!("1. Túlírt Teszt-Image + MD5 generálása (CD / DVD / BD)");
        println!("2. Teszt-Image kiírása lemezre");
        println!("3. Teljes Olvasási Sebesség + MD5 Integritás Teszt");
        println!("4. SPECIÁLIS: Lemez Boot-szekció (El Torito / MBR) olvasása");
        println!("5. Meghajtó Firmware, Puffer (Cache) lekérdezés és Cache-teszt");
        println!("--- HÁTTÉRTÁRAK, USB & BOOT ESZKÖZÖK ---");
        println!("6. HDD / SSD / Flash Kártya & USB Port Sebesség / Cache Teszt");
        println!("7. Bootolható Pendrive / HDD / SSD Készítő (Memtest86+ & Boot Menü)");
        println!("--- RENDSZER & HÁLÓZAT ---");
        println!("8. Alaplap, BIOS, CPU, RAM és Hőmérséklet Szenzorok");
        println!("9. LAN Hálózati Sebességmérő (2 Gép Oda-Vissza) & Port/Tűzfal Teszt");
        println!("0. Kilépés");
        println!("------------------------------------------------------------");
        print!("Válassz menüpontot: ");
        io::stdout().flush().unwrap();

        let choice = read_line().trim().to_string();

        match choice.as_str() {
            "1" => generate_test_image_menu(),
            "2" => burn_image_menu(),
            "3" => run_drive_test_menu(),
            "4" => read_boot_sector_menu(),
            "5" => optical_firmware_and_cache_menu(),
            "6" => storage_and_usb_test_menu(),
            "7" => bootable_usb_creator_menu(),
            "8" => motherboard_and_sensors_menu(),
            "9" => network_lan_and_firewall_menu(),
            "0" => break,
            _ => println!("Érvénytelen választás!"),
        }
    }
}

/// Segédfüggvény: Nyers eszközútvonal formázása OS szerint (pl. D -> \\.\D: vagy /dev/sr0)
fn resolve_raw_device_path(input: &str) -> String {
    let trimmed = input.trim();
    if cfg!(target_os = "windows") {
        let drive = trimmed.replace(":", "").to_uppercase();
        format!(r"\\.\{}:", drive)
    } else if trimmed.starts_with("/dev/") {
        trimmed.to_string()
    } else {
        format!("/dev/{}", trimmed)
    }
}

/// 1. MODUL: Túlírt teszt-image és MD5 fájl generálása
fn generate_test_image_menu() {
    println!("\n--- TÚLÍRT TESZT-IMAGE GENERÁTOR ---");
    println!("1. CD Teszt-Image (~703 MB - enyhén túlírt)");
    println!("2. DVD Teszt-Image (~4.38 GB - enyhén túlírt)");
    println!("3. Blu-Ray Teszt-Image (~23.3 GB - enyhén túlírt)");
    print!("Válassz típust (1-3): ");
    io::stdout().flush().unwrap();

    let (sectors, filename, md5_filename) = match read_line().trim() {
        "1" => (CD_OVERBURN_SECTORS, "CD_Overburn_Test.iso", "CD_Ellenorzes.md5"),
        "2" => (DVD_OVERBURN_SECTORS, "DVD_Overburn_Test.iso", "DVD_Ellenorzes.md5"),
        "3" => (BD_OVERBURN_SECTORS, "BD_Overburn_Test.iso", "BD_Ellenorzes.md5"),
        _ => {
            println!("Érvénytelen típus!");
            return;
        }
    };

    println!("Generálás indul: {} ({} szektor)...", filename, sectors);
    let start = Instant::now();
    let mut file = File::create(filename).expect("Nem sikerült létrehozni az ISO fájlt!");
    let mut context = md5::Context::new();

    const CHUNK_SECTORS: u64 = 512;
    let mut buffer = vec![0u8; (CHUNK_SECTORS as usize) * SECTOR_SIZE];

    for s in 0..CHUNK_SECTORS {
        let offset = (s as usize) * SECTOR_SIZE;
        buffer[offset..offset + 8].copy_from_slice(b"ALLTESTS");
        for i in 8..SECTOR_SIZE {
            buffer[offset + i] = ((i ^ (s as usize)) & 0xFF) as u8;
        }
    }

    let mut first_chunk = buffer.clone();
    let pvd_offset = 16 * SECTOR_SIZE;
    first_chunk[pvd_offset] = 1;
    first_chunk[pvd_offset + 1..pvd_offset + 6].copy_from_slice(b"CD001");
    first_chunk[pvd_offset + 6] = 1;

    let boot_offset = 17 * SECTOR_SIZE;
    first_chunk[boot_offset] = 0;
    first_chunk[boot_offset + 1..boot_offset + 6].copy_from_slice(b"CD001");
    first_chunk[boot_offset + 6] = 1;
    first_chunk[boot_offset + 7..boot_offset + 30].copy_from_slice(b"EL TORITO SPECIFICATION");

    let mut written_sectors = 0;
    while written_sectors < sectors {
        let remaining = sectors - written_sectors;
        let to_write = remaining.min(CHUNK_SECTORS);
        let byte_len = (to_write as usize) * SECTOR_SIZE;

        let slice = if written_sectors == 0 {
            &first_chunk[..byte_len]
        } else {
            &buffer[..byte_len]
        };

        file.write_all(slice).expect("Írási hiba!");
        context.consume(slice);
        written_sectors += to_write;

        if written_sectors % 50_000 == 0 {
            print!("\rHaladás: {:.1}%", (written_sectors as f64 / sectors as f64) * 100.0);
            io::stdout().flush().unwrap();
        }
    }

    let digest = context.compute();
    let hash_str = format!("{:x}", digest);

    let mut md5_file = File::create(md5_filename).expect("Nem sikerült az MD5 fájlt létrehozni!");
    writeln!(md5_file, "{} *{}", hash_str, filename).unwrap();

    println!("\n[KÉSZ] Fájl: {} | Idő: {:.2} mp", filename, start.elapsed().as_secs_f64());
    println!("[MD5]  {} -> elmentve ide: {}", hash_str, md5_filename);
}

/// 2. MODUL: Beépített lemezíró (Windows IMAPIv2 / Linux wodim-xorriso)
fn burn_image_menu() {
    println!("\n--- EGYSZERŰSÍTETT LEMEZÍRÓ ---");
    print!("Add meg a kiírandó ISO fájl nevét (pl. CD_Overburn_Test.iso): ");
    io::stdout().flush().unwrap();
    let iso_path = read_line().trim().to_string();

    if cfg!(target_os = "windows") {
        print!("Add meg az író meghajtó betűjelét (pl. D): ");
        io::stdout().flush().unwrap();
        let drive = read_line().trim().replace(":", "").to_uppercase();

        let ps_script = format!(
            r#"
            $iso = Resolve-Path "{}"
            $recorder = New-Object -ComObject IMAPI2.MsftDiscRecorder2
            $discMaster = New-Object -ComObject IMAPI2.MsftDiscMaster2
            $targetId = $null
            foreach ($id in $discMaster) {{
                $recorder.InitializeDiscRecorder($id)
                if ($recorder.VolumePathNames -match "{}:") {{
                    $targetId = $id
                    break
                }}
            }}
            if ($targetId -eq $null) {{ Write-Error "Nem található meghajtó: {}:"; exit 1 }}
            $dataWriter = New-Object -ComObject IMAPI2.MsftDiscFormat2Data
            $dataWriter.Recorder = $recorder
            $dataWriter.ClientName = "AllTestsOptical"
            $dataWriter.ForceMediaToBeClosed = $true
            $stream = New-Object -ComObject ADODB.Stream
            $stream.Type = 1
            $stream.Open()
            $stream.LoadFromFile($iso.Path)
            Write-Host "Írás folyamatban..."
            $dataWriter.Write($stream)
            $stream.Close()
            Write-Host "Írás sikeresen befejeződött!"
            "#,
            iso_path, drive, drive
        );

        let output = Command::new("powershell")
            .args(&["-NoProfile", "-Command", &ps_script])
            .output()
            .expect("Nem sikerült elindítani az író motort!");

        println!("{}", String::from_utf8_lossy(&output.stdout));
        if !output.status.success() {
            println!("Hiba:\n{}", String::from_utf8_lossy(&output.stderr));
        }
    } else {
        print!("Add meg az optikai meghajtó eszköznevét (pl. /dev/sr0): ");
        io::stdout().flush().unwrap();
        let dev = resolve_raw_device_path(&read_line());
        println!("Írás indítása Linux alatt (xorriso / wodim)...");
        let status = Command::new("xorriso")
            .args(&["-as", "cdrecord", "-v", &format!("dev={}", dev), "-dao", &iso_path])
            .status();
        if status.is_err() {
            println!("Tipp: Telepítsd a 'xorriso' vagy 'wodim' csomagot (sudo apt install xorriso).");
        }
    }
}

/// 3. MODUL: Teljes Sebességmérő + MD5 Ellenőrző
fn run_drive_test_menu() {
    println!("\n--- TELJES OLVASÁSI SEBESSÉG ÉS MD5 TESZT ---");
    print!("Add meg a meghajtót (Windows: D | Linux: /dev/sr0): ");
    io::stdout().flush().unwrap();
    let raw_path = resolve_raw_device_path(&read_line());

    print!("Add meg az elvárt MD5 hash-t (vagy Enter a csak sebességteszthez): ");
    io::stdout().flush().unwrap();
    let expected_md5 = read_line().trim().to_lowercase();

    let mut device = match OpenOptions::new().read(true).open(&raw_path) {
        Ok(f) => f,
        Err(e) => {
            println!("HIBA: Futtasd Rendszergazdaként / sudo-val! ({})", e);
            return;
        }
    };

    let mut context = md5::Context::new();
    const BLOCK_SECTORS: usize = 64;
    let mut buffer = vec![0u8; BLOCK_SECTORS * SECTOR_SIZE];

    let total_start = Instant::now();
    let mut window_start = Instant::now();
    let mut window_bytes: u64 = 0;
    let mut total_bytes: u64 = 0;
    let mut min_speed = f64::MAX;
    let mut max_speed = 0.0_f64;
    let mut speed_drops = 0;
    let mut read_errors = 0;

    println!("{:<12} | {:<12} | {:<30}", "Olvasva (MB)", "Sebesség", "Állapot / Grafikon");
    println!("{}", "-".repeat(60));

    loop {
        match device.read(&mut buffer) {
            Ok(0) => break,
            Ok(bytes_read) => {
                context.consume(&buffer[..bytes_read]);
                total_bytes += bytes_read as u64;
                window_bytes += bytes_read as u64;

                let elapsed = window_start.elapsed().as_secs_f64();
                if elapsed >= 0.5 {
                    let mb_per_sec = (window_bytes as f64 / (1024.0 * 1024.0)) / elapsed;
                    if mb_per_sec < min_speed { min_speed = mb_per_sec; }
                    if mb_per_sec > max_speed { max_speed = mb_per_sec; }

                    let status = if max_speed > 2.0 && mb_per_sec < (max_speed * 0.4) {
                        speed_drops += 1;
                        "FIGYELEM! Sebesség-esés (EKG)"
                    } else {
                        "OK (Egyenletes)"
                    };

                    let bars = (mb_per_sec as usize).min(25);
                    println!(
                        "{:<12.1} | {:>6.2} MB/s  | {:<25} {}",
                        total_bytes as f64 / (1024.0 * 1024.0),
                        mb_per_sec,
                        "#".repeat(bars),
                        status
                    );

                    window_start = Instant::now();
                    window_bytes = 0;
                }
            }
            Err(e) => {
                read_errors += 1;
                println!("OLVASÁSI HIBA a {} MB környékén! ({})", total_bytes / (1024 * 1024), e);
                if device.seek(SeekFrom::Current(SECTOR_SIZE as i64)).is_err() {
                    break;
                }
            }
        }
    }

    let calculated_md5 = format!("{:x}", context.compute());
    let total_time = total_start.elapsed().as_secs_f64();
    let avg_speed = if total_time > 0.0 {
        (total_bytes as f64 / (1024.0 * 1024.0)) / total_time
    } else {
        0.0
    };

    println!("\n==================== TESZT EREDMÉNY ===================");
    println!("Beolvasott adat:   {:.2} MB ({} szektor)", total_bytes as f64 / (1024.0 * 1024.0), total_bytes / 2048);
    println!("Átlag sebesség:    {:.2} MB/s (Min: {:.2} | Max: {:.2})", avg_speed, min_speed, max_speed);
    println!("Sebesség-esések:   {} alkalom | Olvasási hibák: {} db", speed_drops, read_errors);
    println!("Számított MD5:     {}", calculated_md5);

    if !expected_md5.is_empty() {
        if calculated_md5 == expected_md5 {
            println!("MD5 ELLENŐRZÉS:    [SIKERES - BITPONTOS EGYEZÉS!]");
        } else {
            println!("MD5 ELLENŐRZÉS:    [HIBÁS! Adatsérülés vagy olvashatatlan szektor!]");
        }
    }
    println!("========================================================");
}

/// 4. MODUL (SPECIÁLIS): Boot szekció közvetlen beolvasása és elemzése
fn read_boot_sector_menu() {
    println!("\n--- SPECIÁLIS: BOOT SZEKCIÓ ELEMZŐ ---");
    print!("Add meg a meghajtót (Windows: D | Linux: /dev/sr0): ");
    io::stdout().flush().unwrap();
    let raw_path = resolve_raw_device_path(&read_line());

    let mut device = match OpenOptions::new().read(true).open(&raw_path) {
        Ok(f) => f,
        Err(e) => {
            println!("HIBA: Nyisd meg Rendszergazdaként / sudo-val! ({})", e);
            return;
        }
    };

    let mut boot_area = vec![0u8; 20 * SECTOR_SIZE];
    match device.read_exact(&mut boot_area) {
        Ok(_) => {
            let boot_md5 = format!("{:x}", md5::compute(&boot_area));
            println!("\n[OK] Boot tartomány (0-19. szektor) sikeresen beolvasva!");
            println!("Boot szekció MD5 hash: {}", boot_md5);

            let has_mbr_sig = boot_area[510] == 0x55 && boot_area[511] == 0xAA;
            println!("MBR Boot szignatúra (55 AA): {}", if has_mbr_sig { "IGEN" } else { "NEM" });

            let s16 = 16 * SECTOR_SIZE;
            let is_iso9660 = &boot_area[s16 + 1..s16 + 6] == b"CD001";
            println!("ISO9660 fájlrendszer (CD001): {}", if is_iso9660 { "IGEN" } else { "NEM" });

            let s17 = 17 * SECTOR_SIZE;
            let is_el_torito = boot_area[s17] == 0
                && &boot_area[s17 + 7..s17 + 30] == b"EL TORITO SPECIFICATION";
            println!("El Torito Boot Record:       {}", if is_el_torito { "IGEN (Bootolható lemez!)" } else { "NEM található" });
        }
        Err(e) => {
            println!("HIBA a Boot szekció olvasásakor! ({})", e);
        }
    }
}

/// 5. MODUL: Meghajtó Firmware lekérdezése + Cache (Puffer) méret és sebesség teszt
fn optical_firmware_and_cache_menu() {
    println!("\n--- FIRMWARE ÉS PUFFER (CACHE) DIAGNOSZTIKA ---");
    print!("Add meg a meghajtót (Windows: D | Linux: /dev/sr0): ");
    io::stdout().flush().unwrap();
    let input = read_line().trim().to_string();

    if cfg!(target_os = "windows") {
        let drive = input.replace(":", "").to_uppercase();
        let ps_info = format!(
            r#"
            $cd = Get-CimInstance Win32_CDROMDrive | Where-Object {{ $_.Drive -eq "{0}:" }}
            if ($cd) {{
                Write-Host "Gyártó / Modell:   " $cd.Name
                Write-Host "PNP Device ID:     " $cd.PNPDeviceID
            }}
            try {{
                $rec = New-Object -ComObject IMAPI2.MsftDiscRecorder2
                $dm = New-Object -ComObject IMAPI2.MsftDiscMaster2
                foreach ($id in $dm) {{
                    $rec.InitializeDiscRecorder($id)
                    if ($rec.VolumePathNames -match "{0}:") {{
                        Write-Host "Firmware verzió:   " $rec.ProductRevision
                    }}
                }}
            }} catch {{}}
            "#,
            drive
        );
        let out = Command::new("powershell").args(&["-NoProfile", "-Command", &ps_info]).output().unwrap();
        println!("{}", String::from_utf8_lossy(&out.stdout));
    } else {
        let out = Command::new("lsblk").args(&["-o", "NAME,MODEL,REV,VENDOR", &resolve_raw_device_path(&input)]).output();
        if let Ok(o) = out {
            println!("{}", String::from_utf8_lossy(&o.stdout));
        }
    }

    let raw_path = resolve_raw_device_path(&input);
    let mut device = match OpenOptions::new().read(true).open(&raw_path) {
        Ok(f) => f,
        Err(e) => {
            println!("HIBA a nyers eszköz megnyitásakor: {}", e);
            return;
        }
    };

    let test_sizes_kb = [64, 256, 512, 1024, 2048, 4096, 8192];
    let mut detected_cache_kb = 0;

    println!("Blokkméret | Cache Olvasási Sebesség | Értékelés");
    println!("{}", "-".repeat(55));
    for &kb in &test_sizes_kb {
        let mut buf = vec![0u8; kb * 1024];
        if device.seek(SeekFrom::Start(16 * SECTOR_SIZE as u64)).is_err() || device.read_exact(&mut buf).is_err() {
            println!("Nincs olvasható lemez a meghajtóban a Cache-teszthez.");
            return;
        }
        let _ = device.seek(SeekFrom::Start(16 * SECTOR_SIZE as u64));
        let start = Instant::now();
        if device.read_exact(&mut buf).is_ok() {
            let elapsed = start.elapsed().as_secs_f64();
            if elapsed > 0.0 {
                let speed_mb = (kb as f64 / 1024.0) / elapsed;
                let note = if speed_mb > 35.0 {
                    detected_cache_kb = kb;
                    "CACHE HIT (Belső pufferből)"
                } else {
                    "LEMEZ OLVASÁS (Puffer megtelt)"
                };
                println!("{:>6} KB  | {:>16.2} MB/s  | {}", kb, speed_mb, note);
            }
        }
    }
    println!("Becsült aktív olvasási puffer: ~{} KB", detected_cache_kb);
}

/// 6. MODUL: HDD / SSD / Flash Kártya & USB Port Sebesség és Cache Teszt
fn storage_and_usb_test_menu() {
    println!("\n--- HDD / SSD / FLASH & USB PORT SEBESSÉGMÉRŐ ---");

    if cfg!(target_os = "windows") {
        let ps_usb = r#"
            Get-CimInstance Win32_DiskDrive | ForEach-Object {
                $gb = [math]::Round($_.Size / 1GB, 2)
                Write-Host ("Index: {0} | Busz: {1} | Modell: {2} ({3} GB)" -f $_.Index, $_.InterfaceType, $_.Model, $gb)
            }
        "#;
        let out = Command::new("powershell").args(&["-NoProfile", "-Command", ps_usb]).output().unwrap();
        println!("{}", String::from_utf8_lossy(&out.stdout));
    } else {
        let out = Command::new("lsblk").args(&["-o", "NAME,TRAN,SIZE,MODEL,MOUNTPOINT"]).output().unwrap();
        println!("{}", String::from_utf8_lossy(&out.stdout));
    }

    print!("Add meg a tesztelendő könyvtárat / meghajtót (pl. E:\\ vagy /media/usb): ");
    io::stdout().flush().unwrap();
    let target_dir = read_line().trim().to_string();
    let sep = if target_dir.ends_with('\\') || target_dir.ends_with('/') { "" } else if cfg!(target_os = "windows") { "\\" } else { "/" };
    let test_file_path = format!("{}{}alltests_usb_storage_bench.tmp", target_dir, sep);

    println!("128 MB-os tesztcsomag írása (Valós fizikai sebesség + Cache teszt)...");
    let data = vec![0x5Au8; 1024 * 1024];

    let write_start = Instant::now();
    {
        let mut f = match File::create(&test_file_path) {
            Ok(file) => file,
            Err(e) => {
                println!("HIBA a tesztfájl létrehozásakor: {}", e);
                return;
            }
        };
        for _ in 0..128 {
            f.write_all(&data).unwrap();
        }
        f.sync_all().unwrap();
    }
    let write_sec = write_start.elapsed().as_secs_f64();

    let read_start = Instant::now();
    {
        let mut f = File::open(&test_file_path).unwrap();
        let mut rbuf = vec![0u8; 1024 * 1024];
        for _ in 0..128 {
            f.read_exact(&mut rbuf).unwrap();
        }
    }
    let read_sec = read_start.elapsed().as_secs_f64();
    let _ = fs::remove_file(&test_file_path);

    let write_mb_s = 128.0 / write_sec;
    let read_mb_s = 128.0 / read_sec;
    let usb_gen = if write_mb_s > 250.0 {
        "USB 3.1 / 3.2 / NVMe / SATA3 sebesség"
    } else if write_mb_s > 38.0 {
        "USB 3.0 (SuperSpeed) tartomány"
    } else {
        "USB 2.0 (HighSpeed) vagy lassú Flash memória tartomány"
    };

    println!("\n[EREDMÉNY] Írási sebesség (Cache flush): {:.2} MB/s", write_mb_s);
    println!("[EREDMÉNY] Olvasási sebesség:            {:.2} MB/s", read_mb_s);
    println!("[DIAGNÓZIS] Becsült busz/port besorolás: {}", usb_gen);
}

/// 7. MODUL: Bootolható Pendrive / HDD / SSD Készítő (Rufus-szerű + Auto Memtest86+ + Boot Menü)
fn bootable_usb_creator_menu() {
    println!("\n--- BOOTOLHATÓ PENDRIVE / HDD / SSD KÉSZÍTŐ (RUFUS MÓD) ---");
    println!("Ez a modul automatikusan letölti a legfrissebb Memtest86+ binárist,");
    println!("és felépít egy bővíthető Boot Menü struktúrát (boot/grub/grub.cfg) a célmeghajtóra.");

    print!("Add meg a cél meghajtó betűjelét vagy csatolási pontját (pl. E:\\ vagy /mnt/usb): ");
    io::stdout().flush().unwrap();
    let target = read_line().trim().to_string();
    let sep = if target.ends_with('\\') || target.ends_with('/') { "" } else if cfg!(target_os = "windows") { "\\" } else { "/" };

    let boot_dir = format!("{}{}boot", target, sep);
    let grub_dir = format!("{}{}grub", boot_dir, sep);
    let tools_dir = format!("{}{}tools", boot_dir, sep);

    if let Err(e) = fs::create_dir_all(&grub_dir).and_then(|_| fs::create_dir_all(&tools_dir)) {
        println!("HIBA a boot könyvtárstruktúra létrehozásakor: {}", e);
        return;
    }

    println!("[1/3] Legfrissebb Memtest86+ letöltése a hivatalos forrásból (memtest.org)...");
    let memtest_zip = format!("{}{}memtest86plus.zip", tools_dir, sep);
    let dl_url = "https://www.memtest.org/download/v7.20/mt86plus_7.20.binaries.zip";

    let dl_ok = if cfg!(target_os = "windows") {
        Command::new("powershell")
            .args(&[
                "-NoProfile",
                "-Command",
                &format!(
                    "Invoke-WebRequest -Uri '{}' -OutFile '{}'; Expand-Archive -Path '{}' -DestinationPath '{}' -Force",
                    dl_url, memtest_zip, memtest_zip, tools_dir
                ),
            ])
            .status()
            .map(|s| s.success())
            .unwrap_or(false)
    } else {
        Command::new("sh")
            .args(&[
                "-c",
                &format!("curl -L '{}' -o '{}' && unzip -o '{}' -d '{}'", dl_url, memtest_zip, memtest_zip, tools_dir),
            ])
            .status()
            .map(|s| s.success())
            .unwrap_or(false)
    };

    if dl_ok {
        println!("[OK] Memtest86+ sikeresen letöltve és kicsomagolva ide: {}", tools_dir);
    } else {
        println!("[FIGYELEM] Automatikus letöltés sikertelen (nincs internet vagy verzióváltás).");
        println!("A boot menü sablon ettől függetlenül elkészül!");
    }

    println!("[2/3] Bővíthető Boot Menü (grub.cfg) generálása...");
    let grub_cfg = r#"set timeout=15
set default=0

menuentry "1. Memtest86+ (RAM Memoria Diagnosztika - 64-bit EFI)" {
    linux /boot/tools/memtest64.efi
}

menuentry "2. Memtest86+ (RAM Memoria Diagnosztika - Legacy BIOS)" {
    linux /boot/tools/memtest64.bin
}

# --- KÉSŐBBI BŐVÍTÉSI HELYEK (Live Linux, Windows PE, Saját Teszt) ---
# menuentry "3. All Tests Live Diagnosztikai Rendszer (Hamarosan)" {
#     linux /boot/live/vmlinuz boot=live
#     initrd /boot/live/initrd.img
# }
"#;

    let grub_cfg_path = format!("{}{}grub.cfg", grub_dir, sep);
    fs::write(&grub_cfg_path, grub_cfg).expect("Nem sikerült megírni a grub.cfg fájlt!");

    println!("[3/3] Boot szekció inicializálása...");
    if cfg!(target_os = "linux") {
        println!("Linux alatt a GRUB telepítéséhez futtathatod: sudo grub-install --target=x86_64-efi --efi-directory={} --boot-directory={} --removable", target, boot_dir);
    } else {
        println!("Windows alatt a meghajtó FAT32 fájlrendszerrel és az /EFI/BOOT/BOOTX64.EFI + /boot/grub/grub.cfg struktúrával azonnal UEFI-bootolható!");
    }
    println!("[KÉSZ] Boot menü létrehozva: {}", grub_cfg_path);
}

/// 8. MODUL: Alaplap, BIOS, CPU, RAM és Hőmérséklet Szenzorok
fn motherboard_and_sensors_menu() {
    println!("\n--- ALAPLAP, BIOS, HARDVER ÉS SZENZOR LEKÉRDEZŐ ---");
    if cfg!(target_os = "windows") {
        let ps_hw = r#"
            $mb = Get-CimInstance Win32_BaseBoard
            $bios = Get-CimInstance Win32_BIOS
            Write-Host "Alaplap:     " $mb.Manufacturer $mb.Product
            Write-Host "BIOS verzió: " $bios.SMBIOSBIOSVersion
            $cpu = Get-CimInstance Win32_Processor
            foreach ($c in $cpu) { Write-Host "CPU:         " $c.Name "(" $c.NumberOfCores "mag /" $c.NumberOfLogicalProcessors "szál)" }
            $ram = Get-CimInstance Win32_PhysicalMemory
            foreach ($r in $ram) { Write-Host ("RAM Slot {0}: {1} GB @ {2} MHz" -f $r.DeviceLocator, [math]::Round($r.Capacity/1GB,2), $r.Speed) }
            try {
                $temps = Get-CimInstance -Namespace "root/wmi" -ClassName MSAcpi_ThermalZoneTemperature -ErrorAction Stop
                foreach ($t in $temps) { Write-Host ("Hőmérséklet ({0}): {1} °C" -f $t.InstanceName, [math]::Round(($t.CurrentTemperature/10)-273.15, 1)) }
            } catch { Write-Host "ACPI szenzor csak Rendszergazdaként vagy támogatott BIOS-szal érhető el." }
        "#;
        let out = Command::new("powershell").args(&["-NoProfile", "-Command", ps_hw]).output().unwrap();
        println!("{}", String::from_utf8_lossy(&out.stdout));
    } else {
        let out = Command::new("sh")
            .args(&["-c", "echo '=== CPU ==='; lscpu | grep -E 'Model name|CPU\\(s\\)|MHz'; echo '=== MEMORIA ==='; free -h; echo '=== SZENZOROK ==='; sensors 2>/dev/null || cat /sys/class/thermal/thermal_zone*/temp 2>/dev/null"])
            .output()
            .unwrap();
        println!("{}", String::from_utf8_lossy(&out.stdout));
    }
}

/// 9. MODUL: Kétoldali LAN Sebességmérő (Auto-Discovery) & Port / Tűzfal Diagnosztika
fn network_lan_and_firewall_menu() {
    println!("\n--- LAN HÁLÓZATI SEBESSÉGMÉRŐ (ODA-VISSZA) & TŰZFAL DIAGNOSZTIKA ---");
    println!("1. SZERVER MÓD (Várakozás a másik gépre + Automatikus hálózati hirdetés)");
    println!("2. KLIENS MÓD (Másik gép automatikus keresése LAN-on + Oda-Vissza sebességteszt)");
    println!("3. PORT & TŰZFAL / ÁTJÁRÓ ELLENŐRZŐ (SSH, HTTP, HTTPS, SMB, RDP, Egyedi)");
    print!("Válassz módot (1-3): ");
    io::stdout().flush().unwrap();

    match read_line().trim() {
        "1" => run_lan_server(),
        "2" => run_lan_client(),
        "3" => run_port_and_firewall_check(),
        _ => println!("Érvénytelen választás!"),
    }
}

fn run_lan_server() {
    println!("\n[SZERVER] Indítás a 0.0.0.0:{} porton...", BENCH_PORT);
    println!("[SZERVER] Automatikus felderítés (UDP {}) aktív. Nyomj Ctrl+C-t a leállításhoz.", DISCOVERY_PORT);

    // Háttérszál az UDP Broadcast felderítő kérések megválaszolására
    thread::spawn(|| {
        if let Ok(udp) = UdpSocket::bind(format!("0.0.0.0:{}", DISCOVERY_PORT)) {
            let mut buf = [0u8; 64];
            loop {
                if let Ok((len, src)) = udp.recv_from(&mut buf) {
                    if &buf[..len] == b"ALLTESTS_DISCOVER" {
                        let _ = udp.send_to(b"ALLTESTS_HERE", src);
                    }
                }
            }
        }
    });

    let listener = match TcpListener::bind(format!("0.0.0.0:{}", BENCH_PORT)) {
        Ok(l) => l,
        Err(e) => {
            println!("TŰZFAL / PORT HIBA: Nem sikerült lefoglalni a {} portot! ({})", BENCH_PORT, e);
            return;
        }
    };

    for stream in listener.incoming() {
        match stream {
            Ok(mut s) => {
                let peer = s.peer_addr().unwrap();
                println!("\n[KAPCSOLAT] Kliens csatlakozott: {}", peer);

                // 1. Fázis: Fogadás a klienstől (64 MB)
                let total_bytes: usize = 64 * 1024 * 1024;
                let mut buf = vec![0u8; 65536];
                let mut received = 0;
                let start_rx = Instant::now();
                while received < total_bytes {
                    match s.read(&mut buf) {
                        Ok(0) | Err(_) => break,
                        Ok(n) => received += n,
                    }
                }
                let rx_speed = (received as f64 / (1024.0 * 1024.0)) / start_rx.elapsed().as_secs_f64();
                println!("[SZERVER] Fogadva (Letöltés ide): {:.2} MB/s", rx_speed);

                // 2. Fázis: Visszaküldés a kliensnek (64 MB)
                let send_chunk = vec![0xEEu8; 65536];
                let mut sent = 0;
                let start_tx = Instant::now();
                while sent < total_bytes {
                    match s.write(&send_chunk) {
                        Ok(0) | Err(_) => break,
                        Ok(n) => sent += n,
                    }
                }
                let tx_speed = (sent as f64 / (1024.0 * 1024.0)) / start_tx.elapsed().as_secs_f64();
                println!("[SZERVER] Elküldve (Feltöltés innen): {:.2} MB/s", tx_speed);
                println!("[SZERVER] Oda-vissza mérés kész! Várakozás új kapcsolatra...");
            }
            Err(e) => println!("Kapcsolódási hiba: {}", e),
        }
    }
}

fn run_lan_client() {
    println!("\n[KLIENS] Másik All Tests gép keresése a helyi hálózaton (UDP Broadcast)...");
    let mut target_ip: Option<IpAddr> = None;

    if let Ok(udp) = UdpSocket::bind("0.0.0.0:0") {
        let _ = udp.set_broadcast(true);
        let _ = udp.set_read_timeout(Some(Duration::from_secs(2)));
        let _ = udp.send_to(b"ALLTESTS_DISCOVER", format!("255.255.255.255:{}", DISCOVERY_PORT));

        let mut buf = [0u8; 64];
        if let Ok((len, src)) = udp.recv_from(&mut buf) {
            if &buf[..len] == b"ALLTESTS_HERE" {
                println!("[TALÁLAT] Automatikusan megtalált szerver: {}", src.ip());
                target_ip = Some(src.ip());
            }
        }
    }

    let server_ip = match target_ip {
        Some(ip) => ip.to_string(),
        None => {
            println!("[FIGYELEM] Nem érkezett automatikus válasz (a tűzfal blokkolhatja az UDP {} portot).", DISCOVERY_PORT);
            print!("Add meg a másik gép IP címét kézzel (pl. 192.168.1.50): ");
            io::stdout().flush().unwrap();
            read_line().trim().to_string()
        }
    };

    let addr = format!("{}:{}", server_ip, BENCH_PORT);
    println!("Kapcsolódás a szerverhez: {} ...", addr);
    let ping_start = Instant::now();
    let mut stream = match TcpStream::connect_timeout(&addr.parse().unwrap(), Duration::from_secs(5)) {
        Ok(s) => s,
        Err(e) => {
            println!("\n[TŰZFAL / ÁTJÁRÓ HIBA] Sikertelen kapcsolódás a {} címhez!", addr);
            println!("Ok: A távoli tűzfal blokkolja a TCP {} portot, vagy nem fut a Szerver mód.", BENCH_PORT);
            println!("Rendszerüzenet: {}", e);
            return;
        }
    };
    let rtt_ms = ping_start.elapsed().as_secs_f64() * 1000.0;
    println!("[KAPCSOLÓDVA] TCP válaszidő (Latency): {:.2} ms", rtt_ms);

    let total_bytes: usize = 64 * 1024 * 1024;
    let chunk = vec![0xAAu8; 65536];

    // 1. Küldés (Upload)
    println!("1/2: Adat küldése a másik gépre (64 MB)...");
    let start_tx = Instant::now();
    let mut sent = 0;
    while sent < total_bytes {
        match stream.write(&chunk) {
            Ok(0) | Err(_) => break,
            Ok(n) => sent += n,
        }
    }
    let tx_mb_s = (sent as f64 / (1024.0 * 1024.0)) / start_tx.elapsed().as_secs_f64();

    // 2. Fogadás (Download)
    println!("2/2: Adat fogadása a másik gépről (64 MB)...");
    let mut rx_buf = vec![0u8; 65536];
    let start_rx = Instant::now();
    let mut received = 0;
    while received < total_bytes {
        match stream.read(&mut rx_buf) {
            Ok(0) | Err(_) => break,
            Ok(n) => received += n,
        }
    }
    let rx_mb_s = (received as f64 / (1024.0 * 1024.0)) / start_rx.elapsed().as_secs_f64();

    println!("\n================ LAN SEBESSÉG EREDMÉNY ================");
    println!("Célállomás:          {} (Késleltetés: {:.2} ms)", server_ip, rtt_ms);
    println!("Küldés (Kliens->Sz): {:.2} MB/s ({:.0} Mbps)", tx_mb_s, tx_mb_s * 8.0);
    println!("Fogadás (Sz->Kliens):{:.2} MB/s ({:.0} Mbps)", rx_mb_s, rx_mb_s * 8.0);
    println!("=======================================================");
}

fn run_port_and_firewall_check() {
    println!("\n--- PORT, PROTOKOLL & TŰZFAL / ÁTJÁRÓ DIAGNOSZTIKA ---");
    print!("Add meg a cél IP címet vagy domaint (pl. 192.168.1.1 vagy 8.8.8.8): ");
    io::stdout().flush().unwrap();
    let host = read_line().trim().to_string();

    let common_ports = [
        (21, "FTP"),
        (22, "SSH / SFTP"),
        (23, "Telnet"),
        (53, "DNS"),
        (80, "HTTP"),
        (443, "HTTPS"),
        (445, "SMB / Windows Fájlmegosztás"),
        (3389, "RDP / Távoli asztal"),
        (DISCOVERY_PORT, "AllTests UDP/TCP Discovery"),
        (BENCH_PORT, "AllTests SpeedBench"),
    ];

    println!("\nPortok vizsgálata a {} célponton (Tűzfal / Átjáró detektálás):", host);
    println!("{:<8} | {:<30} | {:<35}", "Port", "Szolgáltatás", "Állapot / Diagnózis");
    println!("{}", "-".repeat(78));

    for (port, name) in common_ports {
        let addr_str = format!("{}:{}", host, port);
        if let Ok(addr) = addr_str.parse::<SocketAddr>() {
            match TcpStream::connect_timeout(&addr, Duration::from_millis(800)) {
                Ok(_) => println!("{:<8} | {:<30} | [NYITVA] Elérhető", port, name),
                Err(e) => {
                    let diag = match e.kind() {
                        io::ErrorKind::TimedOut => "[BLOKKOLVA] Tűzfal eldobta (Timeout) vagy Átjáró hiba",
                        io::ErrorKind::ConnectionRefused => "[ZÁRVA] Elérhető a gép, de nincs futó szolgáltatás",
                        io::ErrorKind::NetworkUnreachable | io::ErrorKind::HostUnreachable => "[HÁLÓZATI HIBA] Átjáró / Routing nem elérhető",
                        _ => "[NEM ELÉRHETŐ] Tűzfal vagy kapcsolat hiba",
                    };
                    println!("{:<8} | {:<30} | {}", port, name, diag);
                }
            }
        }
    }
}

fn read_line() -> String {
    let mut input = String::new();
    io::stdin().read_line(&mut input).unwrap();
    input
}
