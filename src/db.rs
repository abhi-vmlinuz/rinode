use chrono::{DateTime, Utc};
use rusqlite::{params, Connection, Result};
use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};

pub const SELECT_COLS: &str = "id, dev_major, dev_minor, mnt_id, inode_no, original_path, filename, \
    file_size, mode, uid, gid, quick_fingerprint, vault_path, deleted_at, status, \
    is_directory, symlink_target, link_type, restored_at, purged_at";

#[derive(Debug, Clone)]
pub struct NewEntry {
    pub dev_major: u32,
    pub dev_minor: u32,
    pub mnt_id: u64,
    pub inode_no: u64,
    pub original_path: String,
    pub filename: String,
    pub file_size: u64,
    pub mode: u16,
    pub uid: u32,
    pub gid: u32,
    pub quick_fingerprint: Option<String>,
    pub vault_path: String,
    pub deleted_at: DateTime<Utc>,
    pub status: String,
    pub is_directory: bool,
    pub symlink_target: Option<String>,
    pub link_type: String,
}

#[derive(Debug, Clone)]
pub struct SafetyAuditRecord {
    pub timestamp: String,
    pub uid: u32,
    pub euid: u32,
    pub pid: u32,
    pub ppid: u32,
    pub cwd: String,
    pub canonical_path: String,
    pub tier: String,
    pub flags: String,
    pub result: String,
}

#[derive(Debug, Clone)]
pub struct EntryRecord {
    pub id: i64,
    pub dev_major: u32,
    pub dev_minor: u32,
    pub mnt_id: u64,
    pub inode_no: u64,
    pub original_path: String,
    pub filename: String,
    pub file_size: u64,
    pub mode: u16,
    pub uid: u32,
    pub gid: u32,
    pub quick_fingerprint: Option<String>,
    pub vault_path: String,
    pub deleted_at: DateTime<Utc>,
    pub status: String,
    pub is_directory: bool,
    pub symlink_target: Option<String>,
    pub link_type: String,
    pub restored_at: Option<DateTime<Utc>>,
    pub purged_at: Option<DateTime<Utc>>,
}

/// Resolves the storage path on disk, automatically handling legacy path translations if needed
pub fn resolve_storage_path(recorded_path: &str) -> Option<PathBuf> {
    let p = Path::new(recorded_path);
    if p.exists() {
        return Some(p.to_path_buf());
    }

    let candidates = [
        recorded_path.replace("/recent-inode/vault/", "/rinode/storage/"),
        recorded_path.replace("/recent-inode/", "/rinode/"),
        recorded_path.replace("/.rinode-vault/", "/.rinode-storage/"),
        recorded_path.replace("/rinode/storage/", "/recent-inode/vault/"),
        recorded_path.replace("/.rinode-storage/", "/.rinode-vault/"),
    ];

    for candidate in candidates {
        let cand_path = PathBuf::from(candidate);
        if cand_path.exists() {
            return Some(cand_path);
        }
    }

    None
}

pub struct Db {
    conn: Connection,
}

impl Db {
    pub fn open_default() -> Result<Self> {
        let base_data_dir = crate::config::base_data_dir();
        Self::migrate_legacy_storage(&base_data_dir);

        let db_dir = base_data_dir.join("rinode");
        fs::create_dir_all(&db_dir).ok();
        let db_path = db_dir.join("rinode.db");
        Self::open(&db_path)
    }

