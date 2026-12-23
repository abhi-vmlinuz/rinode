use std::io::{IsTerminal, Write};
use std::path::{Path, PathBuf};

pub const MARKER_START: &str = "# >>> rinode shell integration >>>";
pub const MARKER_END: &str = "# <<< rinode shell integration <<<";

pub fn detect_shell() -> Option<String> {
    if let Ok(sh) = std::env::var("SHELL") {
        let p = Path::new(&sh);
        if let Some(name) = p.file_name().and_then(|s| s.to_str()) {
            match name {
                "fish" => return Some("fish".to_string()),
                "bash" => return Some("bash".to_string()),
                "zsh" => return Some("zsh".to_string()),
                _ => {}
            }
        }
    }
    None
}

pub fn generate_init(
    shell_opt: Option<&str>,
    alias_name: &str,
    alias_rm: bool,
) -> Result<String, String> {
    let shell = match shell_opt {
        Some(s) => s.to_string(),
        None => match detect_shell() {
            Some(detected) => detected,
            None => {
                return Err(
                    "Could not auto-detect shell from $SHELL environment variable.\n\
                     Please specify your shell: rinode init <fish|bash|zsh>\n\n\
                     Setup instructions:\n\
                       Fish (~/.config/fish/config.fish):  rinode init fish | source\n\
                       Bash (~/.bashrc):                   eval \"$(rinode init bash)\"\n\
                       Zsh (~/.zshrc):                     eval \"$(rinode init zsh)\""
                        .to_string(),
                );
            }
        },
    };

    let alias_trim = alias_name.trim();
    let has_alias = !alias_trim.is_empty()
        && !alias_trim.eq_ignore_ascii_case("none")
        && !alias_trim.eq_ignore_ascii_case("false");

    match shell.to_lowercase().as_str() {
        "fish" => {
            let mut out = String::from(
                "# rinode shell integration for fish\n\
                 # To enable, add this line to ~/.config/fish/config.fish:\n\
                 #   rinode init fish | source\n\n",
            );

            if has_alias {
                out.push_str(&format!(
                    "function {a} --description \"rinode shortcut\"\n\
                         if test (count $argv) -eq 0\n\
                             rinode tui\n\
                         else if test \"$argv[1]\" = \"ls\"\n\
                             rinode ls $argv[2..-1]\n\
                         else if test \"$argv[1]\" = \"restore\"\n\
                             rinode restore $argv[2..-1]\n\
                         else if test \"$argv[1]\" = \"inspect\"\n\
                             rinode inspect $argv[2..-1]\n\
                         else if test \"$argv[1]\" = \"purge\"\n\
                             rinode purge $argv[2..-1]\n\
                         else\n\
                             rinode rm $argv\n\
                         end\n\
                     end\n\n\
                     # Subcommand completions for {a}\n\
                     complete -c {a} -n \"not __fish_seen_subcommand_from ls restore inspect purge tui\" -a \"ls\" -d \"List recently deleted files\"\n\
                     complete -c {a} -n \"not __fish_seen_subcommand_from ls restore inspect purge tui\" -a \"restore\" -d \"Restore a deleted file or directory\"\n\
                     complete -c {a} -n \"not __fish_seen_subcommand_from ls restore inspect purge tui\" -a \"inspect\" -d \"Inspect detailed metadata of an entry\"\n\
                     complete -c {a} -n \"not __fish_seen_subcommand_from ls restore inspect purge tui\" -a \"purge\" -d \"Purge expired files from storage\"\n\
                     complete -c {a} -n \"not __fish_seen_subcommand_from ls restore inspect purge tui\" -a \"tui\" -d \"Launch interactive terminal dashboard\"\n\n\
                     # rm options for {a} when no subcommand is given (file and directory completion active by default)\n\
                     complete -c {a} -n \"not __fish_seen_subcommand_from ls restore inspect purge tui\" -s p -l no-storage -l no-vault -l permanent -d \"Permanently delete without moving to storage\"\n\
                     complete -c {a} -n \"not __fish_seen_subcommand_from ls restore inspect purge tui\" -s f -l force -d \"Force deletion without warnings\"\n\
                     complete -c {a} -n \"not __fish_seen_subcommand_from ls restore inspect purge tui\" -s r -s R -l recursive -d \"Remove directories recursively\"\n\
                     complete -c {a} -n \"not __fish_seen_subcommand_from ls restore inspect purge tui\" -s v -l verbose -d \"Explain what is being done\"\n\
                     complete -c {a} -n \"not __fish_seen_subcommand_from ls restore inspect purge tui\" -s i -l interactive -d \"Prompt before removal\"\n\
                     complete -c {a} -n \"not __fish_seen_subcommand_from ls restore inspect purge tui\" -s d -l dir -d \"Remove empty directories\"\n\
                     complete -c {a} -n \"not __fish_seen_subcommand_from ls restore inspect purge tui\" -s h -l help -d \"Print help\"\n\n\
                     # Subcommand specific completions for {a}\n\
                     complete -c {a} -n \"__fish_seen_subcommand_from ls\" -f\n\
                     complete -c {a} -n \"__fish_seen_subcommand_from ls\" -s n -l limit -d \"Maximum entries to display\"\n\
                     complete -c {a} -n \"__fish_seen_subcommand_from ls\" -s a -l all -d \"Show all entries including restored/purged\"\n\
                     complete -c {a} -n \"__fish_seen_subcommand_from ls\" -s h -l help -d \"Print help\"\n\
                     complete -c {a} -n \"__fish_seen_subcommand_from restore\" -s k -l keep-copy -l keep-vault -d \"Keep snapshot copy in storage\"\n\
                     complete -c {a} -n \"__fish_seen_subcommand_from restore\" -s f -l force -d \"Overwrite if destination exists\"\n\
                     complete -c {a} -n \"__fish_seen_subcommand_from restore\" -s h -l help -d \"Print help\"\n\
                     complete -c {a} -n \"__fish_seen_subcommand_from restore\" -a \"(rinode ls --ids 2>/dev/null)\"\n\
                     complete -c {a} -n \"__fish_seen_subcommand_from inspect\" -f\n\
                     complete -c {a} -n \"__fish_seen_subcommand_from inspect\" -s h -l help -d \"Print help\"\n\
                     complete -c {a} -n \"__fish_seen_subcommand_from inspect\" -a \"(rinode ls --ids 2>/dev/null)\"\n\
                     complete -c {a} -n \"__fish_seen_subcommand_from purge\" -s d -l days -d \"Purge entries older than N days\"\n\
                     complete -c {a} -n \"__fish_seen_subcommand_from purge\" -l all -d \"Force purge all entries\"\n\
                     complete -c {a} -n \"__fish_seen_subcommand_from purge\" -s f -l force -d \"Force purge without confirmation\"\n\
                     complete -c {a} -n \"__fish_seen_subcommand_from purge\" -s h -l help -d \"Print help\"\n\
                     complete -c {a} -n \"__fish_seen_subcommand_from purge\" -a \"(rinode ls --ids 2>/dev/null)\"\n",
                    a = alias_trim
                ));
            }

            if alias_rm {
                out.push_str("\nalias rm=\"rinode rm\"\n");
            }

            Ok(out)
        }

        "bash" => {
            let mut out = String::from(
                "# rinode shell integration for bash\n\
                 # To enable, add this line to ~/.bashrc:\n\
                 #   eval \"$(rinode init bash)\"\n\n",
            );

            if has_alias {
                out.push_str(&format!(
                    "{a}() {{\n\
                         if [ $# -eq 0 ]; then\n\
                             rinode tui\n\
                         elif [ \"$1\" = \"ls\" ]; then\n\
                             rinode ls \"${{@:2}}\"\n\
                         elif [ \"$1\" = \"restore\" ]; then\n\
                             rinode restore \"${{@:2}}\"\n\
                         elif [ \"$1\" = \"inspect\" ]; then\n\
                             rinode inspect \"${{@:2}}\"\n\
                         elif [ \"$1\" = \"purge\" ]; then\n\
                             rinode purge \"${{@:2}}\"\n\
                         else\n\
                             rinode rm \"$@\"\n\
                         fi\n\
                     }}\n\n\
                     _{a}_complete() {{\n\
                         local cur prev words cword\n\
                         if declare -F _init_completion >/dev/null 2>&1; then\n\
                             _init_completion -n = || return\n\
                         else\n\
                             cur=\"${{COMP_WORDS[COMP_CWORD]}}\"\n\
                             prev=\"${{COMP_WORDS[COMP_CWORD-1]}}\"\n\
                             words=(\"${{COMP_WORDS[@]}}\")\n\
                             cword=$COMP_CWORD\n\
                         fi\n\
                         local subcommands=\"ls restore inspect purge tui\"\n\
                         local first=\"${{words[1]}}\"\n\
                         case \"$first\" in\n\
                             ls)\n\
                                 COMPREPLY=( $(compgen -W \"--limit -n --all -a --help -h\" -- \"$cur\") )\n\
                                 return 0\n\
                                 ;;\n\
                             restore)\n\
                                 if [[ \"$cur\" == -* ]]; then\n\
                                     COMPREPLY=( $(compgen -W \"--keep-copy --keep-vault -k --force -f --help -h\" -- \"$cur\") )\n\
                                 else\n\
                                     local active_entries\n\
                                     active_entries=$(rinode ls --ids 2>/dev/null | tr '\\t' ' ')\n\
                                     COMPREPLY=( $(compgen -W \"${{active_entries}}\" -- \"$cur\") )\n\
                                 fi\n\
                                 return 0\n\
                                 ;;\n\
                             inspect)\n\
                                 if [[ \"$cur\" == -* ]]; then\n\
                                     COMPREPLY=( $(compgen -W \"--help -h\" -- \"$cur\") )\n\
                                 else\n\
                                     local active_ids\n\
                                     active_ids=$(rinode ls --ids 2>/dev/null | awk '{{print $1}}')\n\
                                     COMPREPLY=( $(compgen -W \"${{active_ids}}\" -- \"$cur\") )\n\
                                 fi\n\
                                 return 0\n\
                                 ;;\n\
                             purge)\n\
                                 if [[ \"$cur\" == -* ]]; then\n\
                                     COMPREPLY=( $(compgen -W \"--days -d --all --force -f --help -h\" -- \"$cur\") )\n\
                                 else\n\
                                     local active_entries\n\
                                     active_entries=$(rinode ls --ids 2>/dev/null | tr '\\t' ' ')\n\
                                     COMPREPLY=( $(compgen -W \"${{active_entries}}\" -- \"$cur\") )\n\
                                 fi\n\
                                 return 0\n\
                                 ;;\n\
                             tui)\n\
                                 COMPREPLY=( $(compgen -W \"--help -h\" -- \"$cur\") )\n\
                                 return 0\n\
                                 ;;\n\
                             *)\n\
                                 if [[ \"$cur\" == -* ]]; then\n\
                                     COMPREPLY=( $(compgen -W \"--no-storage --no-vault --permanent -p --force -f -r -R --recursive -v --verbose -i --interactive -d --dir --help -h\" -- \"$cur\") )\n\
                                 elif [[ $cword -eq 1 ]]; then\n\
                                     local submatches=( $(compgen -W \"${{subcommands}}\" -- \"$cur\") )\n\
                                     local filematches=()\n\
                                     if declare -F _filedir >/dev/null 2>&1; then\n\
                                         _filedir\n\
                                         filematches=(\"${{COMPREPLY[@]}}\")\n\
                                         COMPREPLY=()\n\
                                     else\n\
                                         filematches=( $(compgen -f -- \"$cur\") )\n\
                                     fi\n\
                                     COMPREPLY=( \"${{submatches[@]}}\" \"${{filematches[@]}}\" )\n\
                                 else\n\
                                     if declare -F _filedir >/dev/null 2>&1; then\n\
                                         _filedir\n\
                                     else\n\
                                         COMPREPLY=( $(compgen -f -- \"$cur\") )\n\
                                     fi\n\
                                 fi\n\
                                 return 0\n\
                                 ;;\n\
                         esac\n\
                     }}\n\n\
                     complete -o default -F _{a}_complete {a} 2>/dev/null || true\n",
                    a = alias_trim
                ));
            }

            if alias_rm {
                out.push_str("\nalias rm=\"rinode rm\"\n");
            }

            Ok(out)
        }

        "zsh" => {
            let mut out = String::from(
                "# rinode shell integration for zsh\n\
                 # To enable, add this line to ~/.zshrc:\n\
                 #   eval \"$(rinode init zsh)\"\n\n",
            );

            if has_alias {
                out.push_str(&format!(
                    "{a}() {{\n\
                         if [ $# -eq 0 ]; then\n\
                             rinode tui\n\
                         elif [ \"$1\" = \"ls\" ]; then\n\
                             rinode ls \"${{@:2}}\"\n\
                         elif [ \"$1\" = \"restore\" ]; then\n\
                             rinode restore \"${{@:2}}\"\n\
                         elif [ \"$1\" = \"inspect\" ]; then\n\
                             rinode inspect \"${{@:2}}\"\n\
                         elif [ \"$1\" = \"purge\" ]; then\n\
                             rinode purge \"${{@:2}}\"\n\
                         else\n\
                             rinode rm \"$@\"\n\
                         fi\n\
                     }}\n\n\
                     _{a}_complete() {{\n\
                         local -a subcommands\n\
                         subcommands=(\n\
                             'ls:List recently deleted files'\n\
                             'restore:Restore a deleted file or directory'\n\
                             'inspect:Inspect detailed metadata of an entry'\n\
                             'purge:Purge expired files from storage'\n\
                             'tui:Launch interactive terminal dashboard'\n\
                         )\n\
                         if (( CURRENT == 2 )); then\n\
                             _describe -t subcommands 'subcommand' subcommands\n\
                         fi\n\
                         case $words[2] in\n\
                             ls)\n\
                                 _arguments \\\n\
                                     '(-n --limit)'{{-n,--limit}}'[Maximum entries to display]:limit:' \\\n\
                                     '(-a --all)'{{-a,--all}}'[Show all entries]'\n\
                                 ;;\n\
                             restore)\n\
                                 _arguments \\\n\
                                     '(-k --keep-copy --keep-vault)'{{-k,--keep-copy,--keep-vault}}'[Keep snapshot copy in storage]' \\\n\
                                     '(-f --force)'{{-f,--force}}'[Overwrite if destination exists]' \\\n\
                                     '1:target:_files'\n\
                                 ;;\n\
                             inspect)\n\
                                 _arguments '1:id:'\n\
                                 ;;\n\
                             purge)\n\
                                 _arguments \\\n\
                                     '(-d --days)'{{-d,--days}}'[Purge entries older than N days]:days:' \\\n\
                                     '--all[Force purge all entries]' \\\n\
                                     '(-f --force)'{{-f,--force}}'[Force purge without confirmation]' \\\n\
                                     '*:targets:_files'\n\
                                 ;;\n\
                             tui)\n\
                                 ;;\n\
                             *)\n\
                                 _arguments \\\n\
                                     '(-p --no-storage --no-vault --permanent)'{{-p,--no-storage,--no-vault,--permanent}}'[Permanently delete without moving to storage]' \\\n\
                                     '(-f --force)'{{-f,--force}}'[Force deletion without warnings]' \\\n\
                                     '(-r -R --recursive)'{{-r,-R,--recursive}}'[Remove directories recursively]' \\\n\
                                     '(-v --verbose)'{{-v,--verbose}}'[Explain what is being done]' \\\n\
                                     '(-i --interactive)'{{-i,--interactive}}'[Prompt before removal]' \\\n\
                                     '(-d --dir)'{{-d,--dir}}'[Remove empty directories]' \\\n\
                                     '*:file:_files'\n\
                                 ;;\n\
                         esac\n\
                     }}\n\n\
                     compdef _{a}_complete {a} 2>/dev/null || true\n",
                    a = alias_trim
                ));
            }

            if alias_rm {
                out.push_str("\nalias rm=\"rinode rm\"\n");
            }

            Ok(out)
        }

        _ => Err(format!(
            "Unsupported shell '{}'. Supported shells: fish, bash, zsh\n\n\
             Setup instructions:\n\
               Fish (~/.config/fish/config.fish):  rinode init fish | source\n\
               Bash (~/.bashrc):                   eval \"$(rinode init bash)\"\n\
               Zsh (~/.zshrc):                     eval \"$(rinode init zsh)\"",
            shell
        )),
    }
}

