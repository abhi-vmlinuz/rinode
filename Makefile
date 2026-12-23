PREFIX ?= /usr/local
BINDIR ?= $(PREFIX)/bin
DATADIR ?= $(PREFIX)/share
MANDIR ?= $(DATADIR)/man/man1
BASHCOMPDIR ?= /usr/share/bash-completion/completions
FISHCOMPDIR ?= /usr/share/fish/vendor_completions.d
ZSHCOMPDIR ?= /usr/share/zsh/site-functions
SYSCONFDIR ?= /etc/rinode
CARGO ?= $(shell which cargo 2>/dev/null || if [ -n "$$SUDO_USER" ] && [ -x "/home/$$SUDO_USER/.cargo/bin/cargo" ]; then echo "/home/$$SUDO_USER/.cargo/bin/cargo"; elif [ -x "$$HOME/.cargo/bin/cargo" ]; then echo "$$HOME/.cargo/bin/cargo"; else echo cargo; fi)

.PHONY: all build release install install-user uninstall purge test clean whitepaper

all: build

build:
	@if [ -n "$$SUDO_USER" ]; then \
		USER_HOME=$$(getent passwd "$$SUDO_USER" | cut -d: -f6); \
		CARGO_BIN="$$(if [ -x "$$USER_HOME/.cargo/bin/cargo" ]; then echo "$$USER_HOME/.cargo/bin/cargo"; elif which cargo >/dev/null 2>&1; then which cargo; else echo cargo; fi)"; \
		sudo -u "$$SUDO_USER" env "HOME=$$USER_HOME" "RUSTUP_HOME=$$USER_HOME/.rustup" "CARGO_HOME=$$USER_HOME/.cargo" "PATH=$$USER_HOME/.cargo/bin:$$PATH" "$$CARGO_BIN" build --release; \
	else \
		$(CARGO) build --release; \
	fi

install-user: build
	install -d $(HOME)/.local/bin
	install -m 755 target/release/rinode $(HOME)/.local/bin/rinode
	install -d $(HOME)/.local/share/man/man1
	install -m 644 man/rinode.1 $(HOME)/.local/share/man/man1/rinode.1
	install -d $(HOME)/.config/fish/completions
	install -m 644 completions/rinode.fish $(HOME)/.config/fish/completions/rinode.fish
	install -m 644 completions/r.fish $(HOME)/.config/fish/completions/r.fish
	install -d $(HOME)/.local/share/bash-completion/completions
	install -m 644 completions/rinode.bash $(HOME)/.local/share/bash-completion/completions/rinode
	ln -sf rinode $(HOME)/.local/share/bash-completion/completions/r
	@echo ""
	@echo "rinode user installation complete ($(HOME)/.local/bin/rinode)."
	@echo "Make sure ~/.local/bin is on your PATH, then restart your shell:"
	@echo ""
	@echo "  Bash (~/.bashrc):"
	@echo "    export PATH=\"\$$HOME/.local/bin:\$$PATH\""
	@echo ""
	@echo "  Fish (~/.config/fish/config.fish):"
	@echo "    set -gx PATH \"\$$HOME/.local/bin\" \$$PATH"
	@echo ""
	@if [ -t 0 ] || [ -c /dev/tty ]; then \
		$(HOME)/.local/bin/rinode init --inject || true; \
	fi