    pub fn migrate_legacy_storage(base_data_dir: &Path) {
        let legacy_dir = base_data_dir.join("recent-inode");
        let new_dir = base_data_dir.join("rinode");

        if legacy_dir.exists() {
            if !new_dir.exists() {
                let _ = fs::rename(&legacy_dir, &new_dir);
            } else {
                let legacy_db = legacy_dir.join("rinode.db");
                let new_db = new_dir.join("rinode.db");
                if legacy_db.exists() && !new_db.exists() {
                    let _ = fs::rename(&legacy_db, &new_db);
                }

                let legacy_vault = legacy_dir.join("vault");
                let new_storage = new_dir.join("storage");
                if legacy_vault.exists() {
                    let _ = fs::create_dir_all(&new_storage);
                    if let Ok(entries) = fs::read_dir(&legacy_vault) {
                        for entry in entries.flatten() {
                            let dest = new_storage.join(entry.file_name());
                            let _ = fs::rename(entry.path(), dest);
                        }
                    }
                    let _ = fs::remove_dir(&legacy_vault);
                }
                let _ = fs::remove_dir(&legacy_dir);
            }
        }

        if new_dir.exists() {
            let legacy_vault = new_dir.join("vault");
            let new_storage = new_dir.join("storage");
            if legacy_vault.exists() {
                if !new_storage.exists() {
                    let _ = fs::rename(&legacy_vault, &new_storage);
                } else {
                    let _ = fs::create_dir_all(&new_storage);
                    if let Ok(entries) = fs::read_dir(&legacy_vault) {
                        for entry in entries.flatten() {
                            let dest = new_storage.join(entry.file_name());
                            let _ = fs::rename(entry.path(), dest);
                        }
                    }
                    let _ = fs::remove_dir(&legacy_vault);
                }
            }
        }
    }

    pub fn open(db_path: &Path) -> Result<Self> {
        if let Some(parent) = db_path.parent() {
            fs::create_dir_all(parent).ok();
        }

        let conn = Connection::open(db_path)?;

        // Enable Write-Ahead Logging (WAL) mode for concurrency and speed
        conn.pragma_update(None, "journal_mode", "WAL")?;
        conn.pragma_update(None, "synchronous", "NORMAL")?;

        let version: i32 = conn.query_row("PRAGMA user_version", [], |row| row.get(0)).unwrap_or(0);
        let db = Db { conn };
        db.create_tables()?;
        if version == 0 {
            db.migrate_legacy_db_paths().ok();
            let _ = db.conn.execute_batch("PRAGMA user_version = 1;");
        }
        db.reconcile_pending_entries().ok();
        Ok(db)
    }

    pub fn reconcile_pending_entries(&self) -> Result<()> {
        let mut stmt = self.conn.prepare("SELECT id, vault_path, is_directory FROM entries WHERE status = 'PENDING'")?;
        let rows = stmt.query_map([], |row| {
            Ok((row.get::<_, i64>(0)?, row.get::<_, String>(1)?, row.get::<_, bool>(2)?))
        })?;

        let mut confirmed = Vec::new();
        let mut aborted = Vec::new();

        for r in rows.flatten() {
            let (id, vault_path, _) = r;
            if !vault_path.is_empty() && resolve_storage_path(&vault_path).is_some() {
                confirmed.push(id);
            } else {
                aborted.push(id);
            }
        }

        for id in confirmed {
            let _ = self.conn.execute("UPDATE entries SET status = 'PRESERVED' WHERE id = ?1", params![id]);
        }
        for id in aborted {
            let _ = self.conn.execute("DELETE FROM entries WHERE id = ?1", params![id]);
        }
        Ok(())
    }

    fn migrate_legacy_db_paths(&self) -> Result<()> {
        self.conn.execute_batch(
            "BEGIN TRANSACTION;
            UPDATE entries SET vault_path = REPLACE(vault_path, '/recent-inode/vault/', '/rinode/storage/') WHERE vault_path LIKE '%/recent-inode/vault/%';
            UPDATE entries SET vault_path = REPLACE(vault_path, '/recent-inode/', '/rinode/') WHERE vault_path LIKE '%/recent-inode/%';
            UPDATE entries SET vault_path = REPLACE(vault_path, '/.rinode-vault/', '/.rinode-storage/') WHERE vault_path LIKE '%/.rinode-vault/%';
            COMMIT;",
        )?;
        Ok(())
    }

