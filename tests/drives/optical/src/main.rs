use std::fs::{File, OpenOptions};
use std::io::{self, Read, Seek, SeekFrom, Write};
use std::process::Command;
use std::time::Instant;

// Szabványos optikai szektorméret (2048 byte)
const SECTOR_SIZE: usize = 2048;

// Enyhén túlírt lemezméretek szektorban megadva:
const CD_OVERBURN_SECTORS: u64 = 360_300;
const DVD_OVERBURN_SECTORS: u64 = 2_295_500;
const BD_OVERBURN_SECTORS: u64 = 12_219_800;

fn main() {
    loop {
        println!("\n========================================================");
        println!("   ALL TESTS - OPTIKAI MEGHAJTÓ TESZTELŐ v1.0 (RUST)");
        println!("========================================================");
        println!("1. Túlírt Teszt-Image + MD5 generálása (CD / DVD / BD)");
        println!("2. Teszt-Image kiírása lemezre (Beépített Windows író)");
        println!("3. Teljes Olvasási Sebesség + MD5 Integritás Teszt");
        println!("4. SPECIÁLIS: Lemez Boot-szekció (El Torito / MBR) olvasása");
        println!("0. Kilépés");
        println!("--------------------------------------------------------");
        print!("Válassz menüpontot: ");
        io::stdout().flush().unwrap();

        let choice = read_line().trim().to_string();

        match choice.as_str() {
            "1" => generate_test_image_menu(),
            "2" => burn_image_menu(),
            "3" => run_drive_test_menu(),
            "4" => read_boot_sector_menu(),
            "0" => break,
            _ => println!("Érvénytelen választás!"),
        }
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
    println!("Tipp: Az ismétlődő minta miatt a fájl ZIP-ben töredékére tömöríthető!");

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

/// 2. MODUL: Beépített egyszerűsített lemezíró (Windows IMAPIv2)
fn burn_image_menu() {
    println!("\n--- EGYSZERŰSÍTETT LEMEZÍRÓ (WINDOWS IMAPIv2) ---");
    print!("Add meg a kiírandó ISO fájl nevét (pl. CD_Overburn_Test.iso): ");
    io::stdout().flush().unwrap();
    let iso_path = read_line().trim().to_string();

    print!("Add meg az író meghajtó betűjelét (pl. D): ");
    io::stdout().flush().unwrap();
    let drive = read_line().trim().replace(":", "").to_uppercase();

    println!("Írás előkészítése a {}: meghajtóra...", drive);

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
        println!("Hiba történt az írás során:\n{}", String::from_utf8_lossy(&output.stderr));
    }
}

/// 3. MODUL: Teljes Sebességmérő + MD5 Ellenőrző
fn run_drive_test_menu() {
    println!("\n--- TELJES OLVASÁSI SEBESSÉG ÉS MD5 TESZT ---");
    print!("Add meg a tesztelendő optikai meghajtó betűjelét (pl. D): ");
    io::stdout().flush().unwrap();
    let drive = read_line().trim().replace(":", "").to_uppercase();
    let raw_path = format!(r"\\.\{}:", drive);

    print!("Add meg az elvárt MD5 hash-t (vagy nyomj Entert a csak sebességteszthez): ");
    io::stdout().flush().unwrap();
    let expected_md5 = read_line().trim().to_lowercase();

    println!("\nNyers eszköz megnyitása: {} ...", raw_path);
    let mut device = match OpenOptions::new().read(true).open(&raw_path) {
        Ok(f) => f,
        Err(e) => {
            println!("HIBA: Nem sikerült megnyitni a meghajtót! (Futtasd Rendszergazdaként!) Részletek: {}", e);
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

    println!("Olvasás indítása a legkülső szektorig...\n");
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
                    let graph = "#".repeat(bars);

                    println!(
                        "{:<12.1} | {:>6.2} MB/s  | {:<25} {}",
                        total_bytes as f64 / (1024.0 * 1024.0),
                        mb_per_sec,
                        graph,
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
    println!("Teljes idő:        {:.2} mp", total_time);
    println!("Átlag sebesség:    {:.2} MB/s (Min: {:.2} | Max: {:.2})", avg_speed, min_speed, max_speed);
    println!("Sebesség-esések:   {} alkalom (Puffer / Fejmozgatás / Karc)", speed_drops);
    println!("Olvasási hibák:    {} db", read_errors);
    println!("Számított MD5:     {}", calculated_md5);

    if !expected_md5.is_empty() {
        if calculated_md5 == expected_md5 {
            println!("MD5 ELLENŐRZÉS:    [SIKERES - BITPONTOS EGYEZÉS!]");
        } else {
            println!("MD5 ELLENŐRZÉS:    [HIBÁS! A lemez adatai sérültek vagy nem olvashatók végig!]");
        }
    }
    println!("========================================================");
}

/// 4. MODUL (SPECIÁLIS): Boot szekció közvetlen beolvasása és elemzése
fn read_boot_sector_menu() {
    println!("\n--- SPECIÁLIS: BOOT SZEKCIÓ ELEMZŐ ---");
    print!("Add meg a meghajtó betűjelét (pl. D): ");
    io::stdout().flush().unwrap();
    let drive = read_line().trim().replace(":", "").to_uppercase();
    let raw_path = format!(r"\\.\{}:", drive);

    let mut device = match OpenOptions::new().read(true).open(&raw_path) {
        Ok(f) => f,
        Err(e) => {
            println!("HIBA: Nyisd meg Rendszergazdaként! ({})", e);
            return;
        }
    };

    let mut boot_area = vec![0u8; 20 * SECTOR_SIZE];
    match device.read_exact(&mut boot_area) {
        Ok(_) => {
            let boot_md5 = format!("{:x}", md5::compute(&boot_area));
            println!("\n[OK] Boot tartomány (0-19. szektor) sikeresen beolvasva!");
            println!("Boot szekció MD5 hash: {}", boot_md5);

            // MBR Boot szignatúra (0. szektor vége: 510. és 511. bájt = 0x55 0xAA)
            let has_mbr_sig = boot_area[510] == 0x55 && boot_area[511] == 0xAA;
            println!("MBR Boot szignatúra (55 AA): {}", if has_mbr_sig { "IGEN" } else { "NEM" });

            let s16 = 16 * SECTOR_SIZE;
            let is_iso9660 = &boot_area[s16 + 1..s16 + 6] == b"CD001";
            println!("ISO9660 fájlrendszer (CD001): {}", if is_iso9660 { "IGEN" } else { "NEM" });

            let s17 = 17 * SECTOR_SIZE;
            let is_el_torito = boot_area[s17] == 0
                && &boot_area[s17 + 7..s17 + 30] == b"EL TORITO SPECIFICATION";
            println!("El Torito Boot Record:       {}", if is_el_torito { "IGEN (Bootolható lemez!)" } else { "NEM található" });

            if is_el_torito {
                let catalog_sector = u32::from_le_bytes([
                    boot_area[s17 + 0x47],
                    boot_area[s17 + 0x48],
                    boot_area[s17 + 0x49],
                    boot_area[s17 + 0x4A],
                ]);
                println!("Boot Katalógus szektor címe: {}", catalog_sector);
            }

            println!("\n17. szektor (Boot Record) fejléc előnézet:");
            for chunk in boot_area[s17..s17 + 64].chunks(16) {
                for b in chunk {
                    print!("{:02X} ", b);
                }
                print!(" | ");
                for b in chunk {
                    let c = if b.is_ascii_graphic() || *b == b' ' { *b as char } else { '.' };
                    print!("{}", c);
                }
                println!();
            }
        }
        Err(e) => {
            println!("HIBA a Boot szekció olvasásakor! A lemez nem bootolható vagy sérült a belső sáv! ({})", e);
        }
    }
}

fn read_line() -> String {
    let mut input = String::new();
    io::stdin().read_line(&mut input).unwrap();
    input
}
