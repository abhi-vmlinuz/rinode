mod cli;
mod config;
mod db;
mod exclusion_cli;
mod hasher;
mod init;
pub mod preview;
mod restore;
pub mod safety;
mod syscalls;
mod theme;
mod tui;
mod vault;

use clap::Parser;
use cli::{Cli, Commands};
use comfy_table::modifiers::UTF8_ROUND_CORNERS;
use comfy_table::presets::UTF8_FULL;
use comfy_table::{Cell, Color, Row, Table};
use config::Config;
use db::Db;
use restore::restore_by_id_or_name;
use std::fs;
use std::io::IsTerminal;
use vault::VaultManager;

pub fn format_bytes(bytes: u64) -> String {
    const KB: u64 = 1024;
    const MB: u64 = KB * 1024;
    const GB: u64 = MB * 1024;

    if bytes >= GB {
        format!("{:.2} GB", bytes as f64 / GB as f64)
    } else if bytes >= MB {
        format!("{:.2} MB", bytes as f64 / MB as f64)
    } else if bytes >= KB {
        format!("{:.1} KB", bytes as f64 / KB as f64)
    } else {
        format!("{} B", bytes)
    }
}

pub fn format_display_path(original_path: &str, max_refs: usize) -> String {
    let home = crate::config::home_dir();
    let path = std::path::Path::new(original_path);

    let (is_home, rel_path) = if let Some(h) = &home {
        if let Ok(rel) = path.strip_prefix(h) {
            (true, rel)
        } else {
            (false, path)
        }
    } else {
        (false, path)
    };

    let mut parts: Vec<&str> = Vec::new();
    for comp in rel_path.components() {
        if let std::path::Component::Normal(s) = comp {
            if let Some(s_str) = s.to_str() {
                parts.push(s_str);
            }
        }
    }

    if parts.is_empty() {
        return if is_home { "~".to_string() } else { original_path.to_string() };
    }

    // Directory parts (excluding filename at the end)
    let dir_parts = if parts.len() > 1 {
        &parts[..parts.len() - 1]
    } else {
        &parts[..0]
    };

    if dir_parts.is_empty() {
        return if is_home { "~".to_string() } else { "/".to_string() };
    }

    let prefix = if is_home { "~" } else { "" };

    if dir_parts.len() <= max_refs {
        format!("{}/{}", prefix, dir_parts.join("/"))
    } else {
        format!("{}/{}/...", prefix, dir_parts[..max_refs].join("/"))
    }
}

pub fn format_display_name(filename: &str, max_len: usize) -> String {
    if filename.chars().count() <= max_len {
        return filename.to_string();
    }

    let path = std::path::Path::new(filename);
    if let (Some(stem), Some(ext)) = (path.file_stem().and_then(|s| s.to_str()), path.extension().and_then(|e| e.to_str())) {
        if !ext.is_empty() && ext.len() <= 6 && max_len > ext.len() + 4 {
            let stem_budget = max_len.saturating_sub(ext.len() + 3);
            let stem_prefix: String = stem.chars().take(stem_budget).collect();
            return format!("{}...{}", stem_prefix, ext);
        }
    }

    let prefix: String = filename.chars().take(max_len.saturating_sub(3)).collect();
    format!("{}...", prefix)
}

fn enforce_retention(db: &Db, config: &Config, protect_ids: &[i64]) {
    // Finding 5: opportunistic auto-retention. `rm` triggers a <1ms indexed
    // expired-query plus quota check, so storage never grows unbounded when
    // users forget manual `purge`. Retention 14d default; quota 20GiB default.
    if let Ok(expired) = db.get_expired(config.storage.retention_days) {
        for e in expired {
            let _ = db.purge_entry(&e);
        }
    }
    let max = config.storage.max_storage_bytes;
    if max == 0 {
        return; // unlimited
    }
    let Ok(total) = db.total_preserved_bytes() else {
        return;
    };
    if total <= max {
        return;
    }
    let Ok(mut oldest) = db.list_preserved_oldest() else {
        return;
    };
    // Oldest-first, but never auto-purge files created in this same invocation.
    let mut running = total;
    for e in oldest.drain(..) {
        if running <= max {
            break;
        }
        if protect_ids.contains(&e.id) {
            continue;
        }
        running = running.saturating_sub(e.file_size);
        let _ = db.purge_entry(&e);
    }
}