    fn create_tables(&self) -> Result<()> {
        self.conn.execute_batch(
            "
            CREATE TABLE IF NOT EXISTS entries (
                id INTEGER PRIMARY KEY AUTOINCREMENT,
                dev_major INTEGER NOT NULL,
                dev_minor INTEGER NOT NULL,
                mnt_id INTEGER NOT NULL,
                inode_no INTEGER NOT NULL,
                original_path TEXT NOT NULL,
                filename TEXT NOT NULL,
                file_size INTEGER NOT NULL,
                mode INTEGER NOT NULL,
                uid INTEGER NOT NULL,
                gid INTEGER NOT NULL,
                quick_fingerprint TEXT,
                vault_path TEXT NOT NULL,
                deleted_at TEXT NOT NULL,
                status TEXT NOT NULL,
                is_directory BOOLEAN NOT NULL DEFAULT 0,
                symlink_target TEXT,
                link_type TEXT NOT NULL,
                restored_at TEXT,
                purged_at TEXT
            );

            CREATE TABLE IF NOT EXISTS safety_overrides (
                id INTEGER PRIMARY KEY AUTOINCREMENT,
                timestamp TEXT NOT NULL,
                uid INTEGER NOT NULL,
                euid INTEGER NOT NULL,
                pid INTEGER NOT NULL,
                ppid INTEGER NOT NULL,
                cwd TEXT NOT NULL,
                canonical_path TEXT NOT NULL,
                tier TEXT NOT NULL,
                flags TEXT NOT NULL,
                result TEXT NOT NULL
            );

            CREATE INDEX IF NOT EXISTS idx_status ON entries(status);
            CREATE INDEX IF NOT EXISTS idx_dev_inode ON entries(dev_major, dev_minor, inode_no);
            CREATE INDEX IF NOT EXISTS idx_filename ON entries(filename);
            CREATE INDEX IF NOT EXISTS idx_deleted_at ON entries(deleted_at);
            CREATE INDEX IF NOT EXISTS idx_safety_ts ON safety_overrides(timestamp);
            ",
        )?;

        // Ensure restored_at and purged_at columns exist in databases created by earlier versions
        let _ = self.conn.execute("ALTER TABLE entries ADD COLUMN restored_at TEXT", []);
        let _ = self.conn.execute("ALTER TABLE entries ADD COLUMN purged_at TEXT", []);

        self.conn.execute_batch(
            "
            CREATE INDEX IF NOT EXISTS idx_restored_at ON entries(restored_at);
            CREATE INDEX IF NOT EXISTS idx_purged_at ON entries(purged_at);
            ",
        )?;

        // Migrate older databases having restrictive CHECK constraints on status
        let has_old_check: bool = self.conn.query_row(
            "SELECT sql FROM sqlite_master WHERE type='table' AND name='entries'",
            [],
            |row| {
                let sql: String = row.get(0)?;
                Ok(sql.contains("CHECK(status IN ('PRESERVED', 'RESTORED', 'PURGED'))"))
            },
        ).unwrap_or(false);

        if has_old_check {
            self.conn.execute_batch(
                "
                PRAGMA foreign_keys=off;
                CREATE TABLE entries_v2 (
                    id INTEGER PRIMARY KEY AUTOINCREMENT,
                    dev_major INTEGER NOT NULL,
                    dev_minor INTEGER NOT NULL,
                    mnt_id INTEGER NOT NULL,
                    inode_no INTEGER NOT NULL,
                    original_path TEXT NOT NULL,
                    filename TEXT NOT NULL,
                    file_size INTEGER NOT NULL,
                    mode INTEGER NOT NULL,
                    uid INTEGER NOT NULL,
                    gid INTEGER NOT NULL,
                    quick_fingerprint TEXT,
                    vault_path TEXT NOT NULL,
                    deleted_at TEXT NOT NULL,
                    status TEXT NOT NULL,
                    is_directory BOOLEAN NOT NULL DEFAULT 0,
                    symlink_target TEXT,
                    link_type TEXT NOT NULL,
                    restored_at TEXT,
                    purged_at TEXT
                );
                INSERT INTO entries_v2 (
                    id, dev_major, dev_minor, mnt_id, inode_no, original_path, filename,
                    file_size, mode, uid, gid, quick_fingerprint, vault_path, deleted_at,
                    status, is_directory, symlink_target, link_type, restored_at, purged_at
                )
                SELECT
                    id, dev_major, dev_minor, mnt_id, inode_no, original_path, filename,
                    file_size, mode, uid, gid, quick_fingerprint, vault_path, deleted_at,
                    status, is_directory, symlink_target, link_type, restored_at, purged_at
                FROM entries;
                DROP TABLE entries;
                ALTER TABLE entries_v2 RENAME TO entries;
                CREATE INDEX IF NOT EXISTS idx_status ON entries(status);
                CREATE INDEX IF NOT EXISTS idx_dev_inode ON entries(dev_major, dev_minor, inode_no);
                CREATE INDEX IF NOT EXISTS idx_filename ON entries(filename);
                CREATE INDEX IF NOT EXISTS idx_deleted_at ON entries(deleted_at);
                CREATE INDEX IF NOT EXISTS idx_restored_at ON entries(restored_at);
                CREATE INDEX IF NOT EXISTS idx_purged_at ON entries(purged_at);
                PRAGMA foreign_keys=on;
                ",
            )?;
        }

        Ok(())
    }