pub fn get_target_user_info() -> (PathBuf, Option<u32>, Option<u32>) {
    if let Ok(sudo_user) = std::env::var("SUDO_USER") {
        let trimmed = sudo_user.trim();
        if !trimmed.is_empty() {
            if let Ok(passwd) = std::fs::read_to_string("/etc/passwd") {
                for line in passwd.lines() {
                    let parts: Vec<&str> = line.split(':').collect();
                    if parts.len() >= 6 && parts[0] == trimmed {
                        let uid = parts[2].parse::<u32>().ok();
                        let gid = parts[3].parse::<u32>().ok();
                        let home = PathBuf::from(parts[5]);
                        return (home, uid, gid);
                    }
                }
            }
        }
    }

    let home = std::env::var_os("HOME")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("."));
    (home, None, None)
}

fn ask_yes_no<R: std::io::BufRead, W: Write>(
    reader: &mut R,
    writer: &mut W,
    prompt: &str,
    default_yes: bool,
) -> Result<bool, std::io::Error> {
    let choices = if default_yes { "[Y/n]" } else { "[y/N]" };
    write!(writer, "{} {} ", prompt, choices)?;
    writer.flush()?;
    let mut line = String::new();
    reader.read_line(&mut line)?;
    let trimmed = line.trim().to_lowercase();
    if trimmed.is_empty() {
        Ok(default_yes)
    } else if trimmed == "y" || trimmed == "yes" {
        Ok(true)
    } else if trimmed == "n" || trimmed == "no" {
        Ok(false)
    } else {
        Ok(default_yes)
    }
}