install: build
	install -d $(DESTDIR)$(BINDIR)
	install -m 755 target/release/rinode $(DESTDIR)$(BINDIR)/rinode
	install -d $(DESTDIR)$(MANDIR)
	install -m 644 man/rinode.1 $(DESTDIR)$(MANDIR)/rinode.1
	# Bash completions (modern vendor path + legacy fallback)
	install -d $(DESTDIR)$(BASHCOMPDIR)
	install -m 644 completions/rinode.bash $(DESTDIR)$(BASHCOMPDIR)/rinode
	ln -sf rinode $(DESTDIR)$(BASHCOMPDIR)/r
	install -d $(DESTDIR)/etc/bash_completion.d
	install -m 644 completions/rinode.bash $(DESTDIR)/etc/bash_completion.d/rinode
	# Fish completions
	install -d $(DESTDIR)$(FISHCOMPDIR)
	install -m 644 completions/rinode.fish $(DESTDIR)$(FISHCOMPDIR)/rinode.fish
	install -m 644 completions/r.fish $(DESTDIR)$(FISHCOMPDIR)/r.fish
	# Zsh completions
	install -d $(DESTDIR)$(ZSHCOMPDIR)
	install -m 644 completions/_rinode $(DESTDIR)$(ZSHCOMPDIR)/_rinode
	# Sync user copy if present to prevent stale shadowing
	@if [ -n "$$SUDO_USER" ]; then \
		USER_HOME=$$(getent passwd "$$SUDO_USER" | cut -d: -f6); \
		if [ -f "$$USER_HOME/.config/fish/completions/rinode.fish" ]; then \
			install -m 644 completions/rinode.fish "$$USER_HOME/.config/fish/completions/rinode.fish"; \
			install -m 644 completions/r.fish "$$USER_HOME/.config/fish/completions/r.fish"; \
		fi; \
	fi
	# System configuration
	install -d $(DESTDIR)$(SYSCONFDIR)
	test -f $(DESTDIR)$(SYSCONFDIR)/config.toml || install -m 644 rinode.toml $(DESTDIR)$(SYSCONFDIR)/config.toml
	@if [ -n "$$SUDO_USER" ]; then \
		USER_HOME=$$(getent passwd "$$SUDO_USER" | cut -d: -f6); \
		if [ -t 0 ] || [ -c /dev/tty ]; then \
			sudo -u "$$SUDO_USER" env "HOME=$$USER_HOME" "SUDO_USER=$$SUDO_USER" $(DESTDIR)$(BINDIR)/rinode init --inject || true; \
		fi; \
	elif [ -t 0 ] || [ -c /dev/tty ]; then \
		$(DESTDIR)$(BINDIR)/rinode init --inject || true; \
	fi
	@echo ""
	@echo "rinode systemwide installation complete."
	@echo "------------------------------------------------------------"
	@echo "To enable the 'r' shortcut and shell integration manually, add to your shell config:"
	@echo ""
	@echo "  Fish (~/.config/fish/config.fish):"
	@echo "    rinode init fish --alias-rm | source"
	@echo ""
	@echo "  Bash (~/.bashrc):"
	@echo "    eval \"\$$(rinode init bash --alias-rm)\""
	@echo ""
	@echo "  Zsh (~/.zshrc):"
	@echo "    eval \"\$$(rinode init zsh --alias-rm)\""
	@echo "------------------------------------------------------------"
	@echo ""
	@INSTALLED_REAL="$$(readlink -f "$(DESTDIR)$(BINDIR)/rinode" 2>/dev/null || echo "$(DESTDIR)$(BINDIR)/rinode")"; \
	ACTIVE="$$(command -v rinode || true)"; \
	ACTIVE_REAL="$$(readlink -f "$$ACTIVE" 2>/dev/null || echo "$$ACTIVE")"; \
	if [ -n "$$SUDO_USER" ]; then \
		USER_HOME=$$(getent passwd "$$SUDO_USER" | cut -d: -f6); \
		USER_COPY="$$USER_HOME/.local/bin/rinode"; \
		if [ -f "$$USER_COPY" ] && [ "$$(readlink -f "$$USER_COPY" 2>/dev/null)" != "$$INSTALLED_REAL" ]; then \
			echo "WARNING: A local copy exists at '$$USER_COPY' which shadows '$$INSTALLED_REAL' in your shell."; \
			echo "To use this newly installed systemwide version, remove or update the user copy:"; \
			echo "  rm '$$USER_COPY'           # removes local copy so /usr/local/bin wins"; \
			echo "  make install-user          # or update the user copy directly"; \
			echo ""; \
		fi; \
	elif [ -n "$$ACTIVE" ] && [ "$$ACTIVE_REAL" != "$$INSTALLED_REAL" ]; then \
		echo "WARNING: installed to '$(DESTDIR)$(BINDIR)/rinode', but '$$ACTIVE' wins on your PATH."; \
		echo "Remove the stale copy if you only want the system installation:"; \
		echo "  rm -i '$$ACTIVE'"; \
		echo ""; \
	fi