    pub fn insert_entry(&self, entry: &NewEntry) -> Result<i64> {
        let purged_at = if entry.status == "PURGED" {
            Some(entry.deleted_at.to_rfc3339())
        } else {
            None
        };

        self.conn.execute(
            "
            INSERT INTO entries (
                dev_major, dev_minor, mnt_id, inode_no, original_path,
                filename, file_size, mode, uid, gid, quick_fingerprint,
                vault_path, deleted_at, status, is_directory,
                symlink_target, link_type, purged_at
            ) VALUES (
                ?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14, ?15, ?16, ?17, ?18
            )
            ",
            params![
                entry.dev_major,
                entry.dev_minor,
                entry.mnt_id,
                entry.inode_no,
                entry.original_path,
                entry.filename,
                entry.file_size,
                entry.mode,
                entry.uid,
                entry.gid,
                entry.quick_fingerprint,
                entry.vault_path,
                entry.deleted_at.to_rfc3339(),
                entry.status,
                entry.is_directory,
                entry.symlink_target,
                entry.link_type,
                purged_at,
            ],
        )?;

        Ok(self.conn.last_insert_rowid())
    }

    /// Whether the preserved payload for an entry is actually available on disk.
    /// Symlinks store their target in the database and have no storage blob.
    pub fn storage_available(entry: &EntryRecord) -> bool {
        if entry.link_type == "SYMLINK" {
            return true;
        }
        !entry.vault_path.is_empty() && resolve_storage_path(&entry.vault_path).is_some()
    }

    fn mark_missing_if_needed(mut entry: EntryRecord) -> EntryRecord {
        if entry.status == "PRESERVED" && !Self::storage_available(&entry) {
            entry.status = "MISSING".to_string();
        }
        entry
    }

    pub fn list_active(&self, limit: Option<usize>) -> Result<Vec<EntryRecord>> {
        let sql = format!(
            "SELECT {} FROM entries WHERE status = 'PRESERVED' ORDER BY deleted_at DESC, id DESC",
            SELECT_COLS
        );

        let mut stmt = self.conn.prepare(&sql)?;
        let rows = stmt.query_map([], Self::row_to_record)?;

        let mut entries = Vec::new();
        for r in rows {
            let entry = r?;
            if !Self::storage_available(&entry) {
                continue;
            }
            entries.push(entry);
            if let Some(n) = limit {
                if entries.len() >= n {
                    break;
                }
            }
        }
        Ok(entries)
    }