fn format_fish_snippet(want_rm: bool, want_r: bool, alias_name: &str) -> String {
    let mut flags = Vec::new();
    if !want_r {
        flags.push("--alias none".to_string());
    } else if alias_name != "r" && !alias_name.trim().is_empty() {
        flags.push(format!("--alias {}", alias_name.trim()));
    }
    if want_rm {
        flags.push("--alias-rm".to_string());
    }
    let flag_str = if flags.is_empty() {
        String::new()
    } else {
        format!(" {}", flags.join(" "))
    };

    format!(
        "{MARKER_START}\n# Safe rm alias and rinode shell integration\nif type -q rinode\n    rinode init fish{flag_str} | source\nend\n{MARKER_END}\n"
    )
}

fn format_posix_snippet(
    shell_name: &str,
    want_rm: bool,
    want_r: bool,
    alias_name: &str,
) -> String {
    let mut flags = Vec::new();
    if !want_r {
        flags.push("--alias none".to_string());
    } else if alias_name != "r" && !alias_name.trim().is_empty() {
        flags.push(format!("--alias {}", alias_name.trim()));
    }
    if want_rm {
        flags.push("--alias-rm".to_string());
    }
    let flag_str = if flags.is_empty() {
        String::new()
    } else {
        format!(" {}", flags.join(" "))
    };

    format!(
        "{MARKER_START}\n# Safe rm alias and rinode shell integration\nif command -v rinode >/dev/null 2>&1; then\n    eval \"$(rinode init {shell_name}{flag_str})\"\nfi\n{MARKER_END}\n"
    )
}