fn is_crossing_fs(dir: &std::path::Path, root_dev: (u32, u32)) -> bool {
    if let Ok(entries) = fs::read_dir(dir) {
        for entry in entries.flatten() {
            let p = entry.path();
            if let Ok(st) = syscalls::statx_path(&p) {
                if (st.dev_major, st.dev_minor) != root_dev {
                    return true;
                }
                if st.is_dir && is_crossing_fs(&p, root_dev) {
                    return true;
                }
            }
        }
    }
    false
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let args = Cli::parse();
    let mut config = Config::load();
    // Default to interactive TUI if no subcommand is passed
    let command = args.command.unwrap_or(Commands::Tui);

    if let Commands::Init {
        shell,
        alias,
        alias_rm,
        inject,
        yes,
        remove,
    } = command
    {
        if remove {
            if let Err(e) = init::remove_injected() {
                eprintln!("rinode: remove init error: {}", e);
                std::process::exit(1);
            }
        } else if inject {
            if let Err(e) = init::inject_interactive(shell.as_deref(), &alias, alias_rm, yes) {
                eprintln!("rinode: inject error: {}", e);
                std::process::exit(1);
            }
        } else {
            match init::generate_init(shell.as_deref(), &alias, alias_rm) {
                Ok(script) => print!("{}", script),
                Err(e) => {
                    eprintln!("rinode: init error: {}", e);
                    std::process::exit(1);
                }
            }
        }
        return Ok(());
    }

    if let Commands::Exclude {
        pattern,
        list,
        test,
        remove,
    } = command
    {
        exclusion_cli::handle_exclude_command(&mut config, pattern, list, test, remove);
        return Ok(());
    }

    let db = Db::open_default()?;

    // Backfill real sizes for directories stored prior to recursive measurement
    db.backfill_directory_sizes();

    match command {
        Commands::Tui => {
            tui::run_tui(&db, &config)?;
        }

        Commands::Rm {
            paths,
            permanent,
            force,
            allow_protected,
            no_preserve_root,
            preserve_root,
            recursive,
            verbose,
            interactive,
            interactive_once,
            one_file_system,
            dir,
        } => {
            let effective_no_preserve_root = if no_preserve_root {
                true
            } else if preserve_root {
                false
            } else {
                !config.safety.preserve_root
            };

            let is_term = std::io::stdin().is_terminal();

            let safety_flags = safety::SafetyFlags {
                is_interactive: is_term,
                allow_protected,
                no_preserve_root: effective_no_preserve_root,
                force,
                permanent,
                verbose,
            };

            // Deleting a file that is already a stored vault entry is a purge, not
            // another vaulting operation. Partition those targets out before the
            // safety tier check so a legitimate vault cleanup never re-vaults itself.
            let mut vault_purge_targets: Vec<(std::path::PathBuf, db::EntryRecord)> = Vec::new();
            let mut paths_to_delete: Vec<std::path::PathBuf> = Vec::new();
            for path in &paths {
                let matched = safety::absolute_lexical(path)
                    .ok()
                    .and_then(|norm| db.find_by_vault_path(&norm).ok().flatten().map(|entry| (norm, entry)));
                if let Some(target) = matched {
                    vault_purge_targets.push(target);
                } else {
                    paths_to_delete.push(path.clone());
                }
            }

            let mut verdicts = Vec::new();
            let mut resolved_paths = Vec::new();
            let mut has_resolution_error = false;

            for path in &paths_to_delete {
                match safety::resolve_checked(path, &config) {
                    Ok(verdict) => {
                        resolved_paths.push(verdict.raw_path.clone());
                        verdicts.push(verdict);
                    }
                    Err(e) => {
                        eprintln!("rinode: cannot remove '{}': {}", path.display(), e);
                        has_resolution_error = true;
                    }
                }
            }

            if has_resolution_error && verdicts.is_empty() && vault_purge_targets.is_empty() {
                std::process::exit(1);
            }

            if let Err(e) = safety::verify_safety(&verdicts, &safety_flags, &config, Some(&db)) {
                eprintln!("rinode: {}", e);
                std::process::exit(1);
            }

            // GNU rm -I: prompt once if removing more than 3 files or removing recursively
            let total_targets = resolved_paths.len() + vault_purge_targets.len();
            if interactive_once && !interactive && is_term && (total_targets > 3 || recursive) {
                use std::io::Write;
                eprint!(
                    "rinode: remove {} argument(s) (recursive: {})? [y/N]: ",
                    total_targets,
                    recursive
                );
                std::io::stderr().flush().ok();
                let mut resp = String::new();
                if std::io::stdin().read_line(&mut resp).is_err() || !resp.trim().eq_ignore_ascii_case("y") {
                    eprintln!("rinode: operation cancelled.");
                    std::process::exit(0);
                }
            }

            let vault = VaultManager::new(config.clone());
            let mut preserved_count = 0;
            let mut permanent_count = 0;
            let mut excluded_count = 0;
            let mut new_ids: Vec<i64> = Vec::new();
            let mut has_removal_error = false;

            // Delete stored vault entries by purging them in place (never re-vault).
            for (path, entry) in &vault_purge_targets {
                if !path.exists() && !path.is_symlink() {
                    if !force {
                        eprintln!("rinode: cannot remove '{}': No such file or directory", path.display());
                        has_removal_error = true;
                    }
                    continue;
                }

                let is_directory = match fs::symlink_metadata(path) {
                    Ok(m) => m.is_dir(),
                    Err(_) => false,
                };

                if is_directory && !recursive {
                    if dir {
                        let is_empty = match fs::read_dir(path) {
                            Ok(mut entries) => entries.next().is_none(),
                            Err(e) => {
                                eprintln!("rinode: cannot remove '{}': {}", path.display(), e);
                                has_removal_error = true;
                                continue;
                            }
                        };
                        if !is_empty {
                            eprintln!("rinode: cannot remove '{}': Directory not empty", path.display());
                            has_removal_error = true;
                            continue;
                        }
                    } else {
                        eprintln!("rinode: cannot remove '{}': Is a directory", path.display());
                        has_removal_error = true;
                        continue;
                    }
                }

                if interactive && is_term {
                    use std::io::Write;
                    let kind = if is_directory { "directory" } else { "file" };
                    eprint!("rinode: remove {} '{}'? [y/N]: ", kind, path.display());
                    std::io::stderr().flush().ok();
                    let mut resp = String::new();
                    if std::io::stdin().read_line(&mut resp).is_err() || !resp.trim().eq_ignore_ascii_case("y") {
                        continue;
                    }
                }

                if verbose {
                    println!("rinode: purging stored entry '{}'", path.display());
                }

                match db.purge_entry(entry) {
                    Ok(_) => {
                        println!("Purged [{}] '{}' from storage.", entry.id, entry.filename);
                    }
                    Err(e) => {
                        eprintln!("rinode: failed to remove '{}': {}", path.display(), e);
                        has_removal_error = true;
                    }
                }
            }

            for path in resolved_paths {
                if !path.exists() && !path.is_symlink() {
                    if !force {
                        eprintln!("rinode: cannot remove '{}': No such file or directory", path.display());
                        has_removal_error = true;
                    }
                    continue;
                }

                let is_directory = match fs::symlink_metadata(&path) {
                    Ok(m) => m.is_dir(),
                    Err(_) => false,
                };

                if is_directory && !recursive {
                    if dir {
                        let is_empty = match fs::read_dir(&path) {
                            Ok(mut entries) => entries.next().is_none(),
                            Err(e) => {
                                eprintln!("rinode: cannot remove '{}': {}", path.display(), e);
                                has_removal_error = true;
                                continue;
                            }
                        };
                        if !is_empty {
                            eprintln!("rinode: cannot remove '{}': Directory not empty", path.display());
                            has_removal_error = true;
                            continue;
                        }
                    } else {
                        eprintln!("rinode: cannot remove '{}': Is a directory", path.display());
                        has_removal_error = true;
                        continue;
                    }
                }

                if one_file_system && is_directory {
                    if let Ok(st) = syscalls::statx_path(&path) {
                        let root_dev = (st.dev_major, st.dev_minor);
                        if is_crossing_fs(&path, root_dev) {
                            eprintln!("rinode: skipping '{}': crosses filesystem boundary (--one-file-system)", path.display());
                            has_removal_error = true;
                            continue;
                        }
                    }
                }

                if interactive && is_term {
                    use std::io::Write;
                    let kind = if is_directory { "directory" } else { "file" };
                    eprint!("rinode: remove {} '{}'? [y/N]: ", kind, path.display());
                    std::io::stderr().flush().ok();
                    let mut resp = String::new();
                    if std::io::stdin().read_line(&mut resp).is_err() || !resp.trim().eq_ignore_ascii_case("y") {
                        continue;
                    }
                }

                if verbose {
                    if permanent {
                        println!("rinode: removing '{}' permanently", path.display());
                    } else {
                        println!("rinode: preserving '{}'", path.display());
                    }
                }

                match vault.preserve(&path, &db, permanent) {
                    Ok(Some(entry)) => {
                        if entry.status == "PURGED" {
                            permanent_count += 1;
                            println!(
                                "Deleted [{}] '{}' permanently (inode: {}, size: {})",
                                entry.id,
                                entry.filename,
                                entry.inode_no,
                                format_bytes(entry.file_size)
                            );
                        } else {
                            preserved_count += 1;
                            new_ids.push(entry.id);
                            println!(
                                "Deleted [{}] '{}' (inode: {}, size: {})",
                                entry.id,
                                entry.filename,
                                entry.inode_no,
                                format_bytes(entry.file_size)
                            );
                        }
                    }
                    Ok(None) => {
                        excluded_count += 1;
                        println!("Excluded by config: '{}'", path.display());
                    }
                    Err(e) => {
                        eprintln!("rinode: failed to remove '{}': {}", path.display(), e);
                        has_removal_error = true;
                    }
                }
            }

            if preserved_count > 0 {
                if permanent_count > 0 || excluded_count > 0 {
                    let mut details = Vec::new();
                    if permanent_count > 0 {
                        details.push(format!("{} permanently", permanent_count));
                    }
                    if excluded_count > 0 {
                        details.push(format!("{} excluded", excluded_count));
                    }
                    println!(
                        "Deleted {} item(s) ({}). Run 'rinode ls' or 'rinode restore <id>' to undo.",
                        preserved_count + permanent_count,
                        details.join(", ")
                    );
                } else {
                    println!(
                        "Deleted {} item(s). Run 'rinode ls' or 'rinode restore <id>' to undo.",
                        preserved_count
                    );
                }
            } else if permanent_count > 0 {
                if excluded_count > 0 {
                    println!(
                        "Deleted {} item(s) permanently ({} excluded, tracked in history).",
                        permanent_count, excluded_count
                    );
                } else {
                    println!(
                        "Deleted {} item(s) permanently (tracked in history).",
                        permanent_count
                    );
                }
            } else if excluded_count > 0 {
                println!("Deleted 0 item(s) ({} excluded).", excluded_count);
            }
            // Opportunistic auto-retention + quota (never purges this run's files)
            enforce_retention(&db, &config, &new_ids);

            if has_resolution_error || has_removal_error {
                std::process::exit(1);
            }
        }

        Commands::Ls { limit, all, ids } => {
            let entries = if all {
                db.list_all(Some(limit))?
            } else {
                db.list_active(Some(limit))?
            };

            if ids {
                for entry in entries {
                    println!("{}\t{}", entry.id, entry.filename);
                }
                return Ok(());
            }

            if entries.is_empty() {
                println!("No deleted files found.");
                return Ok(());
            }

            let term_width = crossterm::terminal::size().ok().map(|(w, _)| w as usize);
            let (max_refs, max_name_len) = match term_width {
                Some(w) if w >= 135 => (2, 36),
                Some(w) if w >= 115 => (2, 28),
                Some(w) if w >= 100 => (1, if all { 20 } else { 24 }),
                Some(w) if w >= 80 => (1, if all { 15 } else { 18 }),
                Some(w) => (1, 14.max(w.saturating_sub(if all { 80 } else { 68 }))),
                None => (2, 26),
            };

            let mut table = Table::new();
            table
                .load_preset(UTF8_FULL)
                .apply_modifier(UTF8_ROUND_CORNERS);

            let mut headers = vec![
                Cell::new("ID").fg(Color::Cyan),
                Cell::new("Name").fg(Color::Green),
                Cell::new("Size").fg(Color::Yellow),
                Cell::new("Deleted At").fg(Color::Magenta),
                Cell::new("Inode").fg(Color::Blue),
            ];
            if all {
                headers.push(Cell::new("Status").fg(Color::White));
            }
            headers.push(Cell::new("Original Path"));
            table.set_header(headers);

            for entry in entries {
                let formatted_date = entry.deleted_at.with_timezone(&chrono::Local).format("%Y-%m-%d %H:%M:%S").to_string();
                let display_size = if entry.link_type == "SYMLINK" {
                    "<SYMLINK>".to_string()
                } else {
                    format_bytes(entry.file_size)
                };

                let filename_display = if entry.is_directory && !entry.filename.ends_with('/') {
                    format!("{}/", entry.filename)
                } else {
                    entry.filename.clone()
                };
                let display_name = format_display_name(&filename_display, max_name_len);
                let display_path = format_display_path(&entry.original_path, max_refs);

                let mut row_cells = vec![
                    Cell::new(entry.id.to_string()).fg(Color::Cyan),
                    Cell::new(display_name).fg(Color::Green),
                    Cell::new(display_size).fg(Color::Yellow),
                    Cell::new(formatted_date),
                    Cell::new(entry.inode_no.to_string()),
                ];
                if all {
                    let status_cell = match entry.status.as_str() {
                        "PRESERVED" => Cell::new("DELETED").fg(Color::Green),
                        "RESTORED" => Cell::new("RESTORED").fg(Color::Cyan),
                        "PURGED" => Cell::new("PURGED").fg(Color::Red),
                        "EXCLUDED" => Cell::new("EXCLUDED").fg(Color::Yellow),
                        "MISSING" => Cell::new("MISSING").fg(Color::Yellow),
                        _ => Cell::new(&entry.status),
                    };
                    row_cells.push(status_cell);
                }
                row_cells.push(Cell::new(display_path));
                table.add_row(Row::from(row_cells));
            }

            println!("{table}");
        }

        Commands::Restore {
            target,
            keep_vault,
            force,
        } => {
            match restore_by_id_or_name(&db, &target, keep_vault, force) {
                Ok(entry) => {
                    println!(
                        "Restored [{}] '{}' to '{}'",
                        entry.id, entry.filename, entry.original_path
                    );
                    if keep_vault {
                        println!("Retained snapshot copy in storage.");
                    }
                }
                Err(e) => {
                    eprintln!("rinode: restore failed: {}", e);
                    std::process::exit(1);
                }
            }
        }

        Commands::Inspect { id } => {
            match db.get_by_id(id)? {
                Some(entry) => {
                    println!("Inode Metadata for Entry #{}", entry.id);
                    println!("-----------------------------------------");
                    println!("  Filename:          {}", entry.filename);
                    println!("  Original Path:     {}", entry.original_path);
                    println!("  Inode Number:      {}", entry.inode_no);
                    println!("  Mount/Device:      {}:{} (mnt_id: {})", entry.dev_major, entry.dev_minor, entry.mnt_id);
                    println!("  File Size:         {} ({} bytes)", format_bytes(entry.file_size), entry.file_size);
                    println!("  Permissions (Oct): {:04o}", entry.mode);
                    println!("  Owner UID / GID:   {} / {}", entry.uid, entry.gid);
                    println!("  Link / Move Type:  {}", entry.link_type);
                    let display_status = if entry.status == "PRESERVED" {
                        if Db::storage_available(&entry) {
                            "DELETED"
                        } else {
                            "MISSING (storage file not found)"
                        }
                    } else {
                        &entry.status
                    };
                    println!("  Status:            {}", display_status);
                    println!("  Deleted At:        {}", entry.deleted_at.with_timezone(&chrono::Local).format("%Y-%m-%d %H:%M:%S %z"));
                    if let Some(restored_at) = entry.restored_at {
                        println!("  Restored At:       {}", restored_at.with_timezone(&chrono::Local).format("%Y-%m-%d %H:%M:%S %z"));
                    }
                    if let Some(purged_at) = entry.purged_at {
                        println!("  Purged At:         {}", purged_at.with_timezone(&chrono::Local).format("%Y-%m-%d %H:%M:%S %z"));
                    }
                    if let Some(target) = entry.symlink_target {
                        println!("  Symlink Target:    {}", target);
                    }
                    if let Some(fp) = entry.quick_fingerprint {
                        println!("  Fast Fingerprint:  {}", fp);
                    }
                    let vault_loc = if entry.status == "EXCLUDED" {
                        "(none - excluded by rule)"
                    } else if entry.status == "PURGED" && entry.vault_path.is_empty() {
                        "(none - permanently unlinked)"
                    } else if entry.vault_path.is_empty() {
                        "(none)"
                    } else {
                        &entry.vault_path
                    };
                    println!("  Storage Location:  {}", vault_loc);
                }
                None => {
                    eprintln!("rinode: no entry found with ID {}", id);
                    std::process::exit(1);
                }
            }
        }

        Commands::Purge {
            targets,
            days,
            all,
            force,
        } => {
            if !targets.is_empty() {
                let mut purged_count = 0;
                let mut had_error = false;

                for target in &targets {
                    let entry_opt = if let Ok(id) = target.parse::<i64>() {
                        db.get_by_id(id)?
                    } else {
                        let matches = db.find_by_filename(target)?;
                        matches
                            .iter()
                            .find(|e| e.status == "PRESERVED")
                            .cloned()
                            .or_else(|| matches.into_iter().next())
                    };

                    match entry_opt {
                        Some(entry) => {
                            if entry.status == "PURGED" {
                                if !force {
                                    eprintln!("rinode: entry [{}] '{}' is already purged.", entry.id, entry.filename);
                                }
                                continue;
                            }
                            if entry.status == "EXCLUDED" {
                                if !force {
                                    eprintln!("rinode: entry [{}] was excluded and never stored in storage.", entry.id);
                                    had_error = true;
                                }
                                continue;
                            }
                            if entry.status == "RESTORED" {
                                let disk_path = db::resolve_storage_path(&entry.vault_path);
                                if disk_path.is_none() {
                                    if !force {
                                        eprintln!("rinode: entry [{}] '{}' was already restored and is not in storage.", entry.id, entry.filename);
                                        had_error = true;
                                    }
                                    continue;
                                }
                            }
                            match db.purge_entry(&entry) {
                                Ok(_) => {
                                    println!("Purged [{}] '{}' from storage.", entry.id, entry.filename);
                                    purged_count += 1;
                                }
                                Err(e) => {
                                    eprintln!("rinode: failed to purge [{}] '{}': {}", entry.id, entry.filename, e);
                                    had_error = true;
                                }
                            }
                        }
                        None => {
                            if !force {
                                eprintln!("rinode: no entry found matching '{}'", target);
                                had_error = true;
                            }
                        }
                    }
                }

                if had_error && !force && purged_count == 0 {
                    std::process::exit(1);
                }
            } else {
                let retention_days = if all {
                    0
                } else {
                    days.unwrap_or(config.storage.retention_days)
                };

                let expired = db.get_expired(retention_days)?;
                let mut purged_count = 0;

                for entry in expired {
                    if db.purge_entry(&entry).is_ok() {
                        purged_count += 1;
                    }
                }

                println!("Purged {} expired file(s) from storage.", purged_count);
            }
        }

        Commands::Init { .. } | Commands::Exclude { .. } => unreachable!(),
    }

    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_format_display_name_short() {
        assert_eq!(format_display_name("file.txt", 20), "file.txt");
        assert_eq!(format_display_name("exact_length.txt", 16), "exact_length.txt");
    }

    #[test]
    fn test_format_display_name_with_extension() {
        let long_name = "sample_very_long_document_title_for_testing.docx";
        let formatted = format_display_name(long_name, 26);
        assert_eq!(formatted, "sample_very_long_do...docx");
        assert_eq!(formatted.chars().count(), 26);
        assert!(formatted.ends_with(".docx"));
    }

    #[test]
    fn test_format_display_name_no_extension() {
        let long_dir = "very_long_directory_name_without_extension";
        let formatted = format_display_name(long_dir, 20);
        assert_eq!(formatted, "very_long_directo...");
        assert_eq!(formatted.chars().count(), 20);
    }

    #[test]
    fn test_format_display_name_hidden_file() {
        let swp = ".sample_notes_file_data.txt.swp";
        let formatted = format_display_name(swp, 20);
        assert_eq!(formatted, ".sample_notes_...swp");
        assert_eq!(formatted.chars().count(), 20);
    }
}