    pub fn list_history(&self, limit: Option<usize>) -> Result<Vec<EntryRecord>> {
        let sql = format!(
            "SELECT {} FROM entries WHERE status IN ('PRESERVED', 'RESTORED', 'PURGED', 'EXCLUDED')",
            SELECT_COLS
        );

        let mut stmt = self.conn.prepare(&sql)?;
        let rows = stmt.query_map([], Self::row_to_record)?;

        let mut entries = Vec::new();
        for r in rows {
            let entry = Self::mark_missing_if_needed(r?);
            if matches!(
                entry.status.as_str(),
                "MISSING" | "RESTORED" | "PURGED" | "EXCLUDED"
            ) {
                entries.push(entry);
            }
        }
        entries.sort_by(|a, b| {
            let a_time = a.purged_at.or(a.restored_at).unwrap_or(a.deleted_at);
            let b_time = b.purged_at.or(b.restored_at).unwrap_or(b.deleted_at);
            b_time.cmp(&a_time).then(b.id.cmp(&a.id))
        });
        if let Some(n) = limit {
            entries.truncate(n);
        }
        Ok(entries)
    }

    pub fn list_all(&self, limit: Option<usize>) -> Result<Vec<EntryRecord>> {
        let limit_clause = match limit {
            Some(n) => format!("LIMIT {}", n),
            None => "".to_string(),
        };

        let sql = format!(
            "SELECT {} FROM entries ORDER BY id DESC {}",
            SELECT_COLS, limit_clause
        );

        let mut stmt = self.conn.prepare(&sql)?;
        let rows = stmt.query_map([], Self::row_to_record)?;

        let mut entries = Vec::new();
        for r in rows {
            entries.push(Self::mark_missing_if_needed(r?));
        }
        Ok(entries)
    }

    pub fn get_by_id(&self, id: i64) -> Result<Option<EntryRecord>> {
        let sql = format!("SELECT {} FROM entries WHERE id = ?1", SELECT_COLS);

        let mut stmt = self.conn.prepare(&sql)?;
        let mut rows = stmt.query_map(params![id], Self::row_to_record)?;

        match rows.next() {
            Some(row) => Ok(Some(row?)),
            None => Ok(None),
        }
    }

    pub fn escape_like(s: &str) -> String {
        let mut out = String::with_capacity(s.len() + 8);
        for c in s.chars() {
            if c == '%' || c == '_' || c == '\\' {
                out.push('\\');
            }
            out.push(c);
        }
        out
    }

    pub fn find_by_filename(&self, name: &str) -> Result<Vec<EntryRecord>> {
        // Strict match: exact filename, exact path, or path-suffix with directory separator
        // with SQL wildcards properly escaped.
        let escaped_name = Self::escape_like(name);
        let search_pattern = format!("%/{}", escaped_name);
        let sql = format!(
            "SELECT {} FROM entries WHERE status = 'PRESERVED' AND (filename = ?1 OR original_path = ?1 OR original_path LIKE ?2 ESCAPE '\\') \
             ORDER BY deleted_at DESC",
            SELECT_COLS
        );

        let mut stmt = self.conn.prepare(&sql)?;
        let rows = stmt.query_map(params![name, search_pattern], Self::row_to_record)?;

        let mut entries = Vec::new();
        for r in rows {
            entries.push(r?);
        }
        Ok(entries)
    }

    pub fn mark_restored(&self, id: i64) -> Result<()> {
        let now_str = Utc::now().to_rfc3339();
        self.conn.execute(
            "UPDATE entries SET status = 'RESTORED', restored_at = ?1 WHERE id = ?2",
            params![now_str, id],
        )?;
        Ok(())
    }

    /// Find a stored entry whose vault path resolves to `target`.
    /// Checks PRESERVED, RESTORED (retained copy), and PENDING entries.
    pub fn find_by_vault_path(&self, target: &Path) -> Result<Option<EntryRecord>> {
        let sql = format!(
            "SELECT {} FROM entries WHERE vault_path != '' AND status IN ('PRESERVED', 'RESTORED', 'PENDING') ORDER BY id DESC",
            SELECT_COLS
        );
        let mut stmt = self.conn.prepare(&sql)?;
        let rows = stmt.query_map([], Self::row_to_record)?;

        let target_norm = crate::safety::normalize_lexical(target);
        for r in rows {
            let rec = r?;
            let recorded = Path::new(&rec.vault_path);
            if crate::safety::normalize_lexical(recorded) == target_norm {
                return Ok(Some(rec));
            }
            if let Some(resolved) = resolve_storage_path(&rec.vault_path) {
                if crate::safety::normalize_lexical(&resolved) == target_norm {
                    return Ok(Some(rec));
                }
            }
        }
        Ok(None)
    }