fn inject_into_file(
    path: &Path,
    snippet: &str,
    uid: Option<u32>,
    gid: Option<u32>,
) -> Result<bool, String> {
    if let Some(parent) = path.parent() {
        if !parent.exists() {
            std::fs::create_dir_all(parent)
                .map_err(|e| format!("Failed to create directory {}: {}", parent.display(), e))?;
            if let (Some(u), Some(g)) = (uid, gid) {
                let _ = std::os::unix::fs::chown(parent, Some(u), Some(g));
            }
        }
    }

    let existing = if path.exists() {
        std::fs::read_to_string(path)
            .map_err(|e| format!("Failed to read {}: {}", path.display(), e))?
    } else {
        String::new()
    };

    let new_content = if existing.contains(MARKER_START) && existing.contains(MARKER_END) {
        let start_idx = existing.find(MARKER_START).unwrap();
        let end_idx = existing.find(MARKER_END).unwrap() + MARKER_END.len();
        let slice_after = &existing[end_idx..];
        let rest = slice_after.strip_prefix('\n').unwrap_or(slice_after);
        format!("{}{}{}", &existing[..start_idx], snippet, rest)
    } else {
        let mut res = existing.clone();
        if !res.is_empty() && !res.ends_with('\n') {
            res.push('\n');
        }
        if !res.is_empty() {
            res.push('\n');
        }
        res.push_str(snippet);
        res
    };

    if new_content == existing {
        return Ok(false);
    }

    std::fs::write(path, new_content)
        .map_err(|e| format!("Failed to write {}: {}", path.display(), e))?;
    if let (Some(u), Some(g)) = (uid, gid) {
        let _ = std::os::unix::fs::chown(path, Some(u), Some(g));
    }
    Ok(true)
}

