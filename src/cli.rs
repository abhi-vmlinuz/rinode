use clap::{Parser, Subcommand};
use std::path::PathBuf;

#[derive(Parser, Debug)]
#[command(name = "rinode", version, about = "Zero-copy deleted file tracking & instant restoration")]
pub struct Cli {
    #[command(subcommand)]
    pub command: Option<Commands>,
}

#[derive(Subcommand, Debug)]
pub enum Commands {
    /// Safely delete files or directories by moving them into storage
    #[command(name = "rm")]
    Rm {
        /// Files or directories to delete
        #[arg(required = true)]
        paths: Vec<PathBuf>,

        /// Permanently delete without storing (unlinks directly from filesystem)
        #[arg(long = "no-vault", visible_alias = "no-storage", visible_alias = "permanent", short = 'p')]
        permanent: bool,

        /// Force deletion without warnings
        #[arg(short, long)]
        force: bool,

        /// Allow deletion of protected root (T1) and semi-protected (T3) paths
        #[arg(long = "allow-protected")]
        allow_protected: bool,

        /// Do not treat '/' specially (requires --allow-protected and --force)
        #[arg(long = "no-preserve-root")]
        no_preserve_root: bool,

        /// Treat '/' specially (default, GNU rm compatibility no-op)
        #[arg(long = "preserve-root", conflicts_with = "no_preserve_root")]
        preserve_root: bool,

        /// Remove directories and their contents recursively (POSIX rm compatibility)
        #[arg(short = 'r', short_alias = 'R', long)]
        recursive: bool,

        /// Explain what is being done (POSIX rm compatibility)
        #[arg(short = 'v', long)]
        verbose: bool,

        /// Prompt before every removal (POSIX rm compatibility)
        #[arg(short = 'i', long)]
        interactive: bool,

        /// Prompt once before removing more than three files, or when removing recursively (GNU rm compatibility)
        #[arg(short = 'I')]
        interactive_once: bool,

        /// When removing a hierarchy recursively, skip any directory on a different filesystem
        #[arg(long = "one-file-system")]
        one_file_system: bool,

        /// Remove empty directories (POSIX rm compatibility)
        #[arg(short = 'd', long)]
        dir: bool,
    },

    /// List recently deleted files
    #[command(name = "ls")]
    Ls {
        /// Maximum number of entries to display
        #[arg(short = 'n', long, default_value = "20")]
        limit: usize,

        /// Show all entries including already restored or purged
        #[arg(short, long)]
        all: bool,

        /// Output only IDs and filenames for shell completion
        #[arg(long, hide = true)]
        ids: bool,
    },

    /// Restore a deleted file or directory by its ID or filename
    #[command(name = "restore")]
    Restore {
        /// ID or filename of the entry to restore
        target: String,

        /// Keep a copy in storage (Snapshot fork via CoW / reflink)
        #[arg(short = 'k', long = "keep-copy", visible_alias = "keep-vault")]
        keep_vault: bool,

        /// Overwrite if the destination already exists
        #[arg(short, long)]
        force: bool,
    },

    /// Inspect detailed metadata (inode, dev, permissions, hashes) of an entry
    #[command(name = "inspect")]
    Inspect {
        /// Entry ID to inspect
        id: i64,
    },

    /// Purge expired files or specific entries from storage to reclaim disk space
    #[command(name = "purge")]
    Purge {
        /// Target entry ID(s) or filename(s) to purge from storage
        #[arg(value_name = "TARGETS", conflicts_with_all = ["days", "all"])]
        targets: Vec<String>,

        /// Purge entries older than N days (default: configured retention days)
        #[arg(short, long)]
        days: Option<u32>,

        /// Force purge all deleted entries
        #[arg(long)]
        all: bool,

        /// Force purge without confirmation
        #[arg(short, long)]
        force: bool,
    },

    /// Launch the interactive terminal user interface (TUI)
    #[command(name = "tui")]
    Tui,

    /// Generate shell integration script (supports: fish, bash, zsh)
    #[command(name = "init")]
    Init {
        /// Shell type (fish, bash, or zsh). If omitted, auto-detects from $SHELL.
        shell: Option<String>,

        /// Name of the shortcut command (default: 'r'). Set to 'none' to disable shortcut.
        #[arg(long, default_value = "r")]
        alias: String,

        /// Also alias rm="rinode rm" in your shell
        #[arg(long)]
        alias_rm: bool,

        /// Interactively prompt and inject shell integration into configuration files
        #[arg(long)]
        inject: bool,

        /// Automatically confirm prompts when injecting shell integration
        #[arg(short = 'y', long)]
        yes: bool,

        /// Remove injected shell integration from configuration files
        #[arg(long)]
        remove: bool,
    },

    /// Manage or test pattern and directory exclusions
    #[command(name = "exclude", alias = "ignore")]
    Exclude {
        /// Pattern, folder name, or glob to exclude (e.g. '*.log', 'node_modules')
        pattern: Option<String>,

        /// List all currently active exclusion rules
        #[arg(short, long)]
        list: bool,

        /// Test whether a sample path would be excluded (dry-run check)
        #[arg(short, long)]
        test: Option<String>,

        /// Remove an existing exclusion rule
        #[arg(short, long)]
        remove: Option<String>,
    },
}
