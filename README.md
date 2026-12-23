<div align="center">

# rinode

Zero-copy deleted file tracking and instant restoration for Linux

[![Rust Version](https://img.shields.io/badge/Rust-1.75+-orange?style=flat-square&logo=rust)](https://www.rust-lang.org)
[![Linux Kernel](https://img.shields.io/badge/Linux_Kernel-5.8+-007ACC?style=flat-square&logo=linux)](https://kernel.org)
[![License](https://img.shields.io/badge/license-MIT-green?style=flat-square)](LICENSE)

</div>

---

`rinode` is a Linux utility that preserves deleted files and directories in constant time without copying data blocks, allowing instant restoration.

<p align="center">
  <img src="assets/rinode_overview.png" alt="rinode TUI showing deleted files and restore history" width="100%">
</p>

## Problem

Standard Linux deletion tools have two main drawbacks:

1. **Immediate extent tree deallocation**: When you delete a file with `rm`, the kernel drops the inode link count to zero. Filesystems like ext4 immediately clear the inode extent tree and mark blocks as free. Once that happens, undeleting requires scanning raw disk blocks with tools like `ext4magic` or `photorec`, which often fails for fragmented or large files.
2. **Slow cross-filesystem copies**: Desktop trash specifications (FreeDesktop Trash) copy files byte-by-byte when moving across mount points or subvolumes. Deleting a 50GB directory tree or large virtual machine image can take minutes and wastes write cycles.

## How it works

`rinode` keeps inodes alive at the filesystem level:

1. **Mount-boundary discovery**: It walks up the directory tree using `statx(2)` with `STATX_MNT_ID` to find the exact mount point or Btrfs subvolume root.
2. **Constant-time move**: It relocates deleted entries into a permissions-locked storage directory (`.rinode-storage`, mode `0700`) on the same filesystem using `renameat2(2)`. The inode number, extent tree, permissions, and timestamps stay intact on disk.
3. **Audit indexing**: Metadata (original path, inode, device ID, owner, permissions, and a 64KB xxHash fingerprint) is recorded into an embedded SQLite database (`rinode.db`) in Write-Ahead Log (WAL) mode.
4. **Instant restoration**:
   - **Move back (default)**: Recreates any missing parent directories (`mkdir -p`) and moves the inode back to its original location via `rename()`.
   - **Snapshot copy (`--keep-copy`)**: On filesystems that support Copy-on-Write (Btrfs, XFS), it issues an `ioctl(FICLONE)` system call to point a new directory entry to the existing data blocks with zero duplication. On ext4, it copies the file.

### Technical specification

For an in-depth systems document analyzing the Linux inode lifecycle, extent tree deallocation, VFS link count semantics, and atomic directory transaction flows:

- **[rinode Architecture & VFS Specification (PDF)](docs/whitepaper.pdf)**

## Prerequisites

`rinode` relies directly on modern Linux VFS system calls and requires **Linux kernel 5.8 or newer**:

- **`statx(2)` with `STATX_MNT_ID` (Linux 5.8+)**: Required to discover filesystem mount and Btrfs subvolume boundaries without crossing into adjacent mount points. Kernels prior to 5.8 do not support `STATX_MNT_ID`.
- **`renameat2(2)` with `RENAME_NOREPLACE` (Linux 3.15+)**: Enforces kernel-level atomic moves without overwrite races (eliminating TOCTOU bugs).
- **`ioctl(2)` with `FICLONE` (Linux 4.5+)**: Enables zero-copy reflink snapshots during restore on Copy-on-Write filesystems (Btrfs, XFS).
- **Rust 1.75+**: Required only when compiling from source.

## Installation

### Building from source

```bash
make
```

### Installation

System-wide install. Puts the binary in `/usr/local/bin` (already on
PATH on most distributions), the man page in `/usr/local/share/man/man1`,
and shell completions for Fish, Bash, and Zsh:

```bash
sudo make install
```

Single-user install without sudo. Puts the binary in `~/.local/bin`:

```bash
make install-user
```

This requires `~/.local/bin` on your PATH (Debian-based shells add it
automatically at next login):

```bash
# Bash (~/.bashrc)
export PATH="$HOME/.local/bin:$PATH"

# Fish (~/.config/fish/config.fish)
set -gx PATH "$HOME/.local/bin" $PATH
```

If both locations contain a copy, the one earlier on PATH wins
(`~/.local/bin` usually comes first). `sudo make install` warns when a
shadowing copy exists. To keep only the system installation:

```bash
rm -i ~/.local/bin/rinode
```

To uninstall (removes binaries, completions, configurations, databases, and storage):
```bash
sudo make uninstall
```

## Usage

### Interactive terminal dashboard

Running `rinode` without arguments opens a split-screen terminal interface:

```bash
rinode
```

<p align="center">
  <img src="assets/rinode_dashboard.png" alt="rinode Interactive Dashboard" width="100%">
</p>

- **Left pane**: Table of deleted files (`DELETED`, ID, filename, size, deletion time, inode number). Entries whose storage blob is no longer on disk are excluded from this active list.
- **Right pane**:
  - **Upper section (`DETAILS`)**: Inode metadata, permissions, ownership, deletion timestamp, 64KB content fingerprint, and storage path.
  - **Lower section (`HISTORY`)**: Audit table of previously restored, purged, excluded, and `MISSING` (storage blob unavailable) files, with status and local timestamps.
- **Navigation & focus**:
  - `Tab` / `BackTab` or `h` / `l` (or arrow keys) toggle focus between Deleted Files and History.
  - `j` / `k` navigate rows within the active pane.
- **Actions**:
  - Press `Enter` on a deleted entry to open the action menu (Restore, Restore (keep copy), Preview / Inspect content, Open in default app, Diff against current file, Metadata, Delete permanently, Copy path).
  - Press `Enter` on a file in history to inspect its metadata.
  - Quick keys: `r` to restore, `p` to preview content, `d` to diff against current file, `o` to open externally, `x` to delete permanently, `c` to copy path, `t` to cycle themes, `e` to view active exclusion rules, `q` to exit.

<p align="center">
  <img src="assets/rinode_actions.png" alt="rinode Action Submenu and History" width="100%">
</p>

### Built-in themes

`rinode` provides built-in color schemes matching modern terminal palettes. Press `t` in the dashboard to cycle through themes live, or set `theme` in your configuration file:

| Catppuccin Mocha | Solarized Dark |
|:---:|:---:|
| <img src="assets/theme_catppuccin.png" alt="rinode Catppuccin Mocha Theme" width="100%"> | <img src="assets/theme_solarized.png" alt="rinode Solarized Dark Theme" width="100%"> |

Available themes:
- `default`: Preserves your terminal's transparent background with cyan/green accents.
- `catppuccin`: Catppuccin Mocha palette with mauve borders and sky-blue highlights.
- `solarized`: Solarized Dark palette with cyan borders and amber accents.
- `dracula`: Dracula theme with purple borders and green status indicators.
- `gruvbox`: Gruvbox Dark theme with bright orange and aqua accents.
- `tokyo_night`: Tokyo Night storm theme with magenta and cyan accents.
- `nord`: Nord arctic palette with frost cyan and teal accents.
- `rose_pine`: Rosé Pine palette with rose, foam, and gold highlights.
- `one_dark`: One Dark editor palette with blue, purple, and green accents.
- `monokai`: Monokai Pro high-contrast palette with vibrant pink, cyan, and yellow.
- `kanagawa`: Kanagawa Japanese art palette with wave aqua, crystal blue, and autumn red.
- `cyberpunk`: Cyberpunk Neon high-contrast palette with neon pink, cyan, and lime.
- `forest`: Deep forest emerald palette with green borders and amber highlights.
- `sunset`: Vibrant dusk gradient with amber, coral, and violet tones.
- `moonlight`: Indigo night sky palette with cool blue and silver accents.
- `high_contrast`: Pure black background with bold yellow, cyan, and magenta.

### Command-line interface

#### Deleting files

`rinode rm` moves items into local storage. It accepts standard POSIX and GNU `rm` flags (`-r`, `-R`, `-f`, `-v`, `-i`, `-I`, `-d`, `--one-file-system`, `--preserve-root`, `--no-preserve-root`) for drop-in compatibility, plus safety override flags:

```bash
# Delete a single file
rinode rm report.pdf

# Delete a directory hierarchy
rinode rm -rf ./build_output/

# Delete a protected system path (prompts in TTY, or pass --allow-protected)
rinode rm --allow-protected /etc/nginx/sites-available/old.conf

# Permanently delete without preserving (unlinks directly from filesystem)
rinode rm --no-storage unwanted_cache.tar
# Note: -p, --permanent, and --no-vault are supported aliases
```

#### Listing deleted files

```bash
rinode ls
```

Shows a formatted table of active entries in storage:

```text
╭────┬──────────────┬────────┬─────────────────────┬─────────┬─────────────────────────────────────╮
│ ID ┆ Name         ┆ Size   ┆ Deleted At          ┆ Inode   ┆ Original Path                       │
╞════╪══════════════╪════════╪═════════════════════╪═════════╪═════════════════════════════════════╡
│ 1  ┆ report.pdf   ┆ 2.4 MB ┆ 2026-09-10 17:55:20 ┆ 1982182 ┆ /home/user/documents/report.pdf     │
╰────┴──────────────┴────────┴─────────────────────┴─────────┴─────────────────────────────────────╯
```

#### Restoring files

Restore by ID or filename:

```bash
# Restore by entry ID (moves file back to original location)
rinode restore 1

# Restore by name
rinode restore report.pdf

# Overwrite if a file already exists at the destination path
rinode restore --force report.pdf

# Restore a copy while retaining the snapshot in storage
# Restored copy keeps the original permission bits and owner, then syncs to disk
rinode restore --keep-copy 1
# Note: --keep-vault is supported as an alias
```

#### Inspecting metadata

```bash
rinode inspect 1
```

Displays complete inode provenance:
```text
Inode Metadata for Entry #1
-----------------------------------------
  Filename:          report.pdf
  Original Path:     /home/user/documents/report.pdf
  Inode Number:      1982182
  Mount/Device:      252:0 (mnt_id: 47)
  File Size:         2.4 MB (2516582 bytes)
  Permissions (Oct): 100644
  Owner UID / GID:   1000 / 1000
  Link / Move Type:  RENAME_MOVE
  Status:            DELETED
  Deleted At:        2026-09-10T17:55:20.171592361+00:00
  Fast Fingerprint:  dc1025ce6c498bd0
  Storage Location:  /home/user/.rinode-storage/report.pdf__1982182_0_1789062920171503320_cac8891a2b3c4d5e
```

#### Managing exclusions

You can prevent temporary build artifacts, log files, or specific paths from being preserved:

```bash
# Open the interactive menu
rinode exclude

# Add a glob pattern (converted to a filename regex)
rinode exclude "*.log"

# Add a folder name (converted to a path regex)
rinode exclude "node_modules"

# Add an absolute system path prefix
rinode exclude "/var/cache"

# List active rules
rinode exclude --list

# Test whether a candidate path would be preserved or unlinked directly
rinode exclude --test /home/user/repo/node_modules/pkg/index.js

# Remove a rule
rinode exclude --remove "*.log"
```

#### Cleaning up (Purging)

Permanently unlinks files from storage and reclaims disk space.
Every `rinode rm` also auto-purges entries older than `retention_days`
and prunes oldest-first when total size exceeds `max_storage_bytes`:

```bash
# Purge specific files by ID or filename
rinode purge 1
rinode purge 1 3 5
rinode purge notes.txt

# Purge entries older than the configured retention period (default: 30 days)
rinode purge

# Purge entries older than N days
rinode purge --days 7

# Purge all preserved files immediately
rinode purge --all
```

## Shell integration

`rinode init` configures shell integration and provides safe deletion wrappers:
- **Primary safety alias (`--alias-rm`)**: Aliases `rm` to `rinode rm` to safeguard against accidental permanent file loss.
- **Secondary shortcut (`r`)**: Launches the TUI when run with no arguments, forwards `r <files...>` directly to `rinode rm` with full file/directory tab completion, and forwards subcommands (`r ls`, `r restore <id>`, `r inspect <id>`, `r purge`).

### Interactive injection (Recommended)

Run `rinode init --inject` to interactively detect your shell (`fish`, `bash`, `zsh`), prompt to enable the safe `rm` alias and `r` shortcut, and inject into your config file:

```bash
rinode init --inject
```

During `sudo make install` or `make install-user`, this prompt runs automatically if executed in a terminal.

### Manual shell configuration

To configure manually, add the corresponding line to your shell configuration file:

### Fish (`~/.config/fish/config.fish`)
```fish
rinode init fish --alias-rm | source
```

### Bash (`~/.bashrc`)
```bash
eval "$(rinode init bash --alias-rm)"
```

### Zsh (`~/.zshrc`)
```zsh
eval "$(rinode init zsh --alias-rm)"
```

### Custom shortcut or disabling the wrapper

The default shortcut command name is `r`. If `r` conflicts with an existing tool (such as GNU R or ranger), pass `--alias <NAME>`:

```fish
rinode init fish --alias ri | source
```

To disable the shortcut function entirely and keep only standard `rm` redirection:

```fish
rinode init fish --alias none --alias-rm | source
```

## Storage directory and filename format

Files moved to storage are kept in a hidden directory on the matching mount point (`.rinode-storage`, mode `0700`) or in the user directory (`~/.local/share/rinode/storage/`).

To avoid name collisions when multiple files with the same name are deleted over time across different directories, `rinode` renames each entry using this format:

```text
<sanitized_filename>__<inode>_<dev_minor>_<timestamp_nanos>_<random_hex>
```

Example:
```text
report.pdf__1982182_0_1789062920171503320_cac889
```

This format provides several properties:
- **Collision immunity**: Nanosecond timestamps combined with 6 hex characters of random entropy ensure that rapid deletions of files with identical names never collide.
- **Provenance on disk**: In the event that the SQLite index (`rinode.db`) is removed or corrupted, the entry's original inode number and filesystem device minor ID remain recoverable directly from the storage filename.

## Sensitive-file safety policy

`rinode` enforces an active VFS-aware safety policy to protect against catastrophic deletion commands, symlink traversal tricks, accidental root removal, and credential leakage:

### Protection tiers

- **Tier 0: Refuse (Critical System Roots & Storage)**: `/`, `/proc`, `/sys`, `/dev`, `/run`, internal storage (`.rinode-storage`), metadata database (`rinode.db`), and configuration files.
  - Overriding requires all three flags: `--no-preserve-root --allow-protected --force`.
  - Permanent direct unlinking (`--no-storage` / `-p`) is strictly forbidden; items can only be preserved into storage.
- **Tier 1: Protected Roots & Mount Boundaries**: `/etc`, `/usr`, `/bin`, `/sbin`, `/lib*`, `/boot`, `/root`, `/var`, and active filesystem mount roots (detected via `statx(STATX_MNT_ID)`).
  - Single file: Prompts `[y/N]` in interactive sessions; requires `--allow-protected` in automated scripts.
  - Bulk deletion (>10 files or >1 GiB): Prompts `[y/N]` showing count and size; requires `--allow-protected --force` in scripts.
  - Permanent direct unlinking is strictly forbidden.
- **Tier 2: Sensitive Material & Credentials**: `~/.ssh`, `~/.gnupg`, `~/.pki`, `~/.aws`, `id_*`, `*.pem`, `*.key`, `.env`, `/etc/shadow`, `/etc/sudoers`.
  - Prompts `[y/N]` in interactive sessions; `-f` / `--force` confirms in scripts.
  - Permanent direct unlinking is permitted with confirmation or `-f` so private keys are not forced to linger in storage.
- **Tier 3: Semi-Protected**: `/opt`, `/srv`.
  - Prompts `[y/N]` in interactive sessions; `-f` or `--allow-protected` confirms.

### Anti-trick defenses

- **Lexical dot rejection**: Immediately rejects `.`, `..`, `./`, `../`, `foo/.`, `foo/..`, `/./`, and `/.` before filesystem resolution.
- **Symlink double-checking**: Inspects both the symlink itself and its canonical target path; the strictest tier between them applies.
- **Temporary directory carve-out**: The root directories of `/tmp` and `/var/tmp` are protected as Tier 0, while temporary child files inside them are treated as standard unlinked exclusions.
- **Removable media carve-out**: `/run/media` itself stays protected, while removable filesystems mounted under `/run/media/<user>/<label>` are treated as normal user data (the mount root is still Tier 1).
- **Vault entry cleanup**: Removing a stored blob directly with `rinode rm <storage-path>` purges the corresponding database entry instead of moving it into storage a second time; `rinode purge` and the TUI remain the preferred interfaces.
- **Exclusion rule hardening**: The `rinode exclude` command rejects attempts to whitelist Tier 0 or Tier 1 system paths, preventing exclusion-inversion vulnerabilities.

### Audit logging

All safety overrides and denials are automatically logged to the `safety_overrides` table in SQLite (`rinode.db`), recording timestamp, UID, EUID, PID, PPID, working directory, canonical path, safety tier, flags passed, and the decision result.

## Edge cases and filesystem semantics

### Symlinks
When deleting a symbolic link, `rinode` does not traverse or alter the link target. It reads the target destination path via `readlink` and saves the raw string in the audit index. During restoration, `symlinkat` recreates the symbolic link with its original target path intact, preserving relative and absolute link destinations.

### Open file descriptors
Under Linux VFS semantics, moving an open file to another directory on the same filesystem does not invalidate open file descriptors. If a background process or service is actively writing to a file when `rinode rm` is executed, `renameat2(2)` relocates the directory entry into `.rinode-storage` without dropping the inode's link count to zero. The active process continues reading and writing to its descriptor without `EBADF` or write errors.

If the entry is subsequently purged from storage, the kernel unlinks the directory entry, and the physical disk extents are released once all processes holding the descriptor close it.

## Configuration

Configuration files are resolved in this order:
1. `./rinode.toml` (Current directory)
2. `~/.config/rinode/config.toml` (User configuration)
3. `/etc/rinode/config.toml` (System fallback)

Default configuration:

```toml
# Theme selection (default, catppuccin, solarized, dracula, gruvbox, tokyo_night, nord, rose_pine, one_dark, monokai, kanagawa, cyberpunk, forest, sunset, moonlight, high_contrast)
theme = "default"

[storage]
retention_days = 30
# Max bytes kept in PRESERVED status, oldest pruned first on rm. 0 means unlimited.
max_storage_bytes = 21474836480 # 20 GiB

[safety]
preserve_root = true
bulk_count = 10
extra_protected = []

[exclusions]
system_paths = []

path_regex = [
    ".*/node_modules/.*",
    ".*/\\.git/.*",
    ".*/target/(debug|release)/.*",
    ".*/build/.*",
    ".*/\\.cache/.*",
    ".*/__pycache__/.*",
]

filename_regex = [
    "^\\..*\\.swp$",
    ".*~$",
    ".*\\.tmp$",
    "^core(\\.\\d+)?$",
]
```

## Filesystem support

| Filesystem | Deletion mechanism | Restore mechanism | Snapshot copy (`--keep-copy`) |
|---|---|---|---|
| **ext4** | `renameat2` | `rename` | Kernel file copy |
| **Btrfs** | `renameat2` within subvolume | `rename` | `ioctl(FICLONE)` (reflink CoW) |
| **XFS** | `renameat2` | `rename` | `ioctl(FICLONE)` (reflink CoW) |

## Tests

Integration tests run against a local test hierarchy:

```bash
make test
```