struct ShellCandidate {
    name: &'static str,
    config_path: PathBuf,
    is_active: bool,
    config_exists: bool,
}

pub fn inject_interactive(
    shell_opt: Option<&str>,
    alias_name: &str,
    alias_rm_arg: bool,
    auto_yes: bool,
) -> Result<(), String> {
    let (target_home, target_uid, target_gid) = get_target_user_info();
    let active_shell = detect_shell();

    let candidates = [
        ShellCandidate {
            name: "fish",
            config_path: target_home.join(".config").join("fish").join("config.fish"),
            is_active: active_shell.as_deref() == Some("fish"),
            config_exists: target_home
                .join(".config")
                .join("fish")
                .join("config.fish")
                .exists()
                || Path::new("/usr/bin/fish").exists(),
        },
        ShellCandidate {
            name: "bash",
            config_path: target_home.join(".bashrc"),
            is_active: active_shell.as_deref() == Some("bash"),
            config_exists: target_home.join(".bashrc").exists()
                || Path::new("/usr/bin/bash").exists(),
        },
        ShellCandidate {
            name: "zsh",
            config_path: target_home.join(".zshrc"),
            is_active: active_shell.as_deref() == Some("zsh"),
            config_exists: target_home.join(".zshrc").exists()
                || Path::new("/usr/bin/zsh").exists(),
        },
    ];

    // Filter to selected shell if provided
    let filtered_candidates: Vec<&ShellCandidate> = if let Some(req_shell) = shell_opt {
        candidates
            .iter()
            .filter(|c| c.name.eq_ignore_ascii_case(req_shell))
            .collect()
    } else {
        candidates
            .iter()
            .filter(|c| c.is_active || c.config_exists)
            .collect()
    };

    if filtered_candidates.is_empty() {
        return Err("No supported shell configuration files detected.".to_string());
    }

    let is_interactive = !auto_yes
        && (std::io::stdin().is_terminal() || Path::new("/dev/tty").exists());

    if !is_interactive && !auto_yes {
        println!();
        println!("rinode: non-interactive terminal detected, skipping auto-injection.");
        println!("------------------------------------------------------------");
        println!("To enable safe rm and shell integration, add to your shell config:");
        println!();
        println!("  Fish (~/.config/fish/config.fish):");
        println!("    rinode init fish --alias-rm | source");
        println!();
        println!("  Bash (~/.bashrc):");
        println!("    eval \"$(rinode init bash --alias-rm)\"");
        println!();
        println!("  Zsh (~/.zshrc):");
        println!("    eval \"$(rinode init zsh --alias-rm)\"");
        println!("------------------------------------------------------------");
        return Ok(());
    }

    let (mut reader, mut writer): (Box<dyn std::io::BufRead>, Box<dyn Write>) = if auto_yes {
        (
            Box::new(std::io::Cursor::new(Vec::new())),
            Box::new(std::io::sink()),
        )
    } else if let (Ok(f_in), Ok(f_out)) = (
        std::fs::OpenOptions::new().read(true).open("/dev/tty"),
        std::fs::OpenOptions::new().write(true).open("/dev/tty"),
    ) {
        (Box::new(std::io::BufReader::new(f_in)), Box::new(f_out))
    } else {
        (
            Box::new(std::io::BufReader::new(std::io::stdin())),
            Box::new(std::io::stdout()),
        )
    };

    if !auto_yes {
        writeln!(writer).map_err(|e| e.to_string())?;
        writeln!(writer, "rinode Shell Integration Setup").map_err(|e| e.to_string())?;
        writeln!(
            writer,
            "============================================================"
        )
        .map_err(|e| e.to_string())?;
        writeln!(
            writer,
            "rinode replaces destructive file removal with safe storage recovery."
        )
        .map_err(|e| e.to_string())?;
        writeln!(writer).map_err(|e| e.to_string())?;
    }

    // Question 1: Primary priority - rm alias
    let want_rm = if alias_rm_arg || auto_yes {
        true
    } else {
        ask_yes_no(
            &mut reader,
            &mut writer,
            "Inject safe 'rm' alias (alias rm=\"rinode rm\") into shell config?",
            true,
        )
        .map_err(|e| e.to_string())?
    };

    // Question 2: Secondary priority - r shortcut
    let want_r = if auto_yes {
        !alias_name.eq_ignore_ascii_case("none")
    } else {
        ask_yes_no(
            &mut reader,
            &mut writer,
            "Also enable 'r' shortcut (quick dashboard, list, restore, and removal)?",
            true,
        )
        .map_err(|e| e.to_string())?
    };

    if !want_rm && !want_r {
        if !auto_yes {
            writeln!(
                writer,
                "No aliases selected. Shell configs left unchanged."
            )
            .map_err(|e| e.to_string())?;
        }
        return Ok(());
    }

    let mut injected_any = false;

    for candidate in filtered_candidates {
        let should_inject = if auto_yes {
            candidate.is_active || shell_opt.is_some()
        } else {
            let prompt = format!(
                "Inject into {} config ({})?",
                candidate.name,
                candidate.config_path.display()
            );
            ask_yes_no(&mut reader, &mut writer, &prompt, candidate.is_active)
                .map_err(|e| e.to_string())?
        };

        if should_inject {
            let snippet = if candidate.name == "fish" {
                format_fish_snippet(want_rm, want_r, alias_name)
            } else {
                format_posix_snippet(candidate.name, want_rm, want_r, alias_name)
            };

            let changed = inject_into_file(
                &candidate.config_path,
                &snippet,
                target_uid,
                target_gid,
            )?;
            injected_any = true;

            if changed {
                println!(
                    "[+] Injected rinode integration into {}",
                    candidate.config_path.display()
                );
            } else {
                println!(
                    "[*] rinode integration in {} is already up to date.",
                    candidate.config_path.display()
                );
            }
        }
    }

    if injected_any {
        println!();
        println!("Setup complete. Restart your shell or source your configuration file to activate.");
    }

    Ok(())
}