uninstall:
	@if command -v rinode >/dev/null 2>&1; then \
		rinode init --remove 2>/dev/null || true; \
	fi
	@if [ -n "$$SUDO_USER" ]; then \
		USER_HOME=$$(getent passwd "$$SUDO_USER" | cut -d: -f6); \
		if [ -n "$$USER_HOME" ] && command -v rinode >/dev/null 2>&1; then \
			sudo -u "$$SUDO_USER" env "HOME=$$USER_HOME" rinode init --remove 2>/dev/null || true; \
		fi; \
	fi
	rm -f $(DESTDIR)$(BINDIR)/rinode
	rm -f $(DESTDIR)$(MANDIR)/rinode.1
	rm -f $(DESTDIR)$(BASHCOMPDIR)/rinode
	rm -f $(DESTDIR)/etc/bash_completion.d/rinode
	rm -f $(DESTDIR)$(FISHCOMPDIR)/rinode.fish
	rm -f $(DESTDIR)$(ZSHCOMPDIR)/_rinode
	rm -rf $(DESTDIR)$(SYSCONFDIR)
	rm -f /root/.local/bin/rinode
	rm -f /root/.local/share/man/man1/rinode.1
	rm -f /root/.config/fish/completions/rinode.fish
	rm -f /root/.local/share/bash-completion/completions/rinode
	rm -rf /root/.config/rinode
	rm -rf /root/.local/share/rinode
	rm -rf /root/.local/share/recent-inode
	@if [ -n "$$SUDO_USER" ]; then \
		USER_HOME=$$(getent passwd "$$SUDO_USER" | cut -d: -f6); \
		if [ -n "$$USER_HOME" ]; then \
			rm -rf "$$USER_HOME/.config/rinode"; \
			rm -rf "$$USER_HOME/.local/share/rinode"; \
			rm -rf "$$USER_HOME/.local/share/recent-inode"; \
			rm -f "$$USER_HOME/.local/bin/rinode"; \
			rm -f "$$USER_HOME/.local/share/man/man1/rinode.1"; \
			rm -f "$$USER_HOME/.config/fish/completions/rinode.fish"; \
			rm -f "$$USER_HOME/.local/share/bash-completion/completions/rinode"; \
		fi; \
	fi
	rm -rf $(HOME)/.config/rinode
	rm -rf $(HOME)/.local/share/rinode
	rm -rf $(HOME)/.local/share/recent-inode
	rm -f $(HOME)/.local/bin/rinode
	rm -f $(HOME)/.local/share/man/man1/rinode.1
	rm -f $(HOME)/.config/fish/completions/rinode.fish
	rm -f $(HOME)/.local/share/bash-completion/completions/rinode
	@if [ -n "$$XDG_CONFIG_HOME" ]; then rm -rf "$$XDG_CONFIG_HOME/rinode"; fi
	@if [ -n "$$XDG_DATA_HOME" ]; then rm -rf "$$XDG_DATA_HOME/rinode" "$$XDG_DATA_HOME/recent-inode"; fi
	@echo "rinode, configurations, databases, and storage uninstalled."

purge: uninstall

test: build
	bash tests/integration_test.sh < /dev/null

clean:
	$(CARGO) clean

whitepaper:
	pdflatex -interaction=nonstopmode -output-directory=docs docs/whitepaper.tex
	pdflatex -interaction=nonstopmode -output-directory=docs docs/whitepaper.tex