    pub fn confirm_entry_preserved(
        &self,
        id: i64,
        vault_path: &str,
        link_type: &str,
        file_size: u64,
        quick_fingerprint: Option<&str>,
    ) -> Result<()> {
        self.conn.execute(
            "UPDATE entries SET status = 'PRESERVED', vault_path = ?1, link_type = ?2, file_size = ?3, quick_fingerprint = ?4 WHERE id = ?5",
            params![vault_path, link_type, file_size, quick_fingerprint, id],
        )?;
        Ok(())
    }

    pub fn mark_purged(&self, id: i64) -> Result<()> {
        let now_str = Utc::now().to_rfc3339();
        self.conn.execute(
            "UPDATE entries SET status = 'PURGED', purged_at = ?1 WHERE id = ?2",
            params![now_str, id],
        )?;
        Ok(())
    }

    pub fn purge_entry(&self, entry: &EntryRecord) -> std::io::Result<()> {
        if let Some(path) = resolve_storage_path(&entry.vault_path) {
            if path.exists() {
                if entry.is_directory {
                    let _ = std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o700));
                    std::fs::remove_dir_all(&path)?;
                } else {
                    std::fs::remove_file(&path)?;
                }
            }
        }
        if !entry.vault_path.is_empty() {
            let meta_path = std::path::PathBuf::from(format!("{}.meta", entry.vault_path));
            let _ = std::fs::remove_file(meta_path);
        }
        self.mark_purged(entry.id).map_err(std::io::Error::other)?;
        Ok(())
    }

    pub fn get_expired(&self, days: u32) -> Result<Vec<EntryRecord>> {
        let cutoff = Utc::now() - chrono::Duration::days(days as i64);
        let sql = format!(
            "SELECT {} FROM entries WHERE (status = 'PRESERVED' OR (status = 'RESTORED' AND vault_path != '')) AND deleted_at < ?1 ORDER BY deleted_at ASC",
            SELECT_COLS
        );

        let mut stmt = self.conn.prepare(&sql)?;
        let rows = stmt.query_map(params![cutoff.to_rfc3339()], Self::row_to_record)?;

        let mut entries = Vec::new();
        for r in rows {
            entries.push(r?);
        }
        Ok(entries)
    }

    /// Total bytes currently held in PRESERVED status or retained in vault (for quota enforcement).
    pub fn total_preserved_bytes(&self) -> Result<u64> {
        let v: Option<i64> = self
            .conn
            .query_row(
                "SELECT COALESCE(SUM(file_size), 0) FROM entries WHERE status = 'PRESERVED' OR (status = 'RESTORED' AND vault_path != '')",
                [],
                |row| row.get(0),
            )
            .unwrap_or(Some(0));
        Ok(v.unwrap_or(0).max(0) as u64)
    }

    /// Oldest PRESERVED / retained entries first (for oldest-first quota pruning).
    pub fn list_preserved_oldest(&self) -> Result<Vec<EntryRecord>> {
        let sql = format!(
            "SELECT {} FROM entries WHERE status = 'PRESERVED' OR (status = 'RESTORED' AND vault_path != '') ORDER BY deleted_at ASC, id ASC",
            SELECT_COLS
        );
        let mut stmt = self.conn.prepare(&sql)?;
        let rows = stmt.query_map([], Self::row_to_record)?;
        let mut entries = Vec::new();
        for r in rows {
            entries.push(r?);
        }
        Ok(entries)
    }

    pub fn get_data_version(&self) -> Result<i64> {
        self.conn
            .query_row("PRAGMA data_version", [], |row| row.get(0))
    }

    pub fn record_safety_override(&self, record: &SafetyAuditRecord) -> Result<()> {
        self.conn.execute(
            "INSERT INTO safety_overrides (timestamp, uid, euid, pid, ppid, cwd, canonical_path, tier, flags, result) \
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10)",
            params![
                record.timestamp,
                record.uid,
                record.euid,
                record.pid,
                record.ppid,
                record.cwd,
                record.canonical_path,
                record.tier,
                record.flags,
                record.result,
            ],
        )?;
        Ok(())
    }

    fn row_to_record(row: &rusqlite::Row) -> rusqlite::Result<EntryRecord> {
        let deleted_at_str: String = row.get(13)?;
        let deleted_at = DateTime::parse_from_rfc3339(&deleted_at_str)
            .map(|dt| dt.with_timezone(&Utc))
            .unwrap_or_else(|_| Utc::now());

        let restored_at: Option<DateTime<Utc>> = row
            .get::<_, Option<String>>(18)
            .ok()
            .flatten()
            .and_then(|s| DateTime::parse_from_rfc3339(&s).ok().map(|dt| dt.with_timezone(&Utc)));

        let purged_at: Option<DateTime<Utc>> = row
            .get::<_, Option<String>>(19)
            .ok()
            .flatten()
            .and_then(|s| DateTime::parse_from_rfc3339(&s).ok().map(|dt| dt.with_timezone(&Utc)));

        Ok(EntryRecord {
            id: row.get(0)?,
            dev_major: row.get(1)?,
            dev_minor: row.get(2)?,
            mnt_id: row.get(3)?,
            inode_no: row.get(4)?,
            original_path: row.get(5)?,
            filename: row.get(6)?,
            file_size: row.get(7)?,
            mode: row.get(8)?,
            uid: row.get(9)?,
            gid: row.get(10)?,
            quick_fingerprint: row.get(11)?,
            vault_path: row.get(12)?,
            deleted_at,
            status: row.get(14)?,
            is_directory: row.get(15)?,
            symlink_target: row.get(16)?,
            link_type: row.get(17)?,
            restored_at,
            purged_at,
        })
    }

    pub fn update_entry_size(&self, id: i64, new_size: u64) -> Result<()> {
        self.conn.execute(
            "UPDATE entries SET file_size = ? WHERE id = ?",
            params![new_size, id],
        )?;
        Ok(())
    }

    /// Backfill directory sizes for preserved entries that were stored with raw inode size (<= 4096).
    pub fn backfill_directory_sizes(&self) {
        let entries: Vec<(i64, String, u64)> = {
            let mut stmt = match self.conn.prepare(
                "SELECT id, vault_path, file_size FROM entries WHERE is_directory = 1 AND status = 'PRESERVED' AND file_size <= 4096",
            ) {
                Ok(s) => s,
                Err(_) => return,
            };
            let rows = stmt.query_map([], |row| {
                Ok((row.get(0)?, row.get::<_, String>(1)?, row.get(2)?))
            });
            match rows {
                Ok(r) => r.filter_map(Result::ok).collect(),
                Err(_) => return,
            }
        };

        for (id, vault_path, old_size) in entries {
            if let Some(path) = resolve_storage_path(&vault_path) {
                if path.is_dir() {
                    let new_size = crate::vault::VaultManager::compute_directory_size(&path);
                    if new_size != old_size {
                        let _ = self.update_entry_size(id, new_size);
                    }
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_data_version_updates() {
        let test_dir = std::env::temp_dir().join(format!("rinode_test_ver_{}", std::process::id()));
        std::fs::create_dir_all(&test_dir).unwrap();
        let db_path = test_dir.join("test.db");

        let db1 = Db::open(&db_path).unwrap();
        let db2 = Db::open(&db_path).unwrap();

        let v1 = db1.get_data_version().unwrap();

        let record = NewEntry {
            dev_major: 1,
            dev_minor: 2,
            mnt_id: 3,
            inode_no: 12345,
            original_path: "/test/file.txt".into(),
            filename: "file.txt".into(),
            file_size: 100,
            mode: 0o644,
            uid: 1000,
            gid: 1000,
            quick_fingerprint: None,
            vault_path: "/vault/file.txt".into(),
            deleted_at: Utc::now(),
            status: "PRESERVED".into(),
            is_directory: false,
            symlink_target: None,
            link_type: "RENAME".into(),
        };

        db2.insert_entry(&record).unwrap();

        let v2 = db1.get_data_version().unwrap();
        assert_ne!(v1, v2, "data_version in db1 should change after db2 inserts");

        std::fs::remove_dir_all(&test_dir).ok();
    }

    #[test]
    fn test_update_entry_size() {
        let test_dir = std::env::temp_dir().join(format!("rinode_test_sz_{}", std::process::id()));
        std::fs::create_dir_all(&test_dir).unwrap();
        let db_path = test_dir.join("test.db");
        let db = Db::open(&db_path).unwrap();

        let record = NewEntry {
            dev_major: 1,
            dev_minor: 2,
            mnt_id: 3,
            inode_no: 12345,
            original_path: "/test/dir".into(),
            filename: "dir".into(),
            file_size: 16,
            mode: 0o755,
            uid: 1000,
            gid: 1000,
            quick_fingerprint: None,
            vault_path: "/vault/dir".into(),
            deleted_at: Utc::now(),
            status: "PRESERVED".into(),
            is_directory: true,
            symlink_target: None,
            link_type: "RENAME_MOVE".into(),
        };

        let id = db.insert_entry(&record).unwrap();
        let entry_before = db.get_by_id(id).unwrap().unwrap();
        assert_eq!(entry_before.file_size, 16);

        db.update_entry_size(id, 52428800).unwrap();
        let entry_after = db.get_by_id(id).unwrap().unwrap();
        assert_eq!(entry_after.file_size, 52428800);

        std::fs::remove_dir_all(&test_dir).ok();
    }

    #[test]
    fn test_list_active_filters_missing_storage_and_history_reports_it() {
        let test_dir = std::env::temp_dir().join(format!("rinode_test_missing_{}", std::process::id()));
        std::fs::create_dir_all(&test_dir).unwrap();
        let db = Db::open(&test_dir.join("test.db")).unwrap();

        let present_blob = test_dir.join("present.bin");
        std::fs::write(&present_blob, b"present").unwrap();
        let missing_blob = test_dir.join("missing.bin");

        let base = |name: &str, vault: String| NewEntry {
            dev_major: 1,
            dev_minor: 2,
            mnt_id: 3,
            inode_no: 12345,
            original_path: format!("/test/{}", name),
            filename: name.into(),
            file_size: 7,
            mode: 0o644,
            uid: 1000,
            gid: 1000,
            quick_fingerprint: None,
            vault_path: vault,
            deleted_at: Utc::now(),
            status: "PRESERVED".into(),
            is_directory: false,
            symlink_target: None,
            link_type: "RENAME_MOVE".into(),
        };

        let present_id = db
            .insert_entry(&base("present.txt", present_blob.to_string_lossy().to_string()))
            .unwrap();
        let missing_id = db
            .insert_entry(&base("missing.txt", missing_blob.to_string_lossy().to_string()))
            .unwrap();

        let mut symlink = base("link.txt", String::new());
        symlink.symlink_target = Some("present.txt".into());
        symlink.link_type = "SYMLINK".into();
        let symlink_id = db.insert_entry(&symlink).unwrap();

        let active: Vec<i64> = db.list_active(None).unwrap().into_iter().map(|e| e.id).collect();
        assert!(active.contains(&present_id));
        assert!(active.contains(&symlink_id), "symlink entries have no vault blob and must stay active");
        assert!(!active.contains(&missing_id), "missing storage blobs must not appear as active");

        let history = db.list_history(None).unwrap();
        let missing = history.iter().find(|e| e.id == missing_id).expect("missing entry must appear in history");
        assert_eq!(missing.status, "MISSING");
        assert_eq!(missing.vault_path, missing_blob.to_string_lossy());

        let active_limited: Vec<i64> = db.list_active(Some(1)).unwrap().into_iter().map(|e| e.id).collect();
        assert_eq!(active_limited.len(), 1);

        std::fs::remove_dir_all(&test_dir).ok();
    }
}