pub fn remove_injected() -> Result<(), String> {
    let (target_home, _, _) = get_target_user_info();
    let configs = [
        target_home.join(".config").join("fish").join("config.fish"),
        target_home.join(".bashrc"),
        target_home.join(".zshrc"),
    ];

    for path in &configs {
        if path.exists() {
            if let Ok(content) = std::fs::read_to_string(path) {
                if content.contains(MARKER_START) && content.contains(MARKER_END) {
                    let start_idx = content.find(MARKER_START).unwrap();
                    let end_idx = content.find(MARKER_END).unwrap() + MARKER_END.len();
                    let slice_after = &content[end_idx..];
                    let rest = slice_after.strip_prefix('\n').unwrap_or(slice_after);
                    let before = content[..start_idx].trim_end();
                    let cleaned = if before.is_empty() && rest.trim().is_empty() {
                        String::new()
                    } else if before.is_empty() {
                        rest.to_string()
                    } else if rest.trim().is_empty() {
                        format!("{}\n", before)
                    } else {
                        format!("{}\n\n{}", before, rest.trim_start())
                    };

                    std::fs::write(path, cleaned)
                        .map_err(|e| format!("Failed to update {}: {}", path.display(), e))?;
                    println!("[-] Removed rinode integration from {}", path.display());
                }
            }
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_format_snippets() {
        let fish_snip = format_fish_snippet(true, true, "r");
        assert!(fish_snip.contains("--alias-rm"));
        assert!(fish_snip.contains(MARKER_START));
        assert!(fish_snip.contains(MARKER_END));

        let fish_no_r = format_fish_snippet(true, false, "r");
        assert!(fish_no_r.contains("--alias none --alias-rm"));

        let bash_snip = format_posix_snippet("bash", true, true, "r");
        assert!(bash_snip.contains("eval \"$(rinode init bash --alias-rm)\""));
    }

    #[test]
    fn test_file_injection_and_idempotency() {
        let tmp_dir = std::env::temp_dir().join(format!("rinode_test_init_{}", std::process::id()));
        let _ = std::fs::create_dir_all(&tmp_dir);
        let test_file = tmp_dir.join("config.fish");

        let snippet1 = format_fish_snippet(true, true, "r");
        let changed1 = inject_into_file(&test_file, &snippet1, None, None).unwrap();
        assert!(changed1);

        let content1 = std::fs::read_to_string(&test_file).unwrap();
        assert!(content1.contains(MARKER_START));
        assert!(content1.contains("--alias-rm"));

        // Second run with same snippet: no-op
        let changed2 = inject_into_file(&test_file, &snippet1, None, None).unwrap();
        assert!(!changed2);

        // Update snippet (e.g. no shortcut)
        let snippet2 = format_fish_snippet(true, false, "r");
        let changed3 = inject_into_file(&test_file, &snippet2, None, None).unwrap();
        assert!(changed3);

        let content2 = std::fs::read_to_string(&test_file).unwrap();
        assert!(content2.contains("--alias none --alias-rm"));

        let _ = std::fs::remove_dir_all(&tmp_dir);
    }
}
