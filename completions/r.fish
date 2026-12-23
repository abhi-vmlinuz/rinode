# fish completion for rinode 'r' shortcut
# Load completions from rinode.fish
for f in (status dirname)/rinode.fish ~/.config/fish/completions/rinode.fish /usr/share/fish/vendor_completions.d/rinode.fish
    if test -f "$f"
        source "$f"
        break
    end
end
